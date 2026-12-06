//! ADR-0181: a computer's live guest link, end to end through the grid. wisp on the computer makes it with its device
//! token (`POST /api/guests`); the link opens in the first browser that asks and no other; what reaches the computer is
//! the guest's path marked `x-wisp-route: guest` with none of the grid's credentials; offline, the guest is told so.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::many_single_char_names)]

use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper_util::rt::{TokioExecutor, TokioIo};
use serde_json::{Value, json};
use wisp_grid::accounts::Poll;

/// A computer whose wisp echoes what it got (method, path, the headers that matter, the body).
async fn computer(port: u16, id: &str, token: &str) -> tokio::task::JoinHandle<()> {
    let c = reqwest::Client::builder().http1_only().no_proxy().resolve("wisp.localhost", ([127, 0, 0, 1], port).into()).build().unwrap();
    let r = c
        .get(format!("http://wisp.localhost:{port}/api/computers/{id}/tunnel"))
        .header("connection", "Upgrade")
        .header("upgrade", "wisp-tunnel")
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 101);
    let up = r.upgrade().await.unwrap();
    tokio::spawn(async move {
        let svc = hyper::service::service_fn(move |req: http::Request<hyper::body::Incoming>| async move {
            let (p, b) = req.into_parts();
            let body = b.collect().await.map(http_body_util::Collected::to_bytes).unwrap_or_default();
            let h = |k: &str| p.headers.get(k).and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
            let echo = json!({
                "method": p.method.as_str(),
                "path": p.uri.path_and_query().map(http::uri::PathAndQuery::as_str).unwrap_or_default(),
                "route": h("x-wisp-route"),
                "cookie": h("cookie"),
                "authorization": h("authorization"),
                "forwarded": h("x-forwarded-for"),
                "body": String::from_utf8_lossy(&body),
            });
            let mut r = http::Response::new(Full::new(Bytes::from(echo.to_string())));
            r.headers_mut().insert("content-type", http::HeaderValue::from_static("application/json"));
            // a page on the computer may not set the grid's cookies
            r.headers_mut().insert("set-cookie", http::HeaderValue::from_static("wisp_grid=stolen; Domain=wisp.localhost"));
            Ok::<_, std::convert::Infallible>(r)
        });
        let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new()).serve_connection(TokioIo::new(up), svc).await;
    })
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let at = Instant::now();
    while !ok() {
        assert!(at.elapsed() < Duration::from_secs(10), "never {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn bound_cookie(r: &reqwest::Response) -> Option<String> {
    r.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find(|v| v.starts_with("wisp_guest=")).map(|v| {
        assert!(v.contains("HttpOnly") && v.contains("SameSite=Strict") && !v.contains("Domain"), "{v}");
        v.split(';').next().unwrap().to_owned()
    })
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines)]
async fn a_guest_link_opens_one_task_in_one_browser_through_the_tunnel() {
    let dir = std::env::temp_dir().join(format!("wisp-grid-guests-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (g, port, stop) = wisp_grid::edge::dev(&dir, 0, "wisp".into(), Vec::new(), 600_000).await.unwrap();
    let ada = g.accounts.dev_user("ada").unwrap();
    let device = |name: &str| {
        let code = g.accounts.device_code(name).unwrap();
        g.accounts.decide(code["user_code"].as_str().unwrap(), &ada.id, true).unwrap();
        let Poll::Token { token, .. } = g.accounts.poll(code["device_code"].as_str().unwrap()).unwrap() else { panic!("no token") };
        let (_, dev) = g.accounts.device(&token).unwrap().unwrap();
        (token, dev)
    };
    let (token, dev) = device("studio");
    let (other_token, other_dev) = device("laptop");
    let studio = g.accounts.add_computer(&ada, &dev, "studio").unwrap();
    let laptop = g.accounts.add_computer(&ada, &other_dev, "laptop").unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve("wisp.localhost", ([127, 0, 0, 1], port).into())
        .resolve(&format!("{}.wisp.localhost", studio.label), ([127, 0, 0, 1], port).into())
        .resolve(&format!("{}.wisp.localhost", laptop.label), ([127, 0, 0, 1], port).into())
        .build()
        .unwrap();
    let api = |p: &str| format!("http://wisp.localhost:{port}{p}");

    // made by wisp on the computer, for one task: the URL names the computer and is said once
    let r = client.post(api("/api/guests")).bearer_auth(&token).json(&json!({ "task": "local:s1" })).send().await.unwrap();
    assert_eq!(r.status(), 201);
    let made: Value = r.json().await.unwrap();
    let url = made["url"].as_str().unwrap().to_owned();
    let prefix = format!("http://{}.wisp.localhost:{port}/_guest/wgg_", studio.label);
    assert!(url.starts_with(&prefix), "{url}");
    let tok = url.rsplit('/').next().unwrap().to_owned();
    let listed: Value = client.get(api("/api/guests")).bearer_auth(&token).send().await.unwrap().json().await.unwrap();
    assert_eq!(listed["guests"].as_array().unwrap().len(), 1);
    assert!(!listed.to_string().contains(&tok[4..]), "a list never says the token: {listed}");
    assert_eq!(client.post(api("/api/guests")).json(&json!({ "task": "x" })).send().await.unwrap().status(), 401, "nobody signed in");

    // the computer is offline: the guest's page says so (and still binds this browser)
    let page = client.get(&url).header("accept", "text/html").send().await.unwrap();
    assert_eq!(page.status(), 503);
    let cookie = bound_cookie(&page).expect("the first browser is bound");
    assert!(page.text().await.unwrap().contains("is offline"));
    let ev = client.get(format!("{url}/events")).header("cookie", &cookie).send().await.unwrap();
    assert_eq!(ev.status(), 503);
    assert_eq!(ev.json::<Value>().await.unwrap()["offline"], true);

    // online: the guest's request reaches the computer marked, with none of the grid's credentials
    let up = computer(port, &studio.id, &token).await;
    until("online", || g.tunnels.online(&studio.id)).await;
    let r = client
        .post(format!("{url}/send"))
        .header("cookie", format!("{cookie}; wisp_grid=abc"))
        .header("content-type", "application/json")
        .header("x-wisp-route", "grid")
        .header("x-forwarded-for", "6.6.6.6")
        .bearer_auth("wgd_someone")
        .body(r#"{"text":"hi"}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert!(r.headers().get_all("set-cookie").iter().all(|v| !v.to_str().unwrap().contains("stolen")), "the computer sets no cookie");
    let got: Value = r.json().await.unwrap();
    assert_eq!((got["method"].as_str(), got["path"].as_str()), (Some("POST"), Some(format!("/_guest/{tok}/send").as_str())));
    assert_eq!(got["route"], "guest");
    assert_eq!((got["cookie"].as_str(), got["authorization"].as_str(), got["forwarded"].as_str()), (Some(""), Some(""), Some("")));
    assert_eq!(got["body"], r#"{"text":"hi"}"#);
    let r = client.get(format!("{url}/events")).header("cookie", &cookie).send().await.unwrap();
    assert_eq!(r.json::<Value>().await.unwrap()["path"], format!("/_guest/{tok}/events"));

    // a second browser (no cookie, another cookie): refused, the owner's audit says so
    let other = client.get(&url).header("accept", "text/html").send().await.unwrap();
    assert_eq!(other.status(), 403);
    assert!(bound_cookie(&other).is_none());
    assert!(other.text().await.unwrap().contains("open in another browser"));
    let other = client.get(format!("{url}/events")).header("cookie", "wisp_guest=forged").send().await.unwrap();
    assert_eq!(other.status(), 403);
    let refused: i64 = g.db.with(|c| c.query_row("SELECT COUNT(*) FROM audit WHERE action = 'guest.refused'", [], |r| r.get(0))).unwrap();
    assert_eq!(refused, 2);

    // only the three doors; anything else under /_guest is the same 404
    for (m, p) in [("GET", "/send"), ("POST", ""), ("GET", "/api/sessions"), ("DELETE", "/events")] {
        let r = client.request(m.parse().unwrap(), format!("{url}{p}")).header("cookie", &cookie).send().await.unwrap();
        assert_eq!(r.status(), 404, "{m} {p}");
    }
    // a wrong token, or this token at another computer's address: the same 404, and no binding
    let wrong = format!("{prefix}{}", "A".repeat(43));
    assert_eq!(client.get(&wrong).send().await.unwrap().status(), 404);
    let elsewhere = format!("http://{}.wisp.localhost:{port}/_guest/{tok}", laptop.label);
    assert_eq!(client.get(&elsewhere).header("cookie", &cookie).send().await.unwrap().status(), 404);
    // a message over 16 KB: refused before the tunnel
    let big = client.post(format!("{url}/send")).header("cookie", &cookie).body(vec![b'x'; 16 * 1024 + 1]).send().await.unwrap();
    assert_eq!(big.status(), 413);

    // revoked by its own computer only: then the same 404 as never made
    let id = made["id"].as_str().unwrap();
    assert_eq!(client.delete(api(&format!("/api/guests/{id}"))).bearer_auth(&other_token).send().await.unwrap().status(), 404);
    assert_eq!(client.delete(api(&format!("/api/guests/{id}"))).bearer_auth(&token).send().await.unwrap().status(), 200);
    let ended = client.get(&url).header("accept", "text/html").header("cookie", &cookie).send().await.unwrap();
    assert_eq!(ended.status(), 404);
    assert!(ended.text().await.unwrap().contains("This link has ended"));

    // a new link for the task replaces the old one at once
    let a: Value =
        client.post(api("/api/guests")).bearer_auth(&token).json(&json!({ "task": "t" })).send().await.unwrap().json().await.unwrap();
    let b: Value =
        client.post(api("/api/guests")).bearer_auth(&token).json(&json!({ "task": "t" })).send().await.unwrap().json().await.unwrap();
    assert_eq!(client.get(a["url"].as_str().unwrap()).send().await.unwrap().status(), 404, "replaced");
    assert_eq!(client.get(b["url"].as_str().unwrap()).send().await.unwrap().status(), 200);

    // a box's secret, an API key: never make a link into a laptop
    assert_eq!(client.post(api("/api/guests")).bearer_auth("wgk_nope").json(&json!({ "task": "t" })).send().await.unwrap().status(), 401);

    up.abort();
    stop.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}
