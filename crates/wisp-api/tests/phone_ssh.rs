//! The phone app on an SSH computer (ADR-0171), against a real socket: its page (`https://localhost`) reaches wisp
//! through a tunnel on a port the phone picked, with the loopback token from server.json as a Bearer. That token
//! stands in for Host and Origin and makes the answer readable by the app's page; without it nothing changes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use serde_json::Value;
use support::{config, json_h, send, start};

#[tokio::test]
async fn the_phone_reads_and_writes_with_the_loopback_token_and_nothing_else_does() {
    let home = std::env::temp_dir().join(format!("wisp-api-phone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mut cfg = config();
    cfg.home = Some(home.clone());
    let (s, _) = start(cfg).await;
    let p = s.addr.port();

    let file = home.join("server.json");
    let sj: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let token = sj["token"].as_str().unwrap().to_owned();
    assert_eq!(token.len(), 64, "a derived token, never the master");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600, "the user's alone");
    }

    let bearer = format!("Bearer {token}");
    // the phone's tunnel listens on a port of its own: Host isn't ours
    let host = "127.0.0.1:52011";
    let app = [("host", host), ("origin", "https://localhost"), ("authorization", bearer.as_str())];

    // the preflight: answered for the app's origin, nothing for another
    let pre = send(p, "OPTIONS", "/api/settings", &[("origin", "https://localhost"), ("access-control-request-method", "POST")], b"").await;
    assert_eq!((pre.status, pre.h("access-control-allow-origin")), (204, Some("https://localhost")));
    let other =
        send(p, "OPTIONS", "/api/settings", &[("origin", "https://evil.example"), ("access-control-request-method", "POST")], b"").await;
    assert!(other.h("access-control-allow-origin").is_none());

    // a read and a write from the app's page, readable by it
    let r = send(p, "GET", "/api/settings", &app, b"").await;
    assert_eq!((r.status, r.h("access-control-allow-origin")), (200, Some("https://localhost")));
    let w = send(p, "POST", "/api/sessions/s1/reply", &[app[0], app[1], app[2], json_h()], b"{}").await;
    assert_eq!((w.status, w.h("access-control-allow-origin")), (200, Some("https://localhost")));

    // without the token: the Host and Origin checks as before, and no CORS for a page on localhost
    let no = send(p, "GET", "/api/settings", &[("host", host), ("origin", "https://localhost")], b"").await;
    assert_eq!(no.status, 403);
    let local = send(p, "GET", "/api/settings", &[("origin", "https://localhost")], b"").await;
    assert_eq!(local.status, 200);
    assert!(local.h("access-control-allow-origin").is_none(), "a page at https://localhost can't read wisp without the token");
    let wrong =
        send(p, "GET", "/api/settings", &[("host", host), ("origin", "https://localhost"), ("authorization", "Bearer nope")], b"").await;
    assert_eq!(wrong.status, 403);
    assert!(wrong.h("access-control-allow-origin").is_none());

    s.shutdown().await;
    let _ = std::fs::remove_dir_all(&home);
}
