//! deploy/refresh-harnesses.sh on a nearly full disk (2026-12-19: the daily image build took the last of it, and every
//! box and grid.db failed to write). It frees what it can first, and builds only when there's room. Docker, df, du, curl
//! and chown are fakes on PATH; each docker call is logged.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

const DOCKER: &str = r#"echo "$*" >> "$LOG"
case "$*" in *"--entrypoint wisp"*) [ -z "${NO_WISP:-}" ] && echo "wisp 1.2.3" ;; esac
exit 0"#;

fn run(name: &str, free_kb: u64, no_wisp: bool) -> (Output, String) {
    let dir = std::env::temp_dir().join(format!("wisp-refresh-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fake = |cmd: &str, body: &str| {
        let p = dir.join(cmd);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    fake("docker", DOCKER);
    fake("df", &format!("echo 'Filesystem 1024-blocks Used Available Capacity Mounted'\necho '/dev/sda1 78000000 1 {free_kb} 1% /'"));
    fake("du", "echo '4600\t/var/lib/wisp-grid-boxes/one'");
    fake("curl", r#"echo '[{"tag_name":"v2.6.4","prerelease":false,"draft":false}]'"#);
    fake("chown", "exit 0");
    let log = dir.join("docker.log");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("deploy/refresh-harnesses.sh");
    let mut cmd = Command::new("sh");
    cmd.arg(script).env("PATH", format!("{}:{}", dir.display(), std::env::var("PATH").unwrap())).env("LOG", &log);
    if no_wisp {
        cmd.env("NO_WISP", "1");
    }
    let out = cmd.output().unwrap();
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    (out, calls)
}

#[test]
fn a_low_disk_keeps_the_image_and_says_what_fills_it() {
    let (out, calls) = run("low", 3 * 1_048_576, false);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the unit has to fail to be seen");
    assert!(err.contains("low disk: 3 GB free") && err.contains("/var/lib/wisp-grid-boxes/one"), "{err}");
    assert_eq!(calls, "image prune -f\nbuilder prune -f\n", "it frees what it can and builds nothing");
}

#[test]
fn with_room_it_prunes_then_builds_and_retags() {
    let (out, calls) = run("room", 28 * 1_048_576, false);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let at = |what: &str| calls.find(what).unwrap_or_else(|| panic!("no `{what}` in {calls}"));
    assert!(at("image prune") < at("build -q") && at("build -q") < at("tag wisp-grid-user:next wisp-grid-user"), "{calls}");
    assert!(calls.contains("WISP_VERSION=1.2.3"), "{calls}");
}

#[test]
fn a_live_image_that_does_not_answer_builds_nothing() {
    let (out, calls) = run("no-wisp", 28 * 1_048_576, true);
    assert!(!out.status.success());
    assert!(!calls.contains("build -q"), "{calls}");
}
