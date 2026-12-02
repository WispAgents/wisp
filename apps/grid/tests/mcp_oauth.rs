//! MCP over OAuth 2.1 through the real edge (ADR-0156), as a harness meets it: `/api/mcp` with no token says where to
//! sign in (RFC 9728), the grid's metadata (RFC 8414), registration (RFC 7591), the consent page, the code for its PKCE
//! verifier, then MCP at that address as the person, by their role in the team today; a token opens nothing else.
//!
//! The box is this test binary: hostd runs `<bin> serve` with `WISP_BOX=1`, so `fake_box_serve` (the only test here
//! whose name holds "serve") answers as a box's wisp would, with the path and the headers it was sent.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::too_many_lines, clippy::many_single_char_names)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;
use wisp_grid::accounts::Poll;

#[test]
fn fake_box_serve() {
    if std::env::var("WISP_BOX").as_deref() != Ok("1") {
        return;
    }
    let port: u16 = std::env::var("WISP_PORT").unwrap().parse().unwrap();
    let l = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    let bound = l.local_addr().unwrap().port();
    let home = PathBuf::from(std::env::var("WISP_HOME").unwrap());
    let file = json!({ "url": format!("http://127.0.0.1:{bound}"), "port": bound, "pid": std::process::id() });
    std::fs::write(home.join("server.json"), file.to_string()).unwrap();
    for s in l.incoming().flatten() {
        let mut r = BufReader::new(s);
        let mut line = String::new();
        let _ = r.read_line(&mut line);
        let (mut got, mut len) = (Map::new(), 0usize);
        let mut h = String::new();
        while r.read_line(&mut h).is_ok_and(|n| n > 2) {
            if let Some((k, v)) = h.trim_end().split_once(':') {
                let k = k.trim().to_ascii_lowercase();
                if k == "content-length" {
                    len = v.trim().parse().unwrap_or(0);
                }
                got.insert(k, json!(v.trim()));
            }
            h.clear();
        }
        let mut body = vec![0; len];
        let _ = r.read_exact(&mut body);
        let out = json!({ "line": line.trim(), "headers": got }).to_string();
        let mut s = r.into_inner();
        let _ = write!(
            s,
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{out}",
            out.len()
        );
    }
}

struct Rig {
    grid: Arc<wisp_grid::edge::Grid>,
    port: u16,
    stop: CancellationToken,
    dir: PathBuf,
    web: reqwest::Client,
}

/// Every name under wisp.localhost is this machine.
struct Local;

impl reqwest::dns::Resolve for Local {
    fn resolve(&self, _: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async { Ok(Box::new(std::iter::once(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))) as reqwest::dns::Addrs) })
    }
}

