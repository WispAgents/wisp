//! A page on a computer at its own address (ADR-0199): the phone app asks the computer's address for a one-time link
//! (`/_grid/preview`, as JSON), opens it in its in-app browser, and the ticket becomes that preview address's own
//! sign-in, as a box's page does (ADR-0064). The computer's wisp still decides whether it shows the port.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::Full;
use hyper_util::rt::{TokioExecutor, TokioIo};
use serde_json::Value;
use wisp_grid::accounts::Poll;

/// A computer holding a tunnel that answers each request with what reached it: its path, its `x-wisp-preview`, and
/// whether a cookie or a bearer came along.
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
            let h = |k: &str| req.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
            let body = format!(
                "{} preview={} cookie={} auth={}",
                req.uri().path_and_query().map_or("/", |p| p.as_str()),
                h("x-wisp-preview"),
                !h("cookie").is_empty(),
                !h("authorization").is_empty()
            );
            Ok::<_, std::convert::Infallible>(http::Response::new(Full::new(Bytes::from(body))))
        });
        let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new()).serve_connection(TokioIo::new(up), svc).await;
    })
}

fn location(r: &reqwest::Response) -> String {
    r.headers().get("location").map(|v| v.to_str().unwrap().to_owned()).unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_opens_a_page_on_its_computer_through_a_one_time_link_grid_computer_preview() {
    let dir = std::env::temp_dir().join(format!("wisp-grid-computer-preview-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (g, port, stop) = wisp_grid::edge::dev(&dir, 0, "wisp".into(), Vec::new(), 600_000).await.unwrap();
    let device = |name: &str, user: &wisp_grid::rows::UserRow| {
        let code = g.accounts.device_code(name).unwrap();
        g.accounts.decide(code["user_code"].as_str().unwrap(), &user.id, true).unwrap();
        let Poll::Token { token, .. } = g.accounts.poll(code["device_code"].as_str().unwrap()).unwrap() else { panic!("no token") };
        token
    };
    let ada = g.accounts.dev_user("ada").unwrap();
    let bob = g.accounts.dev_user("bob").unwrap();
    let (studio_token, phone, bobs) = (device("studio", &ada), device("phone", &ada), device("bob-phone", &bob));
    let (_, dev) = g.accounts.device(&studio_token).unwrap().unwrap();
    let c = g.accounts.add_computer(&ada, &dev, "studio").unwrap();
    let preview_label = format!("p4180--{}", c.label);
    let other_label = format!("p4180--{}", "nope--ada");
    let web = {
        let mut b = reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none());
        for l in [c.label.as_str(), preview_label.as_str(), other_label.as_str()] {
            b = b.resolve(&format!("{l}.wisp.localhost"), ([127, 0, 0, 1], port).into());
        }
        b.build().unwrap()
    };
    let at = |l: &str| format!("http://{l}.wisp.localhost:{port}");
    let _up = computer(port, &c.id, &studio_token).await;
    let t0 = Instant::now();
    while !g.tunnels.online(&c.id) {
        assert!(t0.elapsed() < Duration::from_secs(5));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // the link, as JSON for the phone (its device token): at the computer's preview address, with the path
    let link = format!("{}/_grid/preview?port=4180&path=%2F%3Fa%3D1", at(&c.label));
    let r = web.get(&link).bearer_auth(&phone).header("accept", "application/json").send().await.unwrap();
    assert_eq!((r.status().as_u16(), r.headers()["cache-control"].to_str().unwrap().to_owned()), (200, "no-store".to_owned()));
    let to = r.json::<Value>().await.unwrap()["url"].as_str().unwrap().to_owned();
    assert!(to.starts_with(&format!("{}/_grid/auth?t=wgt_", at(&preview_label))), "{to}");
    // without JSON it's the redirect a browser follows; someone else's device, or nobody, gets no link
    let r = web.get(&link).bearer_auth(&phone).send().await.unwrap();
    assert_eq!(r.status(), 302);
    assert!(location(&r).starts_with(&format!("{}/_grid/auth?t=wgt_", at(&preview_label))));
    assert_eq!(web.get(&link).bearer_auth(&bobs).header("accept", "application/json").send().await.unwrap().status(), 403);
    assert_ne!(web.get(&link).header("accept", "application/json").send().await.unwrap().status(), 200, "nobody");
    // never the grid's own port
    let own = format!("{}/_grid/preview?port={port}", at(&c.label));
    assert_eq!(web.get(&own).bearer_auth(&phone).header("accept", "application/json").send().await.unwrap().status(), 400);

    // the ticket: once, and only at its own computer's addresses
    let t = reqwest::Url::parse(&to).unwrap().query_pairs().find(|(k, _)| k == "t").unwrap().1.into_owned();
    let elsewhere = format!("{}/_grid/auth?t={t}&r=/", at(&other_label));
    assert_ne!(web.get(&elsewhere).send().await.unwrap().status(), 302, "another address's ticket is nothing");
    let r = web.get(&to).send().await.unwrap();
    assert_eq!((r.status().as_u16(), location(&r)), (302, "/?a=1".to_owned()));
    let set = r.headers()["set-cookie"].to_str().unwrap().to_owned();
    for part in ["wisp_preview=", "HttpOnly", "SameSite=None", "Secure"] {
        assert!(set.contains(part), "{part} in {set}");
    }
    assert!(!set.to_ascii_lowercase().contains("domain="), "host-only: {set}");
    assert_eq!(web.get(&to).send().await.unwrap().status(), 401, "a ticket is used once");
    let pv = set.split(';').next().unwrap().to_owned();

    // signed in there: through the tunnel to the computer, marked with the port, its sign-in never passed on
    let page = format!("{}/app.js?v=2", at(&preview_label));
    let r = web.get(&page).header("cookie", &pv).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.text().await.unwrap(), "/app.js?v=2 preview=4180 cookie=false auth=false");
    // the page itself may post; a page elsewhere can't with the cookie
    let r = web.post(&page).header("cookie", &pv).header("origin", at(&preview_label)).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let r = web.post(&page).header("cookie", &pv).header("origin", "http://evil.example").send().await.unwrap();
    assert_eq!(r.status(), 403);
    let r =
        web.get(&page).header("cookie", &pv).header("origin", "http://evil.example").header("upgrade", "websocket").send().await.unwrap();
    assert_eq!(r.status(), 403, "nor open its websocket");
    // signed out: a browser is sent to the computer's address for a link back to the same page; a fetch hears 401
    let r = web.get(&page).header("accept", "text/html").send().await.unwrap();
    assert_eq!(r.status(), 302);
    assert!(location(&r).starts_with(&format!("{}/_grid/preview?port=4180&path=", at(&c.label))), "{}", location(&r));
    assert_eq!(web.get(&page).send().await.unwrap().status(), 401);
    // the preview's sign-in is nothing at the computer's own address
    assert_ne!(web.get(format!("{}/", at(&c.label))).header("cookie", &pv).send().await.unwrap().status(), 200);
    stop.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}
