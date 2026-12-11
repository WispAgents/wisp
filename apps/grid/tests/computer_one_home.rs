//! One computer, one wisp: a copy of the home folder signed in as the same computer (same device token, same
//! computer id) dials with another home key and is refused (409) while the first one's tunnel is up. Before, the
//! new tunnel won, the old one redialed and won back, and the phone saw one wisp's tasks then the other's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::Full;
use hyper_util::rt::{TokioExecutor, TokioIo};
use wisp_grid::accounts::Poll;

/// Dials the computer's tunnel with that home key; when it's up, serves every request with `who`.
async fn dial(port: u16, id: &str, token: &str, home: &str, who: &'static str) -> (u16, String) {
    let c = reqwest::Client::builder().http1_only().no_proxy().resolve("wisp.localhost", ([127, 0, 0, 1], port).into()).build().unwrap();
    let r = c
        .get(format!("http://wisp.localhost:{port}/api/computers/{id}/tunnel"))
        .header("connection", "Upgrade")
        .header("upgrade", "wisp-tunnel")
        .header("x-wisp-home", home)
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    let status = r.status().as_u16();
    if status != 101 {
        let body = r.text().await.unwrap_or_default();
        return (status, body);
    }
    let up = r.upgrade().await.unwrap();
    tokio::spawn(async move {
        let svc = hyper::service::service_fn(move |_req: http::Request<hyper::body::Incoming>| async move {
            Ok::<_, std::convert::Infallible>(http::Response::new(Full::new(Bytes::from(who))))
        });
        let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new()).serve_connection(TokioIo::new(up), svc).await;
    });
    (101, String::new())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copied_home_never_takes_the_computers_tunnel_grid_computer_one_home() {
    let dir = std::env::temp_dir().join(format!("wisp-grid-computer-one-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (g, port, stop) = wisp_grid::edge::dev(&dir, 0, "wisp".into(), Vec::new(), 600_000).await.unwrap();
    let ada = g.accounts.dev_user("ada").unwrap();
    let code = g.accounts.device_code("studio").unwrap();
    g.accounts.decide(code["user_code"].as_str().unwrap(), &ada.id, true).unwrap();
    let Poll::Token { token, .. } = g.accounts.poll(code["device_code"].as_str().unwrap()).unwrap() else { panic!("no token") };
    let (_, dev) = g.accounts.device(&token).unwrap().unwrap();
    let c = g.accounts.add_computer(&ada, &dev, "studio").unwrap();
    let ask = || async {
        let o = wisp_grid::tunnels::AskOptions { method: "GET".into(), path: "/api/health".into(), ..Default::default() };
        String::from_utf8(g.tunnels.ask(&c.id, o).await.unwrap().body.to_vec()).unwrap()
    };
    let up = || async {
        let t0 = Instant::now();
        while !g.tunnels.online(&c.id) {
            assert!(t0.elapsed() < Duration::from_secs(5));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };

    assert_eq!(dial(port, &c.id, &token, "home-real", "real").await.0, 101);
    up().await;
    assert_eq!(ask().await, "real");

    // the copy: refused with words, and the real one still answers
    let (status, body) = dial(port, &c.id, &token, "home-copy", "copy").await;
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("Another wisp is connected as this computer"), "{body}");
    assert_eq!(ask().await, "real");

    // the same home redialing (a restart, after sleep) replaces its own tunnel, as before
    assert_eq!(dial(port, &c.id, &token, "home-real", "real-again").await.0, 101);
    let t0 = Instant::now();
    while ask().await != "real-again" {
        assert!(t0.elapsed() < Duration::from_secs(5));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // a wisp from before the home key (none sent) is let in as it always was
    assert_eq!(dial(port, &c.id, &token, "", "old").await.0, 101);
    stop.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}