async fn rig(name: &str) -> Rig {
    let dir = std::env::temp_dir().join(format!("wisp-grid-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (grid, port, stop) = wisp_grid::edge::dev(&dir, 0, std::env::current_exe().unwrap(), Vec::new(), 600_000).await.unwrap();
    let web =
        reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).dns_resolver(Arc::new(Local)).build().unwrap();
    Rig { grid, port, stop, dir, web }
}

const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
const CB: &str = "http://localhost:3118/callback";

impl Rig {
    fn at(&self, label: &str) -> String {
        format!("http://{label}.wisp.localhost:{}", self.port)
    }
    fn api(&self, path: &str) -> String {
        format!("{}{path}", self.grid.cfg.public_url)
    }
    fn device(&self, handle: &str) -> String {
        let a = &self.grid.accounts;
        let u = a.dev_user(handle).unwrap();
        let c = a.device_code("laptop").unwrap();
        a.decide(c["user_code"].as_str().unwrap(), &u.id, true).unwrap();
        match a.poll(c["device_code"].as_str().unwrap()).unwrap() {
            Poll::Token { token, .. } => token,
            other => panic!("{other:?}"),
        }
    }
    /// The grid's session cookie for `handle`, as their browser holds it.
    async fn browser(&self, handle: &str) -> String {
        let r = self.web.get(self.api(&format!("/auth/dev?handle={handle}"))).send().await.unwrap();
        r.headers().get("set-cookie").unwrap().to_str().unwrap().split(';').next().unwrap().to_owned()
    }
    fn authorize_url(&self, client: &str, resource: &str) -> String {
        let q = [
            ("response_type", "code"),
            ("client_id", client),
            ("redirect_uri", CB),
            ("code_challenge", CHALLENGE),
            ("code_challenge_method", "S256"),
            ("state", "st8"),
            ("resource", resource),
            ("scope", "mcp"),
        ];
        let q: Vec<String> = q.iter().map(|(k, v)| format!("{k}={}", wisp_grid::http::encode_component(v))).collect();
        self.api(&format!("/oauth/authorize?{}", q.join("&")))
    }
    /// The person at `cookie` answers the consent page for `resource`: where it sent the browser.
    async fn consent(&self, cookie: &str, client: &str, resource: &str, allow: bool) -> String {
        let page = self.web.get(self.authorize_url(client, resource)).header("cookie", cookie).send().await.unwrap();
        assert_eq!(page.status(), 200);
        let html = page.text().await.unwrap();
        let mut form: Vec<(String, String)> = Vec::new();
        for part in html.split(r#"<input type="hidden" name=""#).skip(1) {
            let (k, rest) = part.split_once('"').unwrap();
            let v = rest.split("value=\"").nth(1).unwrap().split('"').next().unwrap().replace("&amp;", "&").replace("&quot;", "\"");
            if !form.iter().any(|(n, _)| n == k) {
                form.push((k.to_owned(), v));
            }
        }
        form.push(("answer".into(), if allow { "allow" } else { "deny" }.into()));
        let r = self
            .web
            .post(self.api("/oauth/authorize"))
            .header("cookie", cookie)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(form_body(&form))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 302);
        r.headers().get("location").unwrap().to_str().unwrap().to_owned()
    }
    /// The whole sign-in for `resource` as `cookie`'s person: (access token, refresh token).
    async fn sign_in(&self, cookie: &str, client: &str, resource: &str) -> (String, String) {
        let back = self.consent(cookie, client, resource, true).await;
        let u = url::Url::parse(&back).unwrap();
        let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!((q["state"].as_str(), q["iss"].as_str()), ("st8", self.grid.cfg.public_url.as_str()), "{back}");
        let form = [
            ("grant_type", "authorization_code"),
            ("code", &q["code"]),
            ("redirect_uri", CB),
            ("client_id", client),
            ("code_verifier", VERIFIER),
            ("resource", resource),
        ];
        let (s, t) = send(
            self.web.post(self.api("/oauth/token")).header("content-type", "application/x-www-form-urlencoded").body(form_body(&form)),
        )
        .await;
        assert_eq!(s, 200, "{t}");
        (t["access_token"].as_str().unwrap().to_owned(), t["refresh_token"].as_str().unwrap().to_owned())
    }
    async fn mcp(&self, label: &str, token: &str) -> (u16, Value) {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        send(self.web.post(format!("{}/api/mcp", self.at(label))).bearer_auth(token).json(&body)).await
    }
    fn done(self) {
        self.stop.cancel();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A form body, as a browser or an OAuth client sends it.
fn form_body<K: AsRef<str>, V: AsRef<str>>(pairs: &[(K, V)]) -> String {
    let enc = wisp_grid::http::encode_component;
    pairs.iter().map(|(k, v)| format!("{}={}", enc(k.as_ref()), enc(v.as_ref()))).collect::<Vec<_>>().join("&")
}

async fn send(r: reqwest::RequestBuilder) -> (u16, Value) {
    let r = r.send().await.unwrap();
    let s = r.status().as_u16();
    (s, r.json::<Value>().await.unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_harness_signs_in_with_oauth_and_reaches_a_hub_s_mcp_as_its_person() {
    let g = rig("hub").await;
    let ada = g.device("ada");
    let _bo = g.device("bo");
    let _cy = g.device("cy");
    assert_eq!(send(g.web.post(g.api("/api/teams")).bearer_auth(&ada).json(&json!({ "slug": "acme", "name": "Acme" }))).await.0, 200);
    assert_eq!(
        send(g.web.post(g.api("/api/teams/acme/members")).bearer_auth(&ada).json(&json!({ "handle": "bo", "role": "member" }))).await.0,
        200
    );
    let resource = format!("{}/api/mcp", g.at("acme"));

    // 1. no token: the 401 a client signs in from, never a sign-in page
    let r = g.web.post(&resource).json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" })).send().await.unwrap();
    assert_eq!(r.status(), 401);
    let www = r.headers().get("www-authenticate").unwrap().to_str().unwrap().to_owned();
    let meta = format!("{}/.well-known/oauth-protected-resource/api/mcp", g.at("acme"));
    assert!(www.starts_with("Bearer ") && www.contains(&format!(r#"resource_metadata="{meta}""#)), "{www}");

    // 2. the resource's metadata (RFC 9728), then the grid's (RFC 8414)
    let (s, prm) = send(g.web.get(&meta)).await;
    assert_eq!((s, prm["resource"].as_str()), (200, Some(resource.as_str())), "{prm}");
    assert_eq!(prm["authorization_servers"], json!([g.grid.cfg.public_url]));
    let (s, asm) = send(g.web.get(g.api("/.well-known/oauth-authorization-server"))).await;
    assert_eq!(s, 200);
    assert_eq!(asm["issuer"], json!(g.grid.cfg.public_url));
    assert_eq!(asm["code_challenge_methods_supported"], json!(["S256"]));

    // 3. registration (RFC 7591)
    let (s, c) = send(
        g.web.post(asm["registration_endpoint"].as_str().unwrap()).json(&json!({ "client_name": "Test client", "redirect_uris": [CB] })),
    )
    .await;
    assert_eq!(s, 201, "{c}");
    let client = c["client_id"].as_str().unwrap().to_owned();

    // 4. the browser: signed out, sent to sign in and back; signed in, the consent page names the client, place and role
    let r = g.web.get(g.authorize_url(&client, &resource)).send().await.unwrap();
    assert_eq!(r.status(), 302);
    assert!(r.headers().get("location").unwrap().to_str().unwrap().starts_with("/auth/dev?next=%2Foauth%2Fauthorize"));
    let bo_web = g.browser("bo").await;
    let page = g.web.get(g.authorize_url(&client, &resource)).header("cookie", &bo_web).send().await.unwrap().text().await.unwrap();
    assert!(
        page.contains("Let “Test client” use the Acme team&#39;s hub?") || page.contains("Let “Test client” use the Acme team's hub?"),
        "{page}"
    );
    assert!(page.contains("as <b>bo</b> (member)"), "{page}");
    // Don't allow: the client hears access_denied, with its state
    let denied = g.consent(&bo_web, &client, &resource, false).await;
    assert!(denied.starts_with(CB) && denied.contains("error=access_denied") && denied.contains("state=st8"), "{denied}");

    // 5. allowed: the code and its verifier, for tokens bound to this hub
    let (access, refresh) = g.sign_in(&bo_web, &client, &resource).await;
    assert!(access.starts_with("wgm_") && refresh.starts_with("wgr_"));

    // MCP at the hub as bo, a member: the token itself never reaches the box
    let (s, saw) = g.mcp("acme", &access).await;
    assert_eq!(s, 200, "{saw}");
    assert!(saw["line"].as_str().unwrap().starts_with("POST /api/mcp "), "{saw}");
    assert_eq!(saw["headers"]["x-wisp-proxy-via"], "member", "{saw}");
    assert!(saw["headers"].get("authorization").is_none(), "{saw}");

    // nothing else at that address, and no other address
    let (s, v) = send(g.web.post(format!("{}/api/cmd", g.at("acme"))).bearer_auth(&access).json(&json!({ "cmd": "x" }))).await;
    assert!(s == 403 && v["error"].as_str().unwrap().contains("/api/mcp"), "{s} {v}");
    let r = g.web.post(format!("{}/api/mcp", g.at("ada"))).bearer_auth(&access).json(&json!({})).send().await.unwrap();
    assert_eq!(r.status(), 401);
    assert!(r.headers().get("www-authenticate").unwrap().to_str().unwrap().contains(r#"error="invalid_token""#));
    assert_eq!(send(g.web.get(g.api("/api/me")).bearer_auth(&access)).await.0, 401, "none of the grid's own API");

    // a hub you aren't in: refused on the consent page
    let cy_web = g.browser("cy").await;
    let r = g.web.get(g.authorize_url(&client, &resource)).header("cookie", &cy_web).send().await.unwrap();
    assert_eq!(r.status(), 403);

    // refreshing rotates; the old refresh token again revokes the grant
    let form = [("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("client_id", client.as_str())];
    let (s, t2) =
        send(g.web.post(g.api("/oauth/token")).header("content-type", "application/x-www-form-urlencoded").body(form_body(&form))).await;
    assert_eq!(s, 200, "{t2}");
    let access2 = t2["access_token"].as_str().unwrap().to_owned();
    assert_eq!(g.mcp("acme", &access2).await.0, 200);
    assert_eq!(g.mcp("acme", &access).await.0, 401, "the access token before is replaced");

    // bo leaves the team: the token opens nothing there from the next request
    assert_eq!(send(g.web.delete(g.api("/api/teams/acme/members/bo")).bearer_auth(&ada)).await.0, 200);
    assert_eq!(g.mcp("acme", &access2).await.0, 401);

    let (s, e) =
        send(g.web.post(g.api("/oauth/token")).header("content-type", "application/x-www-form-urlencoded").body(form_body(&form))).await;
    assert!(s == 400 && e["error"] == "invalid_grant", "{s} {e}");
    g.done();
}

/// Your own cloud wisp the same way; "sign out everywhere" takes the grant with everything else.
#[tokio::test(flavor = "multi_thread")]
async fn your_own_wisp_over_oauth_until_you_sign_out_everywhere() {
    let g = rig("own").await;
    let _ada = g.device("ada");
    let (_, c) = send(g.web.post(g.api("/oauth/register")).json(&json!({ "client_name": "Codex", "redirect_uris": [CB] }))).await;
    let client = c["client_id"].as_str().unwrap().to_owned();
    let web = g.browser("ada").await;
    let resource = format!("{}/api/mcp", g.at("ada"));
    let (access, _) = g.sign_in(&web, &client, &resource).await;
    let (s, saw) = g.mcp("ada", &access).await;
    assert_eq!(s, 200, "{saw}");
    assert!(saw["headers"].get("x-wisp-proxy-via").is_none(), "the person themselves: {saw}");
    // the PKCE verifier must match: a stolen code is no good without it
    let back = g.consent(&web, &client, &resource, true).await;
    let code = url::Url::parse(&back).unwrap().query_pairs().find(|(k, _)| k == "code").unwrap().1.into_owned();
    let wrong = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", CB),
        ("client_id", client.as_str()),
        ("code_verifier", &"x".repeat(43)),
    ];
    let (s, e) =
        send(g.web.post(g.api("/oauth/token")).header("content-type", "application/x-www-form-urlencoded").body(form_body(&wrong))).await;
    assert!(s == 400 && e["error"] == "invalid_grant", "{s} {e}");

    wisp_grid::offboard::sign_out(&g.grid.db, "ada", "test", g.grid.clock.now_ms()).unwrap();
    assert_eq!(g.mcp("ada", &access).await.0, 401);
    g.done();
}
