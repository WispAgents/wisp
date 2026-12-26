//! AWS Lambda `MicroVMs` (REST JSON) and the S3 object their image is built from (ADR-0254). An image is the sandbox
//! image booted once by Lambda and snapshotted; each sandbox resumes from it. Its claim's hash and deadline go in the
//! run hook's payload, which AWS keeps like a task's overrides: nothing secret is in it.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wisp_sandbox_api::provider::{CreateSpec, RemoteState};

use crate::{Call, endpoint};

const API: &str = "2025-09-09";
/// The port wisp serves on in a `MicroVM`: AWS's proxy sends a request there unless it names another.
pub const PORT: u16 = 8080;
/// Where Lambda calls `hooks.mjs`; no token wisp asks for reaches it.
const HOOKS: u16 = 9000;
/// AWS ends a `MicroVM` after 8 hours.
pub const MAX_LIFE_S: i64 = 28_800;
/// The longest a proxy token lasts, in minutes.
const TOKEN_MIN: u32 = 60;
/// A token is renewed this long before it ends.
const TOKEN_MARGIN_MS: i64 = 5 * 60_000;
/// The header AWS's proxy reads a token from.
pub const AUTH_HEADER: &str = "X-aws-proxy-auth";
pub const BUILD_ROLE: &str = "wisp-sandbox-build-role";
/// The sizes (MiB) an image can ask for; a `MicroVM` may use up to four times its own.
pub const SIZES: [u32; 5] = [512, 1024, 2048, 4096, 8192];

const DOCKERFILE: &str = include_str!("microvm/Dockerfile");
const HOOK_SERVER: &str = include_str!("microvm/hooks.mjs");

/// One destination's image on one computer: AWS can't tag a `MicroVM`, so its image says whose it is.
pub fn image_name(host: &str, dest: &str) -> String {
    let h = wisp_cloudsign::hex(&Sha256::digest(format!("{host}\n{dest}")));
    format!("wisp-sandbox-{}", &h[..12])
}

pub fn image_arn(region: &str, account: &str, name: &str) -> String {
    format!("arn:aws:lambda:{region}:{account}:microvm-image:{name}")
}

pub fn bucket(account: &str, region: &str) -> String {
    format!("wisp-sandbox-{account}-{region}")
}

pub fn log_group(image: &str) -> String {
    format!("/aws/lambda-microvms/{image}")
}

fn segment(s: &str) -> String {
    let mut u = url::Url::parse("https://x/").unwrap_or_else(|_| unreachable!("a constant URL"));
    if let Ok(mut p) = u.path_segments_mut() {
        p.clear().push(s);
    }
    u.path().trim_start_matches('/').to_owned()
}

fn rest(region: &str, name: &'static str, method: &'static str, path: &str, body: Option<&Value>) -> Call {
    Call {
        service: "lambda",
        region: region.to_owned(),
        method,
        url: format!("{}{API}/{path}", endpoint("lambda", region)),
        headers: body.map(|_| ("content-type".to_owned(), "application/json".to_owned())).into_iter().collect(),
        body: body.map(|b| b.to_string().into_bytes()).unwrap_or_default(),
        name,
    }
}

/// What an image is built from and sized as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub region: String,
    pub account: String,
    pub name: String,
    pub role_arn: String,
    pub arm64: bool,
    pub memory_mb: u32,
}

impl Image {
    fn body(&self) -> Value {
        json!({
            "baseImageArn": format!("arn:aws:lambda:{}:aws:microvm-image:al2023-1", self.region),
            "buildRoleArn": self.role_arn,
            "codeArtifact": { "uri": format!("s3://{}/{}.zip", bucket(&self.account, &self.region), self.name) },
            "cpuConfigurations": [{ "architecture": if self.arm64 { "ARM_64" } else { "X86_64" } }],
            "resources": [{ "minimumMemoryInMiB": self.memory_mb }],
            // hooks.mjs mounts what it keeps in memory; wisp and its agents run as uid 1000 with none of them
            "additionalOsCapabilities": ["ALL"],
            "hooks": {
                "port": HOOKS,
                "microvmHooks": { "run": "ENABLED", "runTimeoutInSeconds": 30 },
                "microvmImageHooks": { "ready": "ENABLED", "readyTimeoutInSeconds": 300 },
            },
        })
    }

    fn arn(&self) -> String {
        image_arn(&self.region, &self.account, &self.name)
    }

    pub fn create(&self) -> Call {
        let mut b = self.body();
        b["name"] = json!(self.name);
        b["tags"] = json!({ "wisp-managed": "true" });
        rest(&self.region, "CreateMicrovmImage", "POST", "microvm-images", Some(&b))
    }

