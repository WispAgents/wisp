//! A self-TLS sandbox (ADR-0192 §3.3.3), end to end: `wisp serve` as a BYOC box with `WISP_SANDBOX_SELF_TLS=1`
//! prints its certificate's pin once, serves only TLS, and the host's pinned client (`wisp_sandbox::pin`) reaches it
//! with that pin and is refused with any other. The claim then goes over that channel.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::BufRead as _;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::json;
use sha2::Digest as _;

fn client(pin: &str) -> reqwest::Client {
    reqwest::Client::builder().tls_backend_preconfigured(wisp_sandbox::pin::config(pin).unwrap()).no_proxy().build().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_self_tls_sandbox_is_reached_by_its_pin_and_by_no_other_certificate() {
    let dir = common::temp("serve-selftls");
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let nonce = [5u8; 32];
    let hex = wisp_cloudsign::hex;
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_wisp"));
    common::isolate(&mut cmd, &dir);
    for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("WISP_")) {
        cmd.env_remove(k);
    }
    let mut child = cmd
        .arg("serve")
        .env("WISP_HOME", dir.join("box"))
        .env("WISP_HOST", "127.0.0.1")
        .env("WISP_PORT", port.to_string())
        .env("WISP_SANDBOX", "1")
        .env("WISP_SANDBOX_CLAIM", format!("sha256:{}", hex(&sha2::Sha256::digest(nonce))))
        .env("WISP_SANDBOX_SELF_TLS", "1")
        .env("WISP_WEB_DIR", dir.join("no-web"))
        .env("WISP_UPDATE_CHECK", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(std::fs::File::create(dir.join("box.log")).unwrap())
        .spawn()
        .unwrap();
    // its pin, the one line it prints
    let out = child.stdout.take().unwrap();
    let pin = tokio::task::spawn_blocking(move || {
        std::io::BufReader::new(out).lines().map_while(Result::ok).find_map(|l| l.strip_prefix("WISP_SANDBOX_TLS_PIN=").map(str::to_owned))
    })
    .await
    .unwrap()
    .unwrap_or_else(|| panic!("no pin printed: {}", std::fs::read_to_string(dir.join("box.log")).unwrap_or_default()));
    assert!(pin.starts_with("sha256:") && pin.len() == 71, "{pin}");
    let url = format!("https://127.0.0.1:{port}");
    let good = client(&pin);
    let mut health = None;
    for _ in 0..100 {
        if let Ok(r) = good.get(format!("{url}/api/health")).send().await {
            health = Some(r.status().as_u16());
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(health, Some(200), "its health, over its own TLS");
    // another pin: the handshake fails before any request is sent; plain HTTP gets no answer either
    let other = client(&format!("sha256:{}", "00".repeat(32)));
    assert!(other.get(format!("{url}/api/health")).send().await.is_err());
    assert!(reqwest::Client::new().get(format!("http://127.0.0.1:{port}/api/health")).send().await.is_err());
    // the claim over the pinned channel, then the bearer speaks
    let bearer = format!("wsb_0123abcd_{}", "e".repeat(64));
    let r = good
        .post(format!("{url}/api/sandbox/claim"))
        .json(&json!({ "nonce": hex(&nonce), "bearer": bearer, "env": {} }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap_or_default());
    let cmd = |b: Option<&str>| {
        let mut r =
            good.post(format!("{url}/api/cmd")).header("idempotency-key", "t1").json(&json!({ "cmd": "settings.list", "args": {} }));
        if let Some(b) = b {
            r = r.bearer_auth(b);
        }
        r.send()
    };
    let r = cmd(Some(&bearer)).await.unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap_or_default());
    assert_eq!(cmd(None).await.unwrap().status(), 401, "no bearer, no command");
    let _ = child.kill();
    let _ = child.wait();
}

/// The sandbox image sets `WISP_SANDBOX=1`: started by hand with no claim, its wisp would serve anyone who reaches
/// it. It refuses to start instead, and says how a sandbox is meant to be started.
#[test]
fn a_sandbox_wisp_with_no_claim_refuses_to_start() {
    let dir = common::temp("serve-noclaim");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_wisp"));
    common::isolate(&mut cmd, &dir);
    for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("WISP_")) {
        cmd.env_remove(k);
    }
    let out = cmd
        .arg("serve")
        .env("WISP_HOME", dir.join("box"))
        .env("WISP_HOST", "127.0.0.1")
        .env("WISP_PORT", "0")
        .env("WISP_SANDBOX", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("WISP_SANDBOX=1 needs WISP_SANDBOX_CLAIM"), "{said}");
    assert!(!dir.join("box").join("server.json").exists(), "it never served");
}
