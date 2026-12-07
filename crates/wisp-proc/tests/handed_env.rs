//! The variables a BYOC sandbox's claim hands its wisp (ADR-0192 §3.2): every child gets them, none is in this
//! process's own environment. Its own test binary, since they are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "a test: failing loudly is the point")]
#![cfg(unix)]

mod common;

use common::args;
use wisp_proc::{Env, ExecOpts};

#[tokio::test]
async fn handed_variables_reach_every_child_and_never_this_processs_own_environment() {
    let proc = wisp_proc::local();
    let echo = |opts: ExecOpts| {
        let proc = proc.clone();
        async move {
            let r = proc.exec("sh", &args(&["-c", "printf '%s' \"${WISP_T_TOKEN-unset}\""]), opts).await.unwrap();
            String::from_utf8(r.stdout).unwrap()
        }
    };
    assert_eq!(echo(ExecOpts::default()).await, "unset");
    wisp_proc::set_env(vec![("WISP_T_TOKEN".into(), "sk-handed".into())]);
    assert_eq!(echo(ExecOpts::default()).await, "sk-handed", "a child gets it");
    assert!(std::env::var("WISP_T_TOKEN").is_err(), "never in this process's own environment");
    assert!(wisp_proc::vars().iter().any(|(k, v)| k == "WISP_T_TOKEN" && v == "sk-handed"), "code reading the env sees it");
    assert_eq!(wisp_proc::var("WISP_T_TOKEN").as_deref(), Some("sk-handed"), "one variable, as a child sees it");
    let own = ExecOpts { env: Env::default().with("WISP_T_TOKEN", "mine"), ..ExecOpts::default() };
    assert_eq!(echo(own).await, "mine", "the caller's own word wins");
    let removed = ExecOpts { env: Env { remove: vec!["WISP_T_TOKEN".into()], ..Env::default() }, ..ExecOpts::default() };
    assert_eq!(echo(removed).await, "unset", "a removed one stays removed");
    let cleared = ExecOpts { env: Env::exactly([("PATH".to_owned(), "/usr/bin:/bin".to_owned())]), ..ExecOpts::default() };
    assert_eq!(echo(cleared).await, "unset", "a cleared environment gets none");
    wisp_proc::set_env(Vec::new());
    assert_eq!(echo(ExecOpts::default()).await, "unset");
}
