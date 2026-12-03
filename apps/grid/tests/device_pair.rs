//! *Add to your phone* through the grid (ADR-0161): wisp on a signed-in computer asks `POST /api/device/pair` for a
//! one-time code and shows it as a QR; the phone app (another origin, no account yet) redeems it at
//! `POST /api/device/pair/redeem` for its own device token, once. Only a device may ask; the answer's shape is the
//! device flow's, so the phone keeps one path for both.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use serde_json::{Value, json};
use wisp_grid::accounts::Poll;

async fn grid() -> (std::sync::Arc<wisp_grid::edge::Grid>, u16, tokio_util::sync::CancellationToken, PathBuf) {
    let dir = std::env::temp_dir().join(format!("wisp-grid-pair-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (grid, port, stop) = wisp_grid::edge::dev(&dir, 0, PathBuf::from("/nonexistent/wisp"), Vec::new(), 600_000).await.unwrap();
    (grid, port, stop, dir)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computers_qr_code_signs_the_phone_in_once() {
    let (g, port, _stop, _dir) = grid().await;
    let url = |p: &str| format!("http://wisp.localhost:{port}{p}");
    let web = reqwest::Client::builder().no_proxy().resolve("wisp.localhost", ([127, 0, 0, 1], port).into()).build().unwrap();
    let a = &g.accounts;
    let ada = a.dev_user("ada").unwrap();
    let c = a.device_code("studio (wisp)").unwrap();
    a.decide(c["user_code"].as_str().unwrap(), &ada.id, true).unwrap();
    let Poll::Token { token: studio, .. } = a.poll(c["device_code"].as_str().unwrap()).unwrap() else { panic!("no token") };

    // nobody, or a made-up token, gets no code
    let anon = web.post(url("/api/device/pair")).json(&json!({})).send().await.unwrap();
    assert_eq!(anon.status().as_u16(), 401);
    let fake = web.post(url("/api/device/pair")).bearer_auth("wgd_nope").json(&json!({})).send().await.unwrap();
    assert_eq!(fake.status().as_u16(), 401);

    let made: Value = web.post(url("/api/device/pair")).bearer_auth(&studio).json(&json!({})).send().await.unwrap().json().await.unwrap();
    let code = made["code"].as_str().unwrap().to_owned();
    assert!(code.starts_with("wgp_"), "{made}");
    assert!(made["grid"].as_str().unwrap().starts_with("http"), "where the phone redeems it: {made}");
    assert!(made["expiresAt"].as_i64().unwrap() > 0);

    // the phone: no bearer, from its webview's origin
    let redeem = |name: &'static str| {
        web.post(url("/api/device/pair/redeem")).header("origin", "https://localhost").json(&json!({ "code": code, "name": name })).send()
    };
    let r = redeem("Pixel 9 (wisp app)").await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(r.headers()["access-control-allow-origin"], "*");
    let got: Value = r.json().await.unwrap();
    let phone = got["token"].as_str().unwrap();
    assert!(phone.starts_with("wgd_") && phone != studio);
    assert_eq!(got["user"]["handle"], "ada");
    let me = web.get(url("/api/me")).bearer_auth(phone).send().await.unwrap();
    assert_eq!(me.status().as_u16(), 200, "the phone is signed in as ada");

    // once
    let again = redeem("someone else").await.unwrap();
    assert_eq!(again.status().as_u16(), 400);
    assert_eq!(again.json::<Value>().await.unwrap()["error"], "invalid_grant");

    // audited, naming the computer that showed the code
    let audit: Vec<String> =
        g.db.with(|c| c.prepare("SELECT meta FROM audit WHERE action = 'device.pair'")?.query_map([], |r| r.get(0))?.collect()).unwrap();
    assert_eq!(audit.len(), 1);
}
