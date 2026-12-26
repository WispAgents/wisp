//! wisp.sandbox-docker's pure half (ADR-0192 §6.1): the `docker run` it makes a sandbox with, what `docker ps`,
//! `docker port` and `docker info` print read back, and whether the engine keeps a box from this computer. Sans-IO:
//! the host runs the argv through `Proc` and hands the output here.
//!
//! Nothing secret is ever in the argv: `docker inspect` (and anyone who can run it) sees every `-e`. The box gets its
//! sign-ins and env in its claim (§3.2), over the published port, after it's up.

use std::collections::BTreeMap;

use serde_json::Value;
use wisp_sandbox_api::provider::{CreateSpec, RemoteSandbox, RemoteState};

/// The image a sandbox runs unless the destination names another (`image`).
pub const IMAGE: &str = "ghcr.io/wispagents/sandbox:slim";
/// The bridge every sandbox joins: inter-container traffic off (`enable_icc=false`), so one box can't reach another.
pub const NETWORK: &str = "wisp-sandboxes";
/// The port wisp serves on inside the box; published on 127.0.0.1 only, on a port the engine picks.
pub const PORT: u16 = 4477;
/// What `docker ps` is filtered by: every container wisp made.
pub const MANAGED: &str = "wisp-managed=true";

/// Said beside a Docker destination on a desktop engine (Docker Desktop, `OrbStack`, a Podman machine): the box shares a
/// VM whose gateway reaches this computer, so it's a clean environment, not a wall (§3.5).
pub const NOT_ISOLATION: &str = "A clean environment, not isolation from this computer. For code you don't trust, use a cloud destination.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Engine {
    #[default]
    Docker,
    Podman,
}

impl Engine {
    /// `engine` from the destination's config; anything else is Docker.
    pub fn from_config(v: Option<&str>) -> Self {
        match v.map(str::trim) {
            Some(s) if s.eq_ignore_ascii_case("podman") => Self::Podman,
            _ => Self::Docker,
        }
    }
    pub fn bin(self) -> &'static str {
        match self {
            Self::Docker => "docker",
            Self::Podman => "podman",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Docker => "Docker",
            Self::Podman => "Podman",
        }
    }
}

/// The OCI runtime a box runs under: `runsc` (gVisor) when the engine has it and the destination doesn't say `runc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Runtime {
    #[default]
    Runc,
    Runsc,
}

impl Runtime {
    /// The destination's `runtime` (`runc`/`runsc`), else runsc when the engine has it.
    pub fn pick(config: Option<&str>, has_runsc: bool) -> Self {
        match config.map(str::trim) {
            Some("runc") => Self::Runc,
            Some("runsc") => Self::Runsc,
            _ if has_runsc => Self::Runsc,
            _ => Self::Runc,
        }
    }
}

/// How one box is made, beside its spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOpts {
    pub image: String,
    pub runtime: Runtime,
    /// The engine runs in a VM on a desktop OS: the box's entrypoint drops traffic to the host's gateway, best effort
    /// (`WISP_SANDBOX_BLOCK_HOST=1`).
    pub block_host: bool,
    /// Docker's bridge option; Podman's networks take none.
    pub engine: Engine,
}

/// `wisp-sb-<sandbox id>`: one name per sandbox, so a retried create can't make two.
pub fn container_name(sandbox_id: &str) -> String {
    format!("wisp-sb-{sandbox_id}")
}

/// `os` (`std::env::consts::OS`) runs its engine in a VM that reaches this computer: everything but Linux.
pub fn desktop_engine(os: &str) -> bool {
    os != "linux"
}

/// The note a Docker destination carries on `os`, if any.
pub fn note_for(os: &str) -> Option<&'static str> {
    desktop_engine(os).then_some(NOT_ISOLATION)
}

/// `docker network create` for [`NETWORK`].
pub fn network_args(engine: Engine) -> Vec<String> {
    let mut a = vec!["network".to_owned(), "create".to_owned()];
    if engine == Engine::Docker {
        a.extend(["-o".to_owned(), "com.docker.network.bridge.enable_icc=false".to_owned()]);
    }
    a.push(NETWORK.to_owned());
    a
}

fn cpus(millis: u32) -> String {
    let (whole, part) = (millis / 1000, millis % 1000);
    if part == 0 { whole.to_string() } else { format!("{whole}.{part:03}").trim_end_matches('0').to_owned() }
}