    /// A new version of it: a newer sandbox image, another size.
    pub fn update(&self) -> Call {
        rest(&self.region, "UpdateMicrovmImage", "PUT", &format!("microvm-images/{}", segment(&self.arn())), Some(&self.body()))
    }
}

pub fn get_image(region: &str, arn: &str) -> Call {
    rest(region, "GetMicrovmImage", "GET", &format!("microvm-images/{}", segment(arn)), None)
}

pub fn delete_image(region: &str, arn: &str) -> Call {
    rest(region, "DeleteMicrovmImage", "DELETE", &format!("microvm-images/{}", segment(arn)), None)
}

/// How an image's build stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Build {
    Building,
    Ready,
    Failed,
}

pub fn parse_build(v: &Value) -> Build {
    match v.get("state").and_then(Value::as_str) {
        Some("CREATED" | "UPDATED") => Build::Ready,
        Some("CREATING" | "UPDATING") => Build::Building,
        _ => Build::Failed,
    }
}

/// `RunMicrovm`: a sandbox from the image, gone by itself at its deadline.
pub fn run(region: &str, image_arn: &str, spec: &CreateSpec, now_ms: i64) -> Call {
    let left = spec.deadline_ms.map_or(MAX_LIFE_S, |d| (d.saturating_sub(now_ms) / 1000).clamp(60, MAX_LIFE_S));
    let connector = |n: &str| format!("arn:aws:lambda:{region}:aws:network-connector:aws-network-connector:{n}");
    let body = json!({
        "imageIdentifier": image_arn,
        "ingressNetworkConnectors": [connector("HTTP_INGRESS")],
        "egressNetworkConnectors": [connector("INTERNET_EGRESS")],
        "maximumDurationInSeconds": left,
        "runHookPayload": json!(spec.env()).to_string(),
        "clientToken": spec.claim_hash.trim_start_matches("sha256:"),
    });
    rest(region, "RunMicrovm", "POST", "microvms", Some(&body))
}

/// A started `MicroVM`'s id and address.
pub fn parse_run(v: &Value) -> Option<(String, String)> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    Some((s("microvmId")?, format!("https://{}", s("endpoint")?.trim_start_matches("https://").trim_end_matches('/'))))
}

pub fn get(region: &str, id: &str) -> Call {
    rest(region, "GetMicrovm", "GET", &format!("microvms/{}", segment(id)), None)
}

pub fn terminate(region: &str, id: &str) -> Call {
    rest(region, "TerminateMicrovm", "DELETE", &format!("microvms/{}", segment(id)), None)
}

pub fn list(region: &str, image_arn: &str, next: Option<&str>) -> Call {
    let mut q = url::form_urlencoded::Serializer::new(String::new());
    q.append_pair("imageIdentifier", image_arn);
    if let Some(n) = next {
        q.append_pair("nextToken", n);
    }
    rest(region, "ListMicrovms", "GET", &format!("microvms?{}", q.finish()), None)
}

pub fn state(v: &Value) -> RemoteState {
    match v.get("state").and_then(Value::as_str) {
        Some("RUNNING") => RemoteState::Running,
        Some("PENDING") => RemoteState::Starting,
        Some("SUSPENDING" | "SUSPENDED") => RemoteState::Asleep,
        _ => RemoteState::Gone,
    }
}

/// One page of a list: `(id, state)` of those still there, and the next page's token.
pub fn parse_list(v: &Value) -> (Vec<(String, RemoteState)>, Option<String>) {
    let items = v.get("items").and_then(Value::as_array).into_iter().flatten();
    let vms =
        items.filter_map(|i| Some((i.get("microvmId")?.as_str()?.to_owned(), state(i)))).filter(|(_, s)| *s != RemoteState::Gone).collect();
    (vms, v.get("nextToken").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_owned))
}

/// A token AWS's proxy lets this computer through with, to wisp's port only.
pub fn auth_token(region: &str, id: &str) -> Call {
    let body = json!({ "expirationInMinutes": TOKEN_MIN, "allowedPorts": [{ "port": PORT }] });
    rest(region, "CreateMicrovmAuthToken", "POST", &format!("microvms/{}/auth-token", segment(id)), Some(&body))
}

/// The token, and when to ask for another.
pub fn parse_token(v: &Value, now_ms: i64) -> Option<(String, i64)> {
    let t = v.get("authToken")?.get(AUTH_HEADER)?.as_str().filter(|t| !t.is_empty())?;
    Some((t.to_owned(), now_ms + i64::from(TOKEN_MIN) * 60_000 - TOKEN_MARGIN_MS))
}

