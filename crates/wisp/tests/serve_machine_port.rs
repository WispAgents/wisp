//! A port of another computer, here (ADR-0205), end to end on two `wisp serve`: the second added to the first as a
//! `loopback` machine (as `serve_delegate_machine.rs` does). A page on the second's loopback (a task's dev server)
//! loads on the first's loopback through `machines.forward`, over the machine's own link, as it would for a sandbox
//! on any provider: the page sees itself at `localhost:<its port>`, its path, query and redirects kept.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::{Api, start, start_with, temp};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

async fn until(what: &str, secs: u64, mut f: impl AsyncFnMut() -> Option<Value>) -> Value {
    let at = Instant::now();
    loop {
        if let Some(v) = f().await {
            return v;
        }
        assert!(at.elapsed() < Duration::from_secs(secs), "{what}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// A dev server on the loopback: says what it was asked (method, path, Host, Origin, body), and `/go` redirects to
/// its own `http://localhost:<port>/login`.
async fn page() -> u16 {
    let l = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = l.accept().await else { return };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                let mut got = Vec::new();
                // headers, then the body its content-length says
                loop {
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    got.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&got).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let len = text[..end]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if got.len() >= end + 4 + len {
                            break;
                        }
                    }
                }
                let text = String::from_utf8_lossy(&got).to_string();
                let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
                let mut lines = head.lines();
                let first = lines.next().unwrap_or("");
                let header = |name: &str| {
                    head.lines()
                        .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_owned()))
                        .unwrap_or_default()
                };
                let target = first.split(' ').nth(1).unwrap_or("");
                // a websocket (a dev server's live reload): its handshake answer says what it saw, a first frame, then
                // everything it is sent comes back
                if target.starts_with("/ws") && header("upgrade").eq_ignore_ascii_case("websocket") {
                    let accept = format!("{}|{}|{}", header("sec-websocket-key"), header("host"), header("origin"));
                    let hi = format!(
                        "HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-accept: {accept}\r\n\r\nhello"
                    );
                    if s.write_all(hi.as_bytes()).await.is_err() {
                        return;
                    }
                    let mut b = vec![0u8; 65536];
                    loop {
                        let n = s.read(&mut b).await.unwrap_or(0);
                        if n == 0 || s.write_all(&b[..n]).await.is_err() {
                            return;
                        }
                    }
                }
                let resp = if target == "/go" {
                    format!(
                        "HTTP/1.1 302 Found\r\nlocation: http://localhost:{port}/login\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                    )
                } else {
                    let said = json!({
                        "request": first,
                        "host": header("host"),
                        "origin": header("origin"),
                        "auth": header("authorization"),
                        "body": body,
                    })
                    .to_string();
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nset-cookie: sid=1; Path=/\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{said}",
                        said.len()
                    )
                };
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    port
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_on_another_computer_loads_on_this_ones_loopback_as_its_own() {
    let (da, db) = (temp("port-a"), temp("port-b"));
    let (_sa, pa) = start(&da);
    let (_sb, pb) = start(&db);
    let a = Api { http: reqwest::Client::new(), port: pa, n: 0.into() };
    let added = a.cmd("machines.add", json!({ "transport": "loopback", "address": "127.0.0.1", "port": pb, "name": "sandbox" })).await;
    let machine = added["id"].as_str().unwrap().to_owned();
    until("the peer comes online", 60, async || {
        let v = a.cmd("machines.get", json!({ "id": machine })).await;
        (v["state"] == "online").then_some(v)
    })
    .await;

    // a task's page reads more of its computer than the sync protocol (its app's output, its shell, an answer's
    // files): the peer's whole API goes through this wisp, streams as they come
    let r = reqwest::get(format!("http://127.0.0.1:{pa}/api/peer/{machine}/api/sessions/none/run")).await.unwrap();
    assert_eq!(r.status(), 200);
    assert!(r.headers()["content-type"].to_str().unwrap().starts_with("text/event-stream"));
    let mut r = r;
    let first = r.chunk().await.unwrap().unwrap_or_default();
    assert!(String::from_utf8_lossy(&first).contains("event: gone"), "{first:?}");
    let r = reqwest::get(format!("http://127.0.0.1:{pa}/api/peer/{machine}/api/sessions/none/file?path=a.png")).await.unwrap();
    assert_eq!(r.status(), 404, "the peer's own answer, as it gave it");

    let dev = page().await;
    let fwd = a.cmd("machines.forward", json!({ "id": machine, "port": dev })).await;
    let here = u16::try_from(fwd["port"].as_u64().unwrap_or_else(|| panic!("{fwd}"))).unwrap();
    assert_ne!(here, dev);
    let again = a.cmd("machines.forward", json!({ "id": machine, "port": dev })).await;
    assert_eq!(again["port"].as_u64(), Some(u64::from(here)), "the same port each time");

    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    // a page with its path, trailing slash and query; the browser's origin is this forward's
    let r = http
        .get(format!("http://localhost:{here}/docs/?q=a%20b"))
        .header("origin", format!("http://localhost:{here}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers().get("set-cookie").and_then(|v| v.to_str().ok()), Some("sid=1; Path=/"), "the page's own cookies come back");
    let said: Value = r.json().await.unwrap();
    assert_eq!(said["request"], "GET /docs/?q=a%20b HTTP/1.1", "{said}");
    assert_eq!(said["host"], format!("localhost:{dev}"), "the page sees itself at its own address");
    assert_eq!(said["origin"], format!("http://localhost:{dev}"), "and its own origin (the preview's proxy checks it)");
    assert_eq!(said["auth"], "", "nothing of the link reaches the page");

    // a form's post, its body whole
    let r = http
        .post(format!("http://127.0.0.1:{here}/save"))
        .body("name=ada")
        .header("content-type", "application/x-www-form-urlencoded")
        .send()
        .await
        .unwrap();
    let status = r.status();
    let said: Value = r.json().await.unwrap();
    assert_eq!(said["request"], "POST /save HTTP/1.1", "{status} {said}");
    assert_eq!(said["body"], "name=ada");

    // a redirect to the page's own address stays on this one
    let r = http.get(format!("http://localhost:{here}/go")).send().await.unwrap();
    assert_eq!(r.status(), 302, "{:?}", r.headers().clone());
    assert_eq!(r.headers().get("location").and_then(|v| v.to_str().ok()), Some("/login"));

    // a websocket: the handshake as the page sent it, the dev server's own answer back, then frames both ways in order
    let mut ws = tokio::net::TcpStream::connect(("127.0.0.1", here)).await.unwrap();
    let hello = format!(
        "GET /ws?x=1 HTTP/1.1\r\nhost: localhost:{here}\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-key: k1\r\nsec-websocket-version: 13\r\norigin: http://localhost:{here}\r\n\r\n"
    );
    ws.write_all(hello.as_bytes()).await.unwrap();
    let mut got = Vec::new();
    let mut b = vec![0u8; 65536];
    let at = Instant::now();
    while !String::from_utf8_lossy(&got).contains("\r\n\r\nhello") {
        assert!(at.elapsed() < Duration::from_secs(20), "no handshake: {}", String::from_utf8_lossy(&got));
        let n = tokio::time::timeout(Duration::from_secs(20), ws.read(&mut b)).await.unwrap().unwrap();
        assert!(n > 0, "closed: {}", String::from_utf8_lossy(&got));
        got.extend_from_slice(&b[..n]);
    }
    let head = String::from_utf8_lossy(&got).to_ascii_lowercase();
    assert!(head.starts_with("http/1.1 101"), "{head}");
    assert!(
        head.contains(&format!("sec-websocket-accept: k1|localhost:{dev}|http://localhost:{dev}")),
        "the dev server saw itself: {head}"
    );
    // a large message goes up in pieces, in order, and comes back whole
    let big: Vec<u8> = (0..700_000u32).map(|i| u8::try_from(i % 251).unwrap()).collect();
    ws.write_all(b"ping-1").await.unwrap();
    ws.write_all(&big).await.unwrap();
    let mut back = Vec::new();
    while back.len() < 6 + big.len() {
        let n = tokio::time::timeout(Duration::from_secs(20), ws.read(&mut b)).await.unwrap().unwrap();
        assert!(n > 0, "closed after {} bytes", back.len());
        back.extend_from_slice(&b[..n]);
    }
    assert_eq!(&back[..6], b"ping-1");
    assert!(back[6..] == big[..], "every byte, in order");
    drop(ws);

    // only this computer's own pages: another name for the loopback is refused (DNS rebinding)
    let r = http.get(format!("http://127.0.0.1:{here}/")).header("host", "evil.example").send().await.unwrap();
    assert_eq!(r.status(), 403);

    // never the other wisp's own port: that would skip its checks
    let own = a.cmd("machines.forward", json!({ "id": machine, "port": pb })).await;
    let own_port = u16::try_from(own["port"].as_u64().unwrap()).unwrap();
    let r = http.get(format!("http://localhost:{own_port}/api/health")).send().await.unwrap();
    assert!(r.status().is_client_error(), "the wisp there refuses its own port: {}", r.status());

    // nothing on that port there yet: a page that says so (port 1: nothing listens there; a port freed just now could
    // come back as this forward's own)
    let gone = 1;
    let none = a.cmd("machines.forward", json!({ "id": machine, "port": gone })).await;
    let r = http.get(format!("http://localhost:{}/", none["port"].as_u64().unwrap())).send().await.unwrap();
    assert_eq!(r.status(), 502);
    assert!(r.text().await.unwrap().contains(&format!("Nothing answers on port {gone}")));
}

/// A grid box or a grid sandbox runs the `box` plugin set, without wisp.machines (ADR-0212): its pages and their
/// websockets are wisp.machine's, so the wisp that keeps it reaches them over the grid's link as on any computer.
#[tokio::test(flavor = "multi_thread")]
async fn a_grid_box_or_sandbox_serves_its_pages_and_their_websockets_to_the_link() {
    const SECRET: &str = "s3cret-proxy";
    let d = temp("port-box");
    let (_s, p) = start_with(&d, &[("WISP_BOX", "1"), ("WISP_TRUSTED_PROXY_SECRET", SECRET), ("WISP_PUBLIC_URL", "http://ada.grid.test")]);
    let dev = page().await;
    let http = reqwest::Client::new();
    let link = |b: reqwest::RequestBuilder| b.header("x-wisp-proxy-secret", SECRET);

    let r = link(http.get(format!("http://127.0.0.1:{p}/api/machine/page/{dev}/hello?x=1"))).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["x-page-status"], "200", "the page's own status, carried");
    let said: Value = r.json().await.unwrap();
    assert_eq!(said["request"], "GET /hello?x=1 HTTP/1.1");
    assert_eq!(said["host"], format!("localhost:{dev}"));
    assert_eq!(said["auth"], "", "nothing of the link reaches the page");

    // its websocket: the dev server's handshake answer, then its first frame, as server-sent events
    let open = json!({ "sid": "0123456789abcdef0123456789abcdef", "path": "/ws", "headers": [["sec-websocket-key", "k=="]] });
    let mut r = link(http.post(format!("http://127.0.0.1:{p}/api/machine/socket/{dev}")).json(&open)).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let mut got = String::new();
    let at = Instant::now();
    while !got.contains("event: data") {
        assert!(at.elapsed() < Duration::from_secs(10), "{got}");
        let Some(c) = r.chunk().await.unwrap() else { break };
        got.push_str(&String::from_utf8_lossy(&c));
    }
    assert!(got.contains("\"status\":101") && got.contains(&format!("k==|localhost:{dev}|")), "{got}");
    assert!(got.contains("data: aGVsbG8="), "the first frame, hello: {got}");
    let r = link(http.delete(format!("http://127.0.0.1:{p}/api/machine/socket/{dev}/0123456789abcdef0123456789abcdef")).json(&json!({})))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
}
