//! *Add to your phone* (ADR-0065 §2, ADR-0161): the code the phone app's *Scan from your computer* reads,
//! `wisp+ssh://you@host:port?fp=SHA256:…&name=Studio` (`apps/native/src/pocket.rs` parses it), and its QR. The
//! fingerprint is the host key the phone's SSH (sshj) is offered first, `ssh-ed25519`: the phone refuses any other
//! key from the first connect on. Through Tailscale SSH the tailnet answers with tailscale's own key, not sshd's.
use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use qrcode::{EcLevel, QrCode};
use serde_json::Value;
use sha2::{Digest, Sha256};
use wisp_machines_api::{PhoneCode, PhonePairing, SshServer, TailscaleSelf};

const ED25519: &str = "ssh-ed25519";

/// `SHA256:…` of an `ssh-ed25519 AAAA… [comment]` line (a `.pub` file, a `known_hosts` key), as `ssh-keygen -l`
/// and the phone print it; `None` for another key type or a broken line.
pub fn fingerprint(line: &str) -> Option<String> {
    let mut f = line.split_whitespace();
    if f.next()? != ED25519 {
        return None;
    }
    let blob = STANDARD.decode(f.next()?).ok()?;
    // the blob names its own type first: a line whose type and blob disagree is not this key
    let n = usize::try_from(u32::from_be_bytes(blob.get(..4)?.try_into().ok()?)).ok()?;
    if blob.get(4..4 + n)? != ED25519.as_bytes() {
        return None;
    }
    Some(format!("SHA256:{}", STANDARD_NO_PAD.encode(Sha256::digest(&blob))))
}

/// The `ssh-ed25519` key tailscale serves for this computer's Tailscale SSH (`Self.SSH_HostKeys` in
/// `tailscale status --json`).
pub fn tailscale_key(status: &str) -> Option<String> {
    let j: Value = serde_json::from_str(status).ok()?;
    let keys = j.get("Self")?.get("SSH_HostKeys")?.as_array()?;
    keys.iter().filter_map(Value::as_str).find_map(fingerprint)
}

/// Percent-encodes all but URL-safe unreserved bytes (a fingerprint's `+` and `/`, a name's spaces).
fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// The pairing code: what the phone's `fromPairingCode` reads back to `user@host[:port]` with `fp` pinned.
pub fn code(user: &str, host: &str, port: u16, fp: &str, name: &str) -> String {
    let at = if host.contains(':') { format!("[{host}]") } else { host.to_owned() };
    let port = if port == 22 { String::new() } else { format!(":{port}") };
    format!("wisp+ssh://{}@{at}{port}?fp={}&name={}", enc(user), enc(fp), enc(name))
}

/// The QR's modules, a row per line, `1` dark and `0` light, without the quiet zone (the kit draws it).
pub fn qr(text: &str) -> Vec<String> {
    let Ok(q) = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M) else { return Vec::new() };
    let w = q.width();
    let dark: Vec<bool> = q.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    dark.chunks(w).map(|r| r.iter().map(|&d| if d { '1' } else { '0' }).collect()).collect()
}

/// What the host read off this computer for the phone.
#[derive(Debug)]
pub struct PhoneFacts<'a> {
    pub user: &'a str,
    /// `hostname` (`Studio.local` on a Mac): on the same Wi-Fi
    pub hostname: &'a str,
    pub ssh: SshServer,
    pub tailscale: &'a TailscaleSelf,
    /// sshd's `ssh_host_ed25519_key.pub`
    pub host_key: Option<&'a str>,
    /// `tailscale status --json`, for Tailscale SSH's own key
    pub tailscale_status: Option<&'a str>,
    pub supported: bool,
}