fn s3(region: &str, bucket: &str, name: &'static str, method: &'static str, key: &str, body: Vec<u8>) -> Call {
    let sum = wisp_cloudsign::hex(&Sha256::digest(&body));
    Call {
        service: "s3",
        region: region.to_owned(),
        method,
        url: format!("https://{bucket}.s3.{region}.amazonaws.com/{key}"),
        headers: vec![("x-amz-content-sha256".into(), sum)],
        body,
        name,
    }
}

pub fn create_bucket(region: &str, account: &str) -> Call {
    let body = if region == "us-east-1" {
        String::new()
    } else {
        format!("<CreateBucketConfiguration><LocationConstraint>{region}</LocationConstraint></CreateBucketConfiguration>")
    };
    s3(region, &bucket(account, region), "CreateBucket", "PUT", "", body.into_bytes())
}

/// Refused when the bucket is another account's (its name can be guessed).
pub fn put_code(region: &str, account: &str, name: &str, zip: Vec<u8>) -> Call {
    let mut c = s3(region, &bucket(account, region), "PutObject", "PUT", &format!("{name}.zip"), zip);
    c.headers.push(("x-amz-expected-bucket-owner".into(), account.to_owned()));
    c
}

pub fn delete_code(region: &str, account: &str, name: &str) -> Call {
    s3(region, &bucket(account, region), "DeleteObject", "DELETE", &format!("{name}.zip"), Vec::new())
}

/// AWS refuses while another computer's or destination's code is in it.
pub fn delete_bucket(region: &str, account: &str) -> Call {
    s3(region, &bucket(account, region), "DeleteBucket", "DELETE", "", Vec::new())
}

/// An image's name goes into a Dockerfile, so nothing that could be another line or instruction passes.
pub fn image_ref_ok(image: &str) -> Result<&str, String> {
    let ok = !image.is_empty() && image.len() <= 512 && image.bytes().all(|b| b.is_ascii_alphanumeric() || b"./:@_-".contains(&b));
    if ok { Ok(image) } else { Err(format!("{image:?} isn't an image's name.")) }
}

/// What Lambda builds the image from: a zip of the Dockerfile and the hook server.
pub fn code(image: &str) -> Vec<u8> {
    zip(&[("Dockerfile", DOCKERFILE.replace("@IMAGE@", image).as_bytes()), ("hooks.mjs", HOOK_SERVER.as_bytes())])
}

