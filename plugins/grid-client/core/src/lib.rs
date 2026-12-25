//! wisp-grid-client-core: the grid client's rules, sans-IO (v1 server/grid-tunnel.js, services/cloud.js,
//! grid-client.js): the tunnel's redial schedule and what ends it, how a request through the tunnel is
//! made to look local, the device flow's poll interval, a grid's address, and links to shares.

/// Waits between redials of a dropped tunnel: 1, 2, 5, 15, then every 30 s.
pub const RETRY_MS: [u64; 5] = [1_000, 2_000, 5_000, 15_000, 30_000];
/// The grid pings every 25 s: this long without a byte, the tunnel is dead.
pub const IDLE_MS: u64 = 70_000;
/// Hop-by-hop, or not allowed in HTTP/2.
pub const HOP: &[&str] =
    &["connection", "keep-alive", "proxy-connection", "transfer-encoding", "upgrade", "te", "trailer", "host", "http2-settings"];
/// What a computer sends in `Upgrade:`.
pub const TUNNEL_PROTOCOL: &str = "wisp-tunnel";
/// The mark on every request that came through the tunnel.
pub const MARK_HEADER: &str = "x-wisp-tunnel";
/// Which wisp home dials (a hash of its folder): the grid refuses a second home's tunnel for the same computer
/// while the first one's is up, so a copy of the home folder never takes turns with it.
pub const HOME_HEADER: &str = "x-wisp-home";

/// The wait before redial number `attempt` (0 for the first).
pub fn retry_ms(attempt: usize) -> u64 {
    RETRY_MS[attempt.min(RETRY_MS.len() - 1)]
}

/// What the grid's answer to a dial (not upgraded) means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialed {
    /// 101: the tunnel is up
    Up,
    /// 401/404: this device or computer is gone; stop asking
    Gone,
    /// 409: another wisp home holds this computer's tunnel; try again later, its words shown
    Held,
    /// anything else: try again later
    Retry,
}

pub fn dialed(status: u16) -> Dialed {
    match status {
        101 => Dialed::Up,
        401 | 404 => Dialed::Gone,
        409 => Dialed::Held,
        _ => Dialed::Retry,
    }
}

/// A request through the tunnel as a page on this computer would make it: hop-by-hop headers dropped,
/// this computer's own Host, no Origin (the grid checked who's asking), and the mark. `x-wisp-preview`
/// and `x-wisp-upgrade` stay for the dialer to read.
pub fn local_headers(from: &[(String, String)], port: u16, mark: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = from
        .iter()
        .filter(|(k, _)| {
            let k = k.to_ascii_lowercase();
            !k.starts_with(':') && !HOP.contains(&k.as_str()) && k != "origin" && k != MARK_HEADER
        })
        .cloned()
        .collect();
    out.push(("host".into(), format!("127.0.0.1:{port}")));
    out.push((MARK_HEADER.into(), mark.to_owned()));
    out
}

/// A page's request as a browser on this computer would make it (ADR-0244): hop-by-hop headers and wisp's own dropped,
/// Host the page's own, and an Origin or Referer of `own` (the page's address on the grid) said as the page's here. Any
/// other Origin goes on as it came, so a server that checks who's asking still does.
pub fn page_headers(from: &[(String, String)], port: u16, own: &str) -> Vec<(String, String)> {
    let here = format!("http://localhost:{port}");
    let mut out: Vec<(String, String)> = from
        .iter()
        .filter(|(k, _)| {
            let k = k.to_ascii_lowercase();
            !k.starts_with(':') && !HOP.contains(&k.as_str()) && k != "host" && (!k.starts_with("x-wisp-") || k == "x-wisp-upgrade")
        })
        .map(|(k, v)| {
            let rest = v.strip_prefix(own).filter(|r| !own.is_empty() && (r.is_empty() || r.starts_with('/')));
            match (k.to_ascii_lowercase().as_str(), rest) {
                ("origin", Some("")) => (k.clone(), here.clone()),
                ("referer", Some(r)) => (k.clone(), format!("{here}{r}")),
                _ => (k.clone(), v.clone()),
            }
        })
        .collect();
    out.push(("host".into(), format!("localhost:{port}")));
    out
}