/// The `docker run` (without the program) that makes `spec`'s box: detached, on [`NETWORK`], its port on loopback only,
/// its home on its own volume, hardened, labelled, with only `spec.env()`'s variables (never a secret).
pub fn run_args(spec: &CreateSpec, o: &RunOpts) -> Vec<String> {
    let mut a: Vec<String> = ["run", "-d", "--init", "--restart=no"].map(str::to_owned).to_vec();
    a.extend(["--name".to_owned(), container_name(&spec.sandbox_id)]);
    a.extend(["--network".to_owned(), NETWORK.to_owned()]);
    a.extend(["-p".to_owned(), format!("127.0.0.1::{PORT}")]);
    // an anonymous volume: it lives as long as the container (`rm -v` deletes both)
    a.extend(["-v".to_owned(), "/home/wisp".to_owned()]);
    match o.runtime {
        Runtime::Runc if o.block_host => {
            // root only for the image's entrypoint (wisp-sandbox-entry): it fences the host off with NET_ADMIN, then
            // drops to uid 1000 with SETUID/SETGID/SETPCAP, keeping no capability at all and no_new_privs
            a.extend(["--cap-drop=ALL", "--security-opt=no-new-privileges", "--pids-limit=512"].map(str::to_owned));
            a.extend(["NET_ADMIN", "SETUID", "SETGID", "SETPCAP"].map(|c| format!("--cap-add={c}")));
        }
        Runtime::Runc => {
            a.extend(["--cap-drop=ALL", "--security-opt=no-new-privileges", "--pids-limit=512", "--user=1000:1000"].map(str::to_owned));
        }
        Runtime::Runsc => {
            // gVisor's own kernel is the wall; the few capabilities a root-ish box could abuse still go
            a.extend(
                [
                    "--runtime=runsc",
                    "--shm-size=512m",
                    "--cap-drop=NET_RAW",
                    "--cap-drop=MKNOD",
                    "--cap-drop=AUDIT_WRITE",
                    "--security-opt=no-new-privileges",
                ]
                .map(str::to_owned),
            );
        }
    }
    if let Some(m) = spec.cpu_millis.filter(|m| *m > 0) {
        a.push(format!("--cpus={}", cpus(m)));
    }
    if let Some(mb) = spec.memory_mb.filter(|m| *m > 0) {
        a.push(format!("--memory={mb}m"));
    }
    let mut labels = spec.labels.clone();
    if !spec.name.is_empty() {
        labels.insert("wisp-name".into(), spec.name.clone());
    }
    for (k, v) in &labels {
        a.extend(["--label".to_owned(), format!("{k}={v}")]);
    }
    let mut env = spec.env();
    env.insert("WISP_PORT".into(), PORT.to_string());
    if o.block_host {
        env.insert("WISP_SANDBOX_BLOCK_HOST".into(), "1".into());
    }
    for (k, v) in &env {
        a.extend(["-e".to_owned(), format!("{k}={v}")]);
    }
    a.push(o.image.clone());
    a.extend(["wisp".to_owned(), "serve".to_owned()]);
    a
}

/// `docker port <id> 4477/tcp`'s loopback port (it may print an IPv6 line too).
pub fn parse_port(out: &str) -> Option<u16> {
    out.lines().filter_map(|l| l.trim().strip_prefix("127.0.0.1:")).find_map(|p| p.parse().ok())
}

/// The endpoint a published loopback port is reached at.
pub fn endpoint(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// An engine's container state word as a sandbox's.
pub fn state_of(s: &str) -> RemoteState {
    match s.trim().to_ascii_lowercase().as_str() {
        "running" => RemoteState::Running,
        "created" | "restarting" | "configured" | "initialized" => RemoteState::Starting,
        "paused" => RemoteState::Asleep,
        _ => RemoteState::Gone,
    }
}

/// Why a container ended, from `<OOMKilled> <ExitCode>`. A kill from outside and one for memory both exit with 137.
pub fn ended(inspect: &str) -> String {
    match inspect.split_whitespace().collect::<Vec<_>>()[..] {
        ["true", _] => "it ran out of memory".into(),
        [_, "137"] => "it was killed".into(),
        [_, "0" | "143"] => "it was stopped".into(),
        [_, code] => format!("it exited with code {code}"),
        _ => String::new(),
    }
}

/// Labels as Docker prints them (`a=b,c=d`) or as Podman does (an object).
fn labels(v: Option<&Value>) -> BTreeMap<String, String> {
    match v {
        Some(Value::String(s)) => {
            s.split(',').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.trim().to_owned(), v.to_owned())).collect()
        }
        Some(Value::Object(m)) => m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect(),
        _ => BTreeMap::new(),
    }
}

fn row(v: &Value) -> Option<RemoteSandbox> {
    let id = v.get("ID").or_else(|| v.get("Id")).and_then(Value::as_str)?.to_owned();
    let l = labels(v.get("Labels"));
    if l.get("wisp-managed").map(String::as_str) != Some("true") {
        return None;
    }
    let sandbox = l.get("wisp-sandbox").cloned().unwrap_or_default();
    if sandbox.is_empty() {
        return None;
    }
    Some(RemoteSandbox {
        id,
        name: l.get("wisp-name").cloned().unwrap_or_default(),
        host: l.get("wisp-host").cloned().unwrap_or_default(),
        state: state_of(v.get("State").and_then(Value::as_str).unwrap_or_default()),
        sandbox,
    })
}