/// A zip of small files, stored as they are.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let len = |n: usize| u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes();
    let short = |n: usize| u16::try_from(n).unwrap_or(u16::MAX).to_le_bytes();
    let (mut out, mut dir) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let mut crc = flate2::Crc::new();
        crc.update(data);
        // version 2.0, no flags, stored, 1980-01-01, then the sums and lengths both records share
        let mut meta = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
        meta.extend(crc.sum().to_le_bytes());
        meta.extend(len(data.len()));
        meta.extend(len(data.len()));
        meta.extend(short(name.len()));
        meta.extend([0, 0]);
        let at = len(out.len());
        out.extend(*b"PK\x03\x04");
        out.extend(&meta);
        out.extend(name.as_bytes());
        out.extend(*data);
        dir.extend(*b"PK\x01\x02\x14\x00");
        dir.extend(&meta);
        dir.extend([0; 10]);
        dir.extend(at);
        dir.extend(name.as_bytes());
    }
    let at = len(out.len());
    let size = len(dir.len());
    out.extend(dir);
    out.extend(*b"PK\x05\x06\0\0\0\0");
    out.extend(short(files.len()));
    out.extend(short(files.len()));
    out.extend(size);
    out.extend(at);
    out.extend([0, 0]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image() -> Image {
        Image {
            region: "eu-west-1".into(),
            account: "111122223333".into(),
            name: image_name("peer-1", "work"),
            role_arn: "arn:aws:iam::111122223333:role/wisp-sandbox-build-role".into(),
            arm64: true,
            memory_mb: 2048,
        }
    }

    #[test]
    fn an_image_is_one_destinations_on_one_computer() {
        let n = image_name("peer-1", "work");
        assert!(n.len() <= 64 && n == image_name("peer-1", "work"));
        assert!(n != image_name("peer-2", "work") && n != image_name("peer-1", "home"));
        let (c, u) = (image().create(), image().update());
        assert_eq!((c.method, c.url.as_str()), ("POST", "https://lambda.eu-west-1.amazonaws.com/2025-09-09/microvm-images"));
        assert_eq!(
            (u.method, u.url),
            (
                "PUT",
                format!(
                    "https://lambda.eu-west-1.amazonaws.com/2025-09-09/microvm-images/arn:aws:lambda:eu-west-1:111122223333:microvm-image:{n}"
                )
            )
        );
        let b: Value = serde_json::from_slice(&c.body).unwrap();
        assert_eq!(b["codeArtifact"]["uri"], format!("s3://wisp-sandbox-111122223333-eu-west-1/{n}.zip"));
        assert_eq!((&b["tags"]["wisp-managed"], &b["cpuConfigurations"][0]["architecture"]), (&json!("true"), &json!("ARM_64")));
    }

    /// ADR-0192 §3.2: AWS keeps a `MicroVM`'s payload, so it holds the claim's hash and nothing secret.
    #[test]
    fn a_sandbox_starts_with_its_claims_hash_until_its_deadline() {
        let spec = CreateSpec { claim_hash: format!("sha256:{}", "c".repeat(64)), deadline_ms: Some(3_600_000), ..CreateSpec::default() };
        let c = run("eu-west-1", "arn:x", &spec, 0);
        let b: Value = serde_json::from_slice(&c.body).unwrap();
        assert_eq!((&b["maximumDurationInSeconds"], &b["clientToken"]), (&json!(3600), &json!("c".repeat(64))));
        let env: Value = serde_json::from_str(b["runHookPayload"].as_str().unwrap()).unwrap();
        assert_eq!(env, json!(spec.env()));
        assert_eq!(b["ingressNetworkConnectors"][0], "arn:aws:lambda:eu-west-1:aws:network-connector:aws-network-connector:HTTP_INGRESS");
        // never past what AWS allows
        let long = CreateSpec { deadline_ms: Some(i64::MAX), ..spec };
        let b: Value = serde_json::from_slice(&run("eu-west-1", "arn:x", &long, 0).body).unwrap();
        assert_eq!(b["maximumDurationInSeconds"], MAX_LIFE_S);
    }

    #[test]
    fn answers_read_back() {
        let v = json!({ "microvmId": "mvm-1", "endpoint": "abc.lambda-microvm.eu-west-1.on.aws", "state": "PENDING" });
        assert_eq!(parse_run(&v), Some(("mvm-1".into(), "https://abc.lambda-microvm.eu-west-1.on.aws".into())));
        assert_eq!(parse_run(&json!({ "microvmId": "mvm-1" })), None);
        let page = json!({ "nextToken": "n", "items": [
            { "microvmId": "a", "state": "RUNNING" }, { "microvmId": "b", "state": "TERMINATED" }, { "microvmId": "c", "state": "PENDING" },
        ]});
        assert_eq!(
            parse_list(&page),
            (vec![("a".into(), RemoteState::Running), ("c".into(), RemoteState::Starting)], Some("n".to_owned()))
        );
        let t = json!({ "authToken": { "X-aws-proxy-auth": "tok" } });
        assert_eq!(parse_token(&t, 0), Some(("tok".into(), 55 * 60_000)), "renewed before its hour is over");
        assert_eq!(parse_build(&json!({ "state": "UPDATE_FAILED" })), Build::Failed);
        let b: Value = serde_json::from_slice(&auth_token("eu-west-1", "mvm-1").body).unwrap();
        assert_eq!(b["allowedPorts"], json!([{ "port": 8080 }]), "never the hooks' port");
    }

    #[test]
    fn the_code_is_a_zip_of_the_dockerfile_and_its_hooks() {
        let z = code("ghcr.io/me/box:1");
        let text = String::from_utf8_lossy(&z);
        assert!(z.starts_with(b"PK\x03\x04") && text.contains("FROM ghcr.io/me/box:1\n") && text.contains("runHookPayload"));
        let end = &z[z.len() - 22..];
        let at = u32::from_le_bytes(end[16..20].try_into().unwrap()) as usize;
        assert!(end.starts_with(b"PK\x05\x06") && z[at..].starts_with(b"PK\x01\x02") && end[8..12] == [2, 0, 2, 0]);
        for bad in ["", "a\nRUN x", "a b", "$(x)"] {
            assert!(image_ref_ok(bad).is_err(), "{bad:?}");
        }
        assert_eq!(image_ref_ok(crate::IMAGE), Ok(crate::IMAGE));
    }

    #[test]
    fn the_bucket_is_the_accounts_own() {
        assert!(create_bucket("us-east-1", "1").body.is_empty(), "us-east-1 is refused as a location");
        assert!(String::from_utf8(create_bucket("eu-west-1", "1").body).unwrap().contains("<LocationConstraint>eu-west-1<"));
        let p = put_code("eu-west-1", "111122223333", "img", b"z".to_vec());
        assert_eq!(p.url, "https://wisp-sandbox-111122223333-eu-west-1.s3.eu-west-1.amazonaws.com/img.zip");
        assert!(p.headers.contains(&("x-amz-expected-bucket-owner".into(), "111122223333".into())));
    }
}