/// A page's redirect to itself (`http://localhost:5173/login`) as a path, which stays at whatever address it's read at.
pub fn page_location(to: &str, port: u16) -> Option<String> {
    let rest = to.split_once("://").filter(|(s, _)| matches!(*s, "http" | "https"))?.1;
    let rest = ["localhost", "127.0.0.1", "[::1]"].iter().find_map(|h| rest.strip_prefix(h))?.strip_prefix(&format!(":{port}"))?;
    match rest.chars().next() {
        None => Some("/".into()),
        Some('/') if !rest.starts_with("//") => Some(rest.to_owned()),
        Some('?' | '#') => Some(format!("/{rest}")),
        _ => None,
    }
}

/// A webhook trigger's call the grid marked `x-wisp-route: hook` (ADR-0147): `POST /api/triggers/<name>`, one segment,
/// is the only thing it may reach here.
pub fn is_hook_call(method: &str, path: &str) -> bool {
    method.eq_ignore_ascii_case("POST")
        && path
            .strip_prefix("/api/triggers/")
            .is_some_and(|n| !n.is_empty() && !n.contains('/') && !n.contains("%2F") && !n.contains("%2f"))
}

/// A webhook trigger's call as wisp here takes it: from no one. Hop-by-hop headers, the grid's marks (`x-wisp-*` but
/// the caller's `x-wisp-secret` and `x-wisp-delivery`), a session or token wisp would read (`cookie`, `x-wisp-token`,
/// `x-wisp-key`) and Origin dropped, this computer's own Host, and never the tunnel's mark.
pub fn hook_headers(from: &[(String, String)], port: u16) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = from
        .iter()
        .filter(|(k, _)| {
            let k = k.to_ascii_lowercase();
            let mark = k.starts_with("x-wisp-") && !matches!(k.as_str(), "x-wisp-secret" | "x-wisp-delivery");
            !(k.starts_with(':') || HOP.contains(&k.as_str()) || mark || matches!(k.as_str(), "origin" | "cookie"))
        })
        .cloned()
        .collect();
    out.push(("host".into(), format!("127.0.0.1:{port}")));
    out
}

/// A guest's request the grid marked `x-wisp-route: guest` (ADR-0181): `GET /_guest/<token>`, `GET …/events` or
/// `POST …/send`, the token one segment, is the only thing it may reach here.
pub fn is_guest_call(method: &str, path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/_guest/") else { return false };
    let (token, what) = rest.split_once('/').unwrap_or((rest, ""));
    let token_ok = !token.is_empty() && token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    token_ok
        && match what {
            "" | "events" => method.eq_ignore_ascii_case("GET"),
            "send" => method.eq_ignore_ascii_case("POST"),
            _ => false,
        }
}

/// A guest's request as wisp here takes it: from no one. Only what a page and its stream need (`accept`,
/// `content-type`, `last-event-id`, `accept-language`), this computer's own Host, never the tunnel's mark.
pub fn guest_headers(from: &[(String, String)], port: u16) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = from
        .iter()
        .filter(|(k, _)| matches!(k.to_ascii_lowercase().as_str(), "accept" | "content-type" | "last-event-id" | "accept-language"))
        .cloned()
        .collect();
    out.push(("host".into(), format!("127.0.0.1:{port}")));
    out
}

/// Whether `got` is the mark, compared in constant time.
pub fn is_mark(got: &[u8], mark: &[u8]) -> bool {
    if got.len() != mark.len() {
        return false;
    }
    got.iter().zip(mark).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// A preview's port (`x-wisp-preview: 5173`); None when it isn't one or isn't a port.
pub fn preview_port(v: Option<&str>) -> Option<u16> {
    v?.trim().parse::<u16>().ok().filter(|p| *p > 0)
}

/// The device flow's next poll, after the grid's answer (`slow_down` adds 5 s, RFC 8628 §3.5).
pub fn next_interval(interval_s: u64, error: &str) -> u64 {
    if error == "slow_down" { interval_s + 5 } else { interval_s.max(1) }
}

/// A grid's address as typed (`grid.trywisp.dev`, `http://wisp.localhost:8080/`) → its origin, no slash.
pub fn grid_url(raw: &str) -> Option<String> {
    let t = raw.trim().trim_end_matches('/');
    if t.is_empty() || t.contains(char::is_whitespace) {
        return None;
    }
    let with = if t.starts_with("http://") || t.starts_with("https://") {
        t.to_owned()
    } else if t.ends_with(".localhost") || t.contains(".localhost:") || t.starts_with("localhost") || t.starts_with("127.0.0.1") {
        format!("http://{t}")
    } else {
        format!("https://{t}")
    };
    let rest = with.split_once("://").map(|(_, r)| r)?;
    let host = rest.split('/').next().unwrap_or_default();
    (!host.is_empty()).then(|| with[..with.len() - rest.len() + host.len()].to_owned())
}

/// Which share a link names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// `<grid>/s/<id>[?ref=v2]`, or a bare id
    Id { grid: Option<String>, id: String, version: Option<String> },
    /// `grid://<handle>/<name>[?ref=v2][#<cap>]`: `cap` opens it while it's unlisted (ADR-0130)
    Name { handle: String, name: String, version: Option<String>, cap: Option<String> },
}

