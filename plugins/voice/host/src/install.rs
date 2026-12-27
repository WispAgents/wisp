//! wisp's voice engine, installed on first use (ADR-0220): this platform's `wisp-voice` from the release wisp came
//! from, checked against the release's SHA256SUMS.txt, unpacked aside and moved in whole.

use std::path::Path;
use std::time::Duration;

use wisp_kernel::{Ctx, Result, WireError};
use wisp_proc::Proc;

/// Where the release keeps the engine (`WISP_VOICE_RELEASE` for a test's server).
const RELEASES: &str = "https://github.com/WispAgents/wisp/releases/download";

/// This platform's name in the release's downloads (`wisp-voice-<it>.tar.gz`), where there is an engine for it.
pub fn target(os: &str, arch: &str) -> Option<&'static str> {
    Some(match (os, arch) {
        ("macos", "aarch64") => "darwin-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("windows", "x86_64") => "win32-x64",
        ("windows", "aarch64") => "win32-arm64",
        _ => return None,
    })
}

/// The release a wisp of `version` came from: its tag, or the rolling `nightly`.
pub fn release_tag(version: &str) -> String {
    if version.contains("nightly") { "nightly".to_owned() } else { format!("v{version}") }
}

/// `name`'s sha256 in a release's SHA256SUMS.txt (`<hex>  <name>` lines).
pub fn sum_of(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let (hex, file) = (it.next()?, it.next()?);
        (file.trim_start_matches('*') == name && hex.len() == 64).then(|| hex.to_ascii_lowercase())
    })
}

/// `bytes`' sha256, in hex.
pub fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The file beside a downloaded engine that says which wisp it came with.
pub const STAMP: &str = "wisp-voice.version";

/// Downloads this platform's engine from the release wisp came from, checks it against the release's SHA256SUMS.txt,
/// and unpacks it into `bin_dir` (with the system's `tar`, on every platform wisp's voice runs on).
pub async fn install(ctx: &Ctx, proc: &Proc, bin_dir: &Path) -> Result<()> {
    let t = target(std::env::consts::OS, std::env::consts::ARCH)
        .ok_or_else(|| WireError::unavailable("wisp's voice has no engine for this computer's system yet"))?;
    let base = std::env::var("WISP_VOICE_RELEASE")
        .ok()
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| format!("{RELEASES}/{}", release_tag(env!("CARGO_PKG_VERSION"))));
    let net = wisp_kernel::services::net(ctx)?;
    let get = |url: String, timeout_ms: u64| {
        net.fetch(wisp_kernel::services::NetRequest {
            method: "GET".into(),
            url,
            headers: vec![("user-agent".into(), "wisp".into())],
            body: Vec::new(),
            timeout_ms,
        })
    };
    let name = format!("wisp-voice-{t}.tar.gz");
    let sums = get(format!("{base}/SHA256SUMS.txt"), 30_000).await?;
    let want = (sums.status == 200)
        .then(|| sum_of(&String::from_utf8_lossy(&sums.body), &name))
        .flatten()
        .ok_or_else(|| WireError::unavailable("wisp's voice engine isn't in this wisp's release"))?;
    let r = get(format!("{base}/{name}"), 300_000).await?;
    if r.status != 200 {
        return Err(WireError::unavailable(format!("wisp's voice engine didn't download (HTTP {})", r.status)));
    }
    if sha256(&r.body) != want {
        return Err(WireError::unavailable("wisp's voice engine didn't match its checksum: not installed"));
    }
    // unpacked aside, then moved in whole: a failed unpack (a full disk, a timeout) never leaves a cut engine where
    // the next start would find it
    let tmp = bin_dir.join(format!(".unpack-{}", std::process::id()));
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    tokio::fs::create_dir_all(&tmp).await.map_err(|e| WireError::unavailable(e.to_string()))?;
    let r = unpack(proc, &tmp, &r.body, bin_dir).await;
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    r?;
    tokio::fs::write(bin_dir.join(STAMP), env!("CARGO_PKG_VERSION")).await.map_err(|e| WireError::unavailable(e.to_string()))
}

async fn unpack(proc: &Proc, tmp: &Path, archive: &[u8], bin_dir: &Path) -> Result<()> {
    let io = |e: std::io::Error| WireError::unavailable(format!("wisp's voice engine didn't unpack: {e}"));
    tokio::fs::write(tmp.join("engine.tar.gz"), archive).await.map_err(io)?;
    // relative paths in the folder itself: Git's GNU tar on Windows reads `C:\…` as a remote host
    let args = vec!["-xzf".to_owned(), "engine.tar.gz".to_owned()];
    let opts = wisp_proc::ExecOpts { cwd: Some(tmp.to_path_buf()), timeout: Some(Duration::from_secs(60)), ..Default::default() };
    match proc.exec("tar", &args, opts).await {
        Ok(o) if o.exit.code == Some(0) => {}
        Ok(o) => {
            return Err(WireError::unavailable(format!(
                "wisp's voice engine didn't unpack: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            )));
        }
        Err(e) => return Err(WireError::unavailable(format!("wisp's voice engine didn't unpack: {e}"))),
    }
    let name = crate::exe_name();
    let from = tmp.join(name);
    if !tokio::fs::try_exists(&from).await.unwrap_or(false) {
        return Err(WireError::unavailable(format!("wisp's voice engine archive has no {name}")));
    }
    tokio::fs::rename(&from, bin_dir.join(name)).await.map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_release_names_each_platforms_engine_and_its_checksum() {
        assert_eq!(target("macos", "aarch64"), Some("darwin-arm64"));
        assert_eq!(target("windows", "x86_64"), Some("win32-x64"));
        assert_eq!(target("linux", "arm"), None, "no engine for 32-bit ARM");
        assert_eq!(release_tag("1.2.0"), "v1.2.0");
        assert_eq!(release_tag("1.2.0-nightly.20261214"), "nightly");
        let sums = format!("{}  wisp-bin-linux-x64.tar.gz\n{}  wisp-voice-linux-x64.tar.gz\n", "a".repeat(64), "B".repeat(64));
        assert_eq!(sum_of(&sums, "wisp-voice-linux-x64.tar.gz"), Some("b".repeat(64)));
        assert_eq!(sum_of(&sums, "wisp-voice-darwin-x64.tar.gz"), None);
        assert_eq!(sum_of("short  wisp-voice-linux-x64.tar.gz", "wisp-voice-linux-x64.tar.gz"), None);
        assert_eq!(hex(&[0, 255, 16]), "00ff10");
    }
}