/// `ps -a --filter label=wisp-managed=true --format '{{json .}}'`: one object a line (Docker, Podman), or one array
/// (`podman ps --format json`). Lines that aren't wisp's, or aren't JSON, are skipped.
pub fn parse_ps(out: &str) -> Vec<RemoteSandbox> {
    let t = out.trim();
    if t.starts_with('[') {
        return serde_json::from_str::<Vec<Value>>(t).map(|vs| vs.iter().filter_map(row).collect()).unwrap_or_default();
    }
    t.lines().filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok()).filter_map(|v| row(&v)).collect()
}

/// `docker info --format '{{json .Runtimes}}'` names `runsc` (gVisor installed).
pub fn has_runsc(out: &str) -> bool {
    serde_json::from_str::<Value>(out.trim()).ok().and_then(|v| v.as_object().map(|m| m.contains_key("runsc"))).unwrap_or(false)
}

/// An engine's "it's not there" (inspect, rm): the container is gone already.
pub fn no_such(stderr: &str) -> bool {
    let s = stderr.to_ascii_lowercase();
    s.contains("no such") || s.contains("no container with")
}

/// `network create`'s "it's there already".
pub fn already_exists(stderr: &str) -> bool {
    stderr.to_ascii_lowercase().contains("already exists")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> CreateSpec {
        CreateSpec {
            sandbox_id: "0123abcd".into(),
            name: "fix the login".into(),
            claim_hash: format!("sha256:{}", "a".repeat(64)),
            deadline_ms: Some(1_000),
            cpu_millis: Some(1500),
            memory_mb: Some(2048),
            labels: BTreeMap::from([
                ("wisp-managed".into(), "true".into()),
                ("wisp-host".into(), "h0011".into()),
                ("wisp-sandbox".into(), "0123abcd".into()),
            ]),
            self_tls: false,
        }
    }

    fn opts(runtime: Runtime, block_host: bool) -> RunOpts {
        RunOpts { image: IMAGE.into(), runtime, block_host, engine: Engine::Docker }
    }

    /// ADR-0192 edge case (Docker's request builder): the `docker run` a box is made with holds the claim's hash and
    /// nothing a secret could be: no nonce, bearer, sign-in or user env var reaches `docker inspect`.
    #[test]
    fn a_container_says_why_it_ended() {
        assert_eq!(ended("true 137\n"), "it ran out of memory");
        assert_eq!(ended("false 137"), "it was killed");
        assert_eq!(ended("false 143"), "it was stopped");
        assert_eq!(ended("false 2"), "it exited with code 2");
        assert_eq!(ended(""), "");
    }

    #[test]
    fn secrets_never_appear_in_provider_create_request() {
        let a = run_args(&spec(), &opts(Runtime::Runc, true));
        let envs: Vec<&str> = a.windows(2).filter(|w| w[0] == "-e").map(|w| w[1].as_str()).collect();
        assert_eq!(
            envs,
            [
                "WISP_HOST=0.0.0.0",
                "WISP_PORT=4477",
                "WISP_SANDBOX=1",
                "WISP_SANDBOX_BLOCK_HOST=1",
                &format!("WISP_SANDBOX_CLAIM=sha256:{}", "a".repeat(64)),
                "WISP_SANDBOX_DEADLINE=1000",
            ]
        );
        let all = a.join(" ").to_ascii_uppercase();
        for bad in ["WSB_", "TOKEN", "API_KEY", "SECRET", "OAUTH"] {
            assert!(!all.contains(bad), "{bad} in {all}");
        }
    }

    #[test]
    fn a_runc_box_is_hardened_published_on_loopback_and_labelled() {
        let a = run_args(&spec(), &opts(Runtime::Runc, false));
        let all = a.join(" ");
        assert!(
            all.starts_with("run -d --init --restart=no --name wisp-sb-0123abcd --network wisp-sandboxes -p 127.0.0.1::4477 -v /home/wisp")
        );
        for want in
            ["--cap-drop=ALL", "--security-opt=no-new-privileges", "--pids-limit=512", "--user=1000:1000", "--cpus=1.5", "--memory=2048m"]
        {
            assert!(a.iter().any(|x| x == want), "{want} missing: {all}");
        }
        assert!(all.contains("--label wisp-name=fix the login") || a.iter().any(|x| x == "wisp-name=fix the login"));
        assert!(!all.contains("BLOCK_HOST"), "Linux engines need no firewall: {all}");
        assert_eq!(&a[a.len() - 3..], [IMAGE, "wisp", "serve"]);
    }

    /// ADR-0192 §3.5: with the fence, the box starts as root with only what the entrypoint needs to put it up and to
    /// drop root for good; without it, as uid 1000 from the start.
    #[test]
    fn a_fenced_box_starts_as_root_with_only_the_fences_capabilities() {
        let a = run_args(&spec(), &opts(Runtime::Runc, true));
        assert!(!a.iter().any(|x| x.starts_with("--user")), "{a:?}");
        let added: Vec<&str> = a.iter().filter_map(|x| x.strip_prefix("--cap-add=")).collect();
        assert_eq!(added, ["NET_ADMIN", "SETUID", "SETGID", "SETPCAP"]);
        assert!(a.iter().any(|x| x == "--cap-drop=ALL") && a.iter().any(|x| x == "--security-opt=no-new-privileges"));
        let plain = run_args(&spec(), &opts(Runtime::Runc, false));
        assert!(plain.iter().any(|x| x == "--user=1000:1000") && !plain.iter().any(|x| x.starts_with("--cap-add")));
    }

    #[test]
    fn a_runsc_box_runs_under_gvisor_and_keeps_its_user() {
        let a = run_args(&spec(), &opts(Runtime::Runsc, false));
        assert!(a.iter().any(|x| x == "--runtime=runsc") && a.iter().any(|x| x == "--shm-size=512m"));
        assert!(!a.iter().any(|x| x == "--cap-drop=ALL" || x.starts_with("--user")));
        assert_eq!(Runtime::pick(None, true), Runtime::Runsc);
        assert_eq!(Runtime::pick(Some("runc"), true), Runtime::Runc);
        assert_eq!(Runtime::pick(None, false), Runtime::Runc);
    }

    /// ADR-0192 §3.5: Docker Desktop, `OrbStack` and a Podman machine share a VM whose gateway reaches this computer.
    #[test]
    fn a_docker_destination_on_a_desktop_engine_says_it_is_not_isolation() {
        assert_eq!(note_for("macos"), Some(NOT_ISOLATION));
        assert_eq!(note_for("windows"), Some(NOT_ISOLATION));
        assert_eq!(note_for("linux"), None);
        assert!(NOT_ISOLATION.contains("not isolation"));
    }

    #[test]
    fn ps_reads_docker_lines_and_podman_arrays_and_skips_others() {
        let docker = r#"{"ID":"c1","Names":"wisp-sb-0123abcd","Labels":"wisp-host=h0011,wisp-managed=true,wisp-name=fix it,wisp-sandbox=0123abcd","State":"running"}
not json
{"ID":"c2","Labels":"com.example=1","State":"running"}
{"ID":"c3","Labels":"wisp-managed=true,wisp-sandbox=feedbeef","State":"exited"}"#;
        let got = parse_ps(docker);
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[0],
            RemoteSandbox {
                id: "c1".into(),
                sandbox: "0123abcd".into(),
                name: "fix it".into(),
                host: "h0011".into(),
                state: RemoteState::Running
            }
        );
        assert_eq!(got[1].state, RemoteState::Gone);
        let podman = r#"[{"Id":"p1","Labels":{"wisp-managed":"true","wisp-sandbox":"0badf00d","wisp-host":"h2"},"State":"paused"}]"#;
        let got = parse_ps(podman);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].id.as_str(), got[0].state), ("p1", RemoteState::Asleep));
        assert_eq!(parse_ps(""), Vec::new());
    }

    #[test]
    fn port_runtimes_and_engine_words_parse() {
        assert_eq!(parse_port("0.0.0.0:1\n[::1]:55002\n127.0.0.1:55001\n"), Some(55001));
        assert_eq!(parse_port("[::]:55001"), None, "only a loopback publish is used");
        assert_eq!(endpoint(55001), "http://127.0.0.1:55001");
        assert!(has_runsc(r#"{"io.containerd.runc.v2":{},"runc":{},"runsc":{"path":"/usr/bin/runsc"}}"#));
        assert!(!has_runsc(r#"{"runc":{}}"#) && !has_runsc("garbage"));
        assert_eq!(Engine::from_config(Some(" Podman ")), Engine::Podman);
        assert_eq!(Engine::from_config(None).bin(), "docker");
        assert_eq!(network_args(Engine::Docker).join(" "), "network create -o com.docker.network.bridge.enable_icc=false wisp-sandboxes");
        assert_eq!(network_args(Engine::Podman).join(" "), "network create wisp-sandboxes");
        assert_eq!((cpus(2000), cpus(250), cpus(1500)), ("2".into(), "0.25".into(), "1.5".into()));
        assert!(no_such("Error: No such container: c1") && already_exists("network with name wisp-sandboxes already exists"));
    }
}
