//! A child started in a folder has that folder as its `PWD`, not the one of the shell wisp was started from: opencode
//! trusts `PWD` over its real folder, so a task's agent worked in the folder `wisp serve` was typed in.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "a test: failing loudly is the point")]
#![cfg(unix)]

use wisp_proc::{Env, ExecOpts};

/// `printenv`: a shell would set `PWD` right by itself.
async fn pwd(opts: ExecOpts) -> String {
    let r = wisp_proc::local().exec("printenv", &["PWD".to_owned()], opts).await.unwrap();
    String::from_utf8(r.stdout).unwrap().trim().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_child_is_told_the_folder_it_starts_in() {
    let dir = std::env::temp_dir().join(format!("wisp-pwd-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let at = |env: Env| ExecOpts { cwd: Some(dir.clone()), env, ..ExecOpts::default() };
    assert_eq!(pwd(at(Env::default())).await, dir.to_str().unwrap());
    assert_eq!(pwd(at(Env::default().with("PWD", "/mine"))).await, "/mine", "the caller's own word wins");
    assert_eq!(pwd(at(Env::exactly([("PATH".to_owned(), "/usr/bin:/bin".to_owned())]))).await, "", "a cleared environment gets none");
    std::fs::remove_dir_all(&dir).unwrap();
}
