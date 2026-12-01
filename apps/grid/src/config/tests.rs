#![allow(clippy::unwrap_used)]

use super::check::topic_arn_ok;
use super::*;

#[test]
fn defaults_and_urls() {
    let c = for_test(Path::new("/tmp/g"), json!({})).unwrap();
    assert_eq!(c.domain, "wisp.localhost");
    assert_eq!(c.public_url, "http://wisp.localhost:8080");
    assert_eq!(c.instance_url("ada"), "http://ada.wisp.localhost:8080");
    let c = for_test(Path::new("/tmp/g"), json!({ "scheme": "https", "domain": "Grid.Example.com." })).unwrap();
    assert_eq!(c.public_url, "https://grid.example.com");
    assert!(c.secure);
}

#[test]
fn refuses_bad_settings() {
    let bad = |v: Value| for_test(Path::new("/tmp/g"), v).unwrap_err().to_string();
    assert!(bad(json!({ "domain": "a b" })).contains("isn’t a host name"));
    assert!(bad(json!({ "auth": { "signup": "maybe" } })).contains("open or closed"));
    assert!(bad(json!({ "hostd": { "container": { "boxd": "rel/box.sock" } } })).contains("boxd’s socket"));
    assert!(bad(json!({ "channels": { "route": true } })).contains("channels.route needs"));
    assert!(
        bad(json!({ "mail": { "domain": "m.x.com", "inbound": { "provider": "ses" }, "outbound": { "provider": "ses" } } }))
            .contains("mail needs channels")
    );
    assert!(bad(json!({ "auth": { "providers": { "github": { "clientId": "x" } } } })).contains("no client secret"));
}

#[test]
fn a_seat_cap_left_in_grid_json_is_ignored_and_providers_come_from_env() {
    // the owner removed maxUsers (2026-10-27): an old grid.json still loads, capping nothing
    for old in [json!(5), json!("auto"), json!(0)] {
        let c = for_test(Path::new("/tmp/g"), json!({ "auth": { "maxUsers": old, "seats": { "min": 0 } } })).unwrap();
        assert!(!serde_json::to_string(&c.auth).unwrap().contains("maxUsers"));
    }
    let mut env = Env::new();
    env.insert("GRID_GITHUB_CLIENT_ID".into(), "cid".into());
    env.insert("GRID_GITHUB_CLIENT_SECRET".into(), "shh".into());
    let merged = merge(&defaults(), &from_env(&env));
    let c = from_value(merged, "/tmp/g".into(), "/tmp/g/grid.json".into(), &env).unwrap();
    assert_eq!(c.auth.providers["github"].client_secret.as_deref(), Some("shh"));
    // A disabled provider is dropped, not checked.
    let c = for_test(Path::new("/tmp/g"), json!({ "auth": { "providers": { "google": { "clientId": "x", "enabled": false } } } })).unwrap();
    assert!(c.auth.providers.is_empty());
}

#[test]
fn topic_arns() {
    assert!(topic_arn_ok("arn:aws:sns:eu-west-1:123456789012:wisp-mail"));
    assert!(!topic_arn_ok("arn:aws:sqs:eu-west-1:1:x"));
}

#[test]
fn no_domain_makes_an_sslip_name_from_the_ip() {
    let dir = Path::new("/tmp/g");
    // a laptop's http grid on loopback keeps wisp.localhost
    let c = for_test(dir, json!({})).unwrap();
    assert_eq!(c.domain, "wisp.localhost");
    // a server: the IP from grid.json
    let c = for_test(dir, json!({ "scheme": "https", "publicIp": "203.0.113.10" })).unwrap();
    assert_eq!(c.domain, "203-0-113-10.sslip.io");
    assert!(c.domain_auto);
    assert_eq!(c.public_url, "https://203-0-113-10.sslip.io");
    assert_eq!(c.instance_url("p3000--ada"), "https://p3000--ada.203-0-113-10.sslip.io");
    // or the one load found (GRID_PUBLIC_IP); http listening on every interface counts as a server too
    let env: Env = [("GRID_PUBLIC_IP".to_owned(), "198.51.100.7".to_owned())].into();
    let merged = merge(&defaults(), &json!({ "listen": { "host": "0.0.0.0", "port": 8080 } }));
    let c = from_value(merged, dir.into(), dir.join("grid.json"), &env).unwrap();
    assert_eq!(c.public_url, "http://198-51-100-7.sslip.io:8080");
    // IPv6: colons become dashes, never a dash at either end
    let c = for_test(dir, json!({ "scheme": "https", "publicIp": "[2a01:4f8::1]" })).unwrap();
    assert_eq!(c.domain, "2a01-4f8--1.sslip.io");
    assert_eq!(sslip_domain("::1".parse().unwrap()), "0--1.sslip.io");
    assert_eq!(sslip_domain("fe80::".parse().unwrap()), "fe80--0.sslip.io");
    // a LAN address makes a name many resolvers drop (rebinding protection): serve warns; Tailscale's range is fine
    let warn = |ip: &str| for_test(dir, json!({ "scheme": "https", "publicIp": ip })).unwrap().unresolvable_auto_ip().is_some();
    assert!(warn("192.168.1.35") && warn("10.0.0.7") && warn("fd00::1"));
    assert!(!warn("203.0.113.10") && !warn("100.97.54.90") && !warn("2a01:4f8::1"));
    assert_eq!(for_test(dir, json!({})).unwrap().unresolvable_auto_ip(), None);
    // DNS stays the opt-in: a domain wins over the IP
    let c = for_test(dir, json!({ "scheme": "https", "domain": "grid.example.com", "publicIp": "203.0.113.10" })).unwrap();
    assert_eq!(c.domain, "grid.example.com");
    assert!(!c.domain_auto);
}

#[test]
fn no_domain_and_no_ip_is_refused() {
    let bad = |v: Value| for_test(Path::new("/tmp/g"), v).unwrap_err().to_string();
    assert!(bad(json!({ "scheme": "https" })).contains("Set \"domain\""));
    assert!(bad(json!({ "scheme": "https", "publicIp": "nope" })).contains("isn’t an IP address"));
}

#[test]
fn load_finds_the_ip_only_when_it_needs_one() {
    assert!(needs_ip(&merge(&defaults(), &json!({ "scheme": "https" }))));
    assert!(!needs_ip(&defaults()));
    assert!(!needs_ip(&merge(&defaults(), &json!({ "scheme": "https", "domain": "g.example.com" }))));
    assert!(!needs_ip(&merge(&defaults(), &json!({ "scheme": "https", "publicIp": "203.0.113.10" }))));
}

#[test]
fn write_leaves_an_automatic_domain_out() {
    let dir = std::env::temp_dir().join(format!("grid-auto-domain-{}", std::process::id()));
    let c = for_test(&dir, json!({ "scheme": "https", "publicIp": "203.0.113.10" })).unwrap();
    write(&c).unwrap();
    let text = std::fs::read_to_string(dir.join("grid.json")).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert!(!text.contains("\"domain\""), "{text}");
    assert!(text.contains("\"publicIp\": \"203.0.113.10\""), "{text}");
}