/// A code per way the phone can reach this computer: over the tailnet first (it works away from home), then the
/// local network. A way whose host key can't be read has no code: typed by hand, the phone keeps the first key.
pub fn pairing(f: &PhoneFacts<'_>) -> PhonePairing {
    let sshd = f.host_key.and_then(fingerprint);
    let name = f.hostname.trim_end_matches(".local").trim_end_matches('.');
    let name = if name.is_empty() { f.hostname } else { name };
    let mut codes = Vec::new();
    let mut push = |via: &str, host: &str, fp: Option<String>| {
        let Some(fp) = fp else { return };
        if host.is_empty() || f.user.is_empty() {
            return;
        }
        let text = code(f.user, host, f.ssh.port, &fp, name);
        codes.push(PhoneCode { via: via.to_owned(), host: host.to_owned(), qr: qr(&text), code: text, fingerprint: fp });
    };
    if f.tailscale.running {
        let host = f.tailscale.name.clone().filter(|n| !n.is_empty()).or_else(|| f.tailscale.ip.clone()).unwrap_or_default();
        let fp = if f.tailscale.ssh == Some(true) { f.tailscale_status.and_then(tailscale_key) } else { sshd.clone() };
        push("tailscale", &host, fp);
    }
    push("lan", f.hostname, sshd.clone());
    PhonePairing {
        user: f.user.to_owned(),
        hostname: f.hostname.to_owned(),
        ssh: f.ssh.clone(),
        supported: f.supported,
        fingerprint: sshd,
        codes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `ssh-keygen -t ed25519` output and what `ssh-keygen -lf` prints for it
    const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOL+UHy7JJ0+/Gnmol+2KyvIjTOTkpPUcZ/cIhh0pvyP root@studio";
    const FP: &str = "SHA256:ZFTmHqdnUHFNbD5Hpq9CQ5WRI4SlydKqJz50M8K+B+8";

    fn ssh(running: bool) -> SshServer {
        SshServer { running, banner: String::new(), port: 22 }
    }

    #[test]
    fn fingerprint_matches_ssh_keygen() {
        assert_eq!(fingerprint(KEY).as_deref(), Some(FP));
        assert_eq!(fingerprint("ecdsa-sha2-nistp256 AAAAE2VjZHNh x"), None, "only the key sshj is offered first");
        assert_eq!(fingerprint("ssh-ed25519 !!!"), None);
        assert_eq!(
            fingerprint("ssh-ed25519 AAAAB3NzaC1yc2EAAAADAQABAAAAgQDFV6yq7UhLltiR7goKHu0E"),
            None,
            "an rsa blob under an ed25519 name"
        );
        assert_eq!(fingerprint(""), None);
    }

    #[test]
    fn the_code_reads_back_on_the_phone() {
        // the phone's fromPairingCode reads fp raw and decodes it; a `+` or `/` sent bare is ambiguous
        assert_eq!(
            code("mo", "Studio.local", 22, FP, "Studio"),
            "wisp+ssh://mo@Studio.local?fp=SHA256%3AZFTmHqdnUHFNbD5Hpq9CQ5WRI4SlydKqJz50M8K%2BB%2B8&name=Studio"
        );
        assert_eq!(code("mo", "fd7a::1", 2222, FP, "Lab Mac").split('?').next(), Some("wisp+ssh://mo@[fd7a::1]:2222"));
        assert!(code("mo", "x", 22, FP, "Lab Mac").ends_with("&name=Lab%20Mac"));
    }

    #[test]
    fn a_qr_is_square_and_scannable_size() {
        let q = qr(&code("mo", "studio.tail1.ts.net", 22, FP, "studio"));
        assert!(q.len() >= 21 && q.len() % 4 == 1, "a QR version is 17 + 4v modules wide: {}", q.len());
        assert!(q.iter().all(|r| r.len() == q.len() && r.chars().all(|c| c == '0' || c == '1')));
        assert!(q[0].starts_with("1111111"), "the finder pattern in the corner");
    }

    #[test]
    fn a_code_per_way_tailnet_first() {
        let ts = TailscaleSelf {
            installed: true,
            running: true,
            name: Some("studio.tail1.ts.net".into()),
            ip: Some("100.64.0.9".into()),
            ssh: Some(false),
        };
        let p = pairing(&PhoneFacts {
            user: "mo",
            hostname: "Studio.local",
            ssh: ssh(true),
            tailscale: &ts,
            host_key: Some(KEY),
            tailscale_status: None,
            supported: true,
        });
        let hosts: Vec<_> = p.codes.iter().map(|c| (c.via.as_str(), c.host.as_str())).collect();
        assert_eq!(hosts, [("tailscale", "studio.tail1.ts.net"), ("lan", "Studio.local")]);
        assert!(p.codes.iter().all(|c| c.fingerprint == FP && c.code.ends_with("&name=Studio")));
        assert_eq!(p.fingerprint.as_deref(), Some(FP));
    }

    #[test]
    fn tailscale_ssh_pins_tailscales_key_not_sshds() {
        let ts = TailscaleSelf { installed: true, running: true, name: Some("studio.ts.net".into()), ip: None, ssh: Some(true) };
        let other = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAILbR8Z1CUCHYa3SywUbgs14SsKCZRxmfl44cm2dew5y1";
        let status = format!(r#"{{"Self":{{"SSH_HostKeys":["ecdsa-sha2-nistp256 AAAA","{other}"]}}}}"#);
        let f = |s: Option<&str>| {
            pairing(&PhoneFacts {
                user: "mo",
                hostname: "Studio.local",
                ssh: ssh(true),
                tailscale: &ts,
                host_key: Some(KEY),
                tailscale_status: s,
                supported: true,
            })
        };
        let p = f(Some(&status));
        assert_eq!(p.codes[0].via, "tailscale");
        assert_eq!(p.codes[0].fingerprint, "SHA256:i1nXVMQrprhdJPfrE5UgodmAyLTBjnzjXTonuvN3sAQ");
        assert_ne!(p.codes[0].fingerprint, FP);
        // its key unknown: no tailnet code rather than a pin the phone would refuse
        assert_eq!(f(None).codes.iter().map(|c| c.via.as_str()).collect::<Vec<_>>(), ["lan"]);
    }

    #[test]
    fn no_host_key_no_code() {
        let ts = TailscaleSelf::default();
        let p = pairing(&PhoneFacts {
            user: "mo",
            hostname: "box",
            ssh: ssh(false),
            tailscale: &ts,
            host_key: None,
            tailscale_status: None,
            supported: true,
        });
        assert!(p.codes.is_empty());
        assert_eq!(p.fingerprint, None);
        assert!(!p.ssh.running);
    }
}