fn split_ref(s: &str) -> (&str, Option<String>) {
    match s.split_once("?ref=") {
        Some((a, r)) => (a, Some(r.to_owned()).filter(|r| !r.is_empty())),
        None => (s, None),
    }
}

/// `https://grid.trywisp.dev/s/AbC…`, `grid://ada/review?ref=v1`, `grid://ada/crew#<cap>`, `wisp://open/AbC…` or an id.
/// The cap is a fragment, after `?ref=` or before it (a hand-pinned `grid://ada/crew#<cap>?ref=v2` in a module source).
pub fn link(raw: &str) -> Option<Link> {
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix("grid://") {
        let (rest, frag) = rest.split_once('#').unwrap_or((rest, ""));
        let (cap, late_ref) = split_ref(frag);
        let cap = Some(cap.to_owned()).filter(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_alphanumeric()));
        let (path, version) = split_ref(rest);
        let version = version.or(late_ref);
        let (handle, name) = path.trim_end_matches('/').split_once('/')?;
        return (!handle.is_empty() && !name.is_empty() && !name.contains('/')).then(|| Link::Name {
            handle: handle.into(),
            name: name.into(),
            version,
            cap,
        });
    }
    if let Some(id) = raw.strip_prefix("wisp://open/") {
        let (id, version) = split_ref(id);
        return Some(Link::Id { grid: None, id: id.into(), version });
    }
    if let Some((origin, rest)) = raw.split_once("/s/") {
        let (id, version) = split_ref(rest);
        let id = id.trim_end_matches('/');
        return (!id.is_empty() && !id.contains('/')).then(|| Link::Id { grid: grid_url(origin), id: id.into(), version });
    }
    let (id, version) = split_ref(raw);
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then(|| Link::Id {
        grid: None,
        id: id.into(),
        version,
    })
}

/// A box's host under the grid's domain (`ada.wisp.localhost:8080` for `http://wisp.localhost:8080`).
pub fn label_host(grid: &str, label: &str) -> Option<String> {
    let rest = grid.split_once("://")?.1;
    Some(format!("{label}.{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_call_reaches_one_trigger_only_and_as_no_one() {
        assert!(is_hook_call("POST", "/api/triggers/deploy"));
        for (m, p) in [
            ("GET", "/api/triggers/deploy"),
            ("POST", "/api/triggers/"),
            ("POST", "/api/triggers/a/b"),
            ("POST", "/api/triggers/a%2Fb"),
            ("POST", "/api/cmd"),
        ] {
            assert!(!is_hook_call(m, p), "{m} {p}");
        }
        let from: Vec<(String, String)> = [
            ("content-type", "application/json"),
            ("x-wisp-secret", "s"),
            ("x-wisp-delivery", "d"),
            ("x-wisp-route", "hook"),
            ("x-wisp-tunnel", "forged"),
            ("x-wisp-token", "master?"),
            ("x-wisp-key", "k"),
            ("x-wisp-proxy-via", "key"),
            ("cookie", "c"),
            ("origin", "https://evil.example"),
            ("connection", "close"),
        ]
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
        let out = hook_headers(&from, 4477);
        let names: Vec<&str> = out.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["content-type", "x-wisp-secret", "x-wisp-delivery", "host"]);
        assert!(!names.contains(&MARK_HEADER), "never the tunnel's mark: the call is no one, not this computer's person");
    }

    #[test]
    fn a_guest_reaches_its_three_doors_only_and_as_no_one() {
        for (m, p) in [("GET", "/_guest/wgg_a-b_C"), ("GET", "/_guest/wgg_x/events"), ("POST", "/_guest/wgg_x/send")] {
            assert!(is_guest_call(m, p), "{m} {p}");
        }
        for (m, p) in [
            ("POST", "/_guest/wgg_x"),
            ("GET", "/_guest/wgg_x/send"),
            ("GET", "/_guest/"),
            ("GET", "/_guest/wgg_x/../api/cmd"),
            ("GET", "/_guest/wgg%2Fx"),
            ("GET", "/api/sessions"),
            ("POST", "/api/triggers/x"),
        ] {
            assert!(!is_guest_call(m, p), "{m} {p}");
        }
        let from: Vec<(String, String)> =
            [("accept", "text/event-stream"), ("x-wisp-tunnel", "forged"), ("x-wisp-token", "t"), ("cookie", "c"), ("last-event-id", "4")]
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
        let names: Vec<String> = guest_headers(&from, 4477).into_iter().map(|(k, _)| k).collect();
        assert_eq!(names, ["accept", "last-event-id", "host"]);
    }

    #[test]
    fn the_tunnel_redials_1_2_5_15_30() {
        let waits: Vec<u64> = (0..7).map(retry_ms).collect();
        assert_eq!(waits, [1_000, 2_000, 5_000, 15_000, 30_000, 30_000, 30_000]);
    }

    #[test]
    fn a_tunnel_401_or_404_is_gone() {
        assert_eq!(
            (dialed(101), dialed(401), dialed(404), dialed(502), dialed(503), dialed(200)),
            (Dialed::Up, Dialed::Gone, Dialed::Gone, Dialed::Retry, Dialed::Retry, Dialed::Retry)
        );
        assert_eq!(dialed(409), Dialed::Held, "another wisp holds it: try again later, never stop");
    }

    #[test]
    fn a_tunnel_request_looks_local() {
        let from = vec![
            (":authority".to_owned(), "studio--ada.wisp.localhost".to_owned()),
            ("host".to_owned(), "studio--ada.wisp.localhost".to_owned()),
            ("connection".to_owned(), "keep-alive".to_owned()),
            ("origin".to_owned(), "https://evil.example".to_owned()),
            ("x-wisp-tunnel".to_owned(), "forged".to_owned()),
            ("accept".to_owned(), "text/event-stream".to_owned()),
        ];
        let out = local_headers(&from, 4477, "m4rk");
        assert_eq!(
            out,
            vec![
                ("accept".to_owned(), "text/event-stream".to_owned()),
                ("host".to_owned(), "127.0.0.1:4477".to_owned()),
                ("x-wisp-tunnel".to_owned(), "m4rk".to_owned())
            ]
        );
        assert!(is_mark(b"m4rk", b"m4rk") && !is_mark(b"m4rx", b"m4rk") && !is_mark(b"m4r", b"m4rk") && !is_mark(b"", b"m4rk"));
        assert_eq!(
            (preview_port(Some("5173")), preview_port(Some("0")), preview_port(Some("x")), preview_port(None)),
            (Some(5173), None, None, None)
        );
    }

    #[test]
    fn a_page_through_the_grid_is_asked_as_from_this_computer_and_a_foreign_origin_stays_foreign() {
        let own = "https://p5173--studio--ada.grid.example";
        let h = |o: &str, r: &str| {
            let from: Vec<(String, String)> = [
                ("host", "studio--ada.grid.example"),
                ("origin", o),
                ("referer", r),
                ("connection", "close"),
                ("x-wisp-preview", "5173"),
                ("x-wisp-tunnel", "forged"),
                ("accept", "*/*"),
            ]
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
            page_headers(&from, 5173, own)
        };
        let is = |v: &[(String, String)], want: &[(&str, &str)]| {
            assert_eq!(v.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>(), want);
        };
        is(
            &h(own, &format!("{own}/a?b=1")),
            &[
                ("origin", "http://localhost:5173"),
                ("referer", "http://localhost:5173/a?b=1"),
                ("accept", "*/*"),
                ("host", "localhost:5173"),
            ],
        );
        let evil = "https://p5173--studio--ada.grid.example.evil.test";
        is(&h(evil, evil), &[("origin", evil), ("referer", evil), ("accept", "*/*"), ("host", "localhost:5173")]);
    }

    #[test]
    fn a_page_s_redirect_to_itself_is_a_path_and_no_other_is() {
        let at = |u: &str| page_location(u, 5173);
        assert_eq!(at("http://localhost:5173/login?x=1").as_deref(), Some("/login?x=1"));
        assert_eq!((at("http://127.0.0.1:5173").as_deref(), at("http://[::1]:5173?a").as_deref()), (Some("/"), Some("/?a")));
        for other in
            ["/login", "http://localhost:51730/", "http://localhost:4000/", "https://example.com/", "http://localhost:5173//evil.test"]
        {
            assert_eq!(at(other), None, "{other}");
        }
    }

    #[test]
    fn device_sign_in_slows_down_by_5_s() {
        assert_eq!((next_interval(5, "authorization_pending"), next_interval(5, "slow_down"), next_interval(0, "")), (5, 10, 1));
    }

    #[test]
    fn grid_addresses_and_links() {
        assert_eq!(grid_url("grid.trywisp.dev").as_deref(), Some("https://grid.trywisp.dev"));
        assert_eq!(grid_url("http://wisp.localhost:8080/").as_deref(), Some("http://wisp.localhost:8080"));
        assert_eq!(grid_url("wisp.localhost:8080").as_deref(), Some("http://wisp.localhost:8080"));
        assert_eq!(grid_url(" "), None);
        assert_eq!(
            link("http://wisp.localhost:8080/s/AbC_1?ref=v2"),
            Some(Link::Id { grid: Some("http://wisp.localhost:8080".into()), id: "AbC_1".into(), version: Some("v2".into()) })
        );
        assert_eq!(
            link("grid://ada/review?ref=v1"),
            Some(Link::Name { handle: "ada".into(), name: "review".into(), version: Some("v1".into()), cap: None })
        );
        // an unlisted share's name carries its cap (ADR-0130), wherever `?ref=` sits
        let crew = |version: Option<&str>| Link::Name {
            handle: "ada".into(),
            name: "crew".into(),
            version: version.map(Into::into),
            cap: Some("abc".into()),
        };
        assert_eq!(link("grid://ada/crew#abc"), Some(crew(None)));
        assert_eq!(
            (link("grid://ada/crew?ref=v2#abc"), link("grid://ada/crew#abc?ref=v2")),
            (Some(crew(Some("v2"))), Some(crew(Some("v2"))))
        );
        assert_eq!(link("grid://ada/crew#"), Some(Link::Name { handle: "ada".into(), name: "crew".into(), version: None, cap: None }));
        assert_eq!(link("wisp://open/AbC"), Some(Link::Id { grid: None, id: "AbC".into(), version: None }));
        assert_eq!(link("AbC"), Some(Link::Id { grid: None, id: "AbC".into(), version: None }));
        assert_eq!((link("grid://ada"), link("../x")), (None, None));
        assert_eq!(label_host("http://wisp.localhost:8080", "ada").as_deref(), Some("ada.wisp.localhost:8080"));
    }
}

/// *Add to your phone* through the grid (ADR-0161): what the phone app's *Scan from your computer* reads,
/// `wisp+grid://<grid host>?pair=wgp_…&name=…`. The phone redeems the one-time code at that grid
/// (`https`, or `http` on a loopback grid, as its own grid field reads an address) for a device token of its own.
pub fn phone_code(grid: &str, code: &str, name: &str) -> String {
    let host = grid.trim_end_matches('/').split("://").nth(1).unwrap_or(grid).trim_end_matches('/');
    let enc = |s: &str| -> String {
        s.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                    char::from(b).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    };
    format!("wisp+grid://{host}?pair={}&name={}", enc(code), enc(name))
}

/// A QR's modules, a row per line, `1` dark, no quiet zone (the kit's `QrCode` draws it); empty when too long.
pub fn qr(text: &str) -> Vec<String> {
    let Ok(q) = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M) else { return Vec::new() };
    let dark: Vec<bool> = q.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    dark.chunks(q.width()).map(|r| r.iter().map(|&d| if d { '1' } else { '0' }).collect()).collect()
}

#[cfg(test)]
mod phone_tests {
    use super::*;

    #[test]
    fn the_phone_reads_the_grid_and_the_code() {
        let code = "wgp_AbC-_9";
        assert_eq!(
            phone_code("https://grid.trywisp.dev", code, "Studio Mac"),
            "wisp+grid://grid.trywisp.dev?pair=wgp_AbC-_9&name=Studio%20Mac"
        );
        assert_eq!(phone_code("http://wisp.localhost:4900/", code, "x"), "wisp+grid://wisp.localhost:4900?pair=wgp_AbC-_9&name=x");
        let q = qr(&phone_code("https://grid.trywisp.dev", &format!("wgp_{}", "A".repeat(43)), "Studio"));
        assert!(q.len() >= 21 && q.iter().all(|r| r.len() == q.len()));
    }
}
