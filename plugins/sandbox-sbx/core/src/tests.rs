#![allow(clippy::unwrap_used)]

use super::*;

fn spec() -> CreateSpec {
    CreateSpec {
        sandbox_id: "0123ABCD".into(),
        name: "fix it".into(),
        claim_hash: format!("sha256:{}", "c".repeat(64)),
        deadline_ms: Some(1_900_000_000_000),
        cpu_millis: Some(1500),
        memory_mb: Some(256),
        ..CreateSpec::default()
    }
}

#[test]
fn a_name_says_whose_and_which() {
    let n = name("h0011aabbccdd", "0123ABCD").unwrap();
    assert_eq!(n, "wisp-h0011aabbccdd-0123abcd");
    assert_eq!(parse_name(&n), Some(("h0011aabbccdd", "0123abcd")));
    assert!(name("h-1", "01").is_none() && name("h1", "../x").is_none() && name("", "01").is_none());
    assert!(!ours("claude-workspace") && !ours("wisp-probe") && !ours("wisp-a-b-c") && !ours("wisp-H1-01"));
}

#[test]
fn a_sandbox_is_made_with_nothing_of_this_computer_in_it() {
    let o = CreateOpts { agent: "claude".into(), image: Some(" ghcr.io/me/img:1 ".into()), port: 49180 };
    let a = create_args("wisp-h1-01", &spec(), &o);
    let s = a.join(" ");
    assert!(s.starts_with("create claude --name wisp-h1-01 --publish 127.0.0.1:49180:4477"), "{s}");
    assert!(s.contains("--skills off --static-mcp none --no-input"), "no skills store, no MCP server, never a prompt");
    assert!(s.contains("-t ghcr.io/me/img:1") && s.contains("--cpus 2") && s.contains("--memory 512m"), "{s}");
    assert!(!a.iter().any(|x| x.contains("WISP_") || x == "-e"), "the env goes with the session, not the sandbox's spec");
    let bare = create_args("wisp-h1-01", &CreateSpec::default(), &CreateOpts { agent: "shell".into(), image: None, port: 1 });
    assert!(!bare.iter().any(|x| x == "-t" || x == "--cpus" || x == "--memory"));
}

#[test]
fn the_session_starts_this_wisp_with_only_the_spec_env() {
    let a = serve_args("wisp-h1-01", &spec(), "1.0.0-alpha.31");
    let env: Vec<&str> = a.windows(2).filter(|w| w[0] == "-e").map(|w| w[1].split_once('=').unwrap().0).collect();
    assert_eq!(env, ["WISP_HOST", "WISP_PORT", "WISP_SANDBOX", "WISP_SANDBOX_CLAIM", "WISP_SANDBOX_DEADLINE"]);
    assert_eq!(a[0], "exec");
    assert_eq!(&a[a.len() - 4..a.len() - 1], ["wisp-h1-01", "sh", "-c"]);
    assert_eq!(a.last().unwrap(), "exec \"$HOME/.wisp-agents/1.0.0-alpha.31/bin/wisp\" serve --port 4477");
}

#[test]
fn the_install_fetches_this_release_once() {
    let s = install_script("1.0.0-alpha.31");
    assert!(s.contains("v='1.0.0-alpha.31'") && s.contains("[ -x \"$d/bin/wisp\" ] && exit 0"));
    assert!(s.contains("https://registry.npmjs.org/wisp-agents/-/wisp-agents-$v-linux-$a.tgz"));
    assert!(s.contains("mv \"$t\" \"$d\""), "a half-fetched release is never taken for a whole one");
    assert_eq!(install_args("n", "1")[..4], ["exec", "n", "sh", "-c"]);
    assert!(version_ok("1.0.0-alpha.31") && !version_ok("1'; rm -rf /") && !version_ok(""));
    assert!(agent_ok("codex").is_ok() && agent_ok("rm -rf").is_err());
}

#[test]
fn ls_and_inspect_read_as_sbx_prints_them() {
    // sbx 0.55's `ls --json`
    let ls = r#"[
      {"name":"wisp-h0011aabbccdd-0123abcd","id":"e005d4d5-ad77-43cb-bdda-4ff975c713b0","agent":"claude","status":"running",
       "ports":[{"host_ip":"127.0.0.1","host_port":49180,"sandbox_port":4477,"protocol":"tcp4"}],"created_at":"2026-12-07T23:57:24Z"},
      {"name":"wisp-h0011aabbccdd-0123abce","agent":"claude","status":"stopped"},
      {"name":"claude-myproject","agent":"claude","status":"running"}
    ]"#;
    let l = parse_ls(ls);
    assert_eq!(l.len(), 2, "only wisp's");
    assert_eq!(
        (l[0].id.as_str(), l[0].host.as_str(), l[0].sandbox.as_str(), l[0].state),
        ("wisp-h0011aabbccdd-0123abcd", "h0011aabbccdd", "0123abcd", RemoteState::Running)
    );
    assert_eq!(l[1].state, RemoteState::Gone, "stopped: its wisp and its claim ended");
    assert!(parse_ls("").is_empty() && parse_ls("[]").is_empty());
    assert_eq!(parse_inspect(r#"{"id":"a","name":"n","state":"running","uptime":"5s"}"#), RemoteState::Running);
    assert_eq!(parse_inspect(r#"{"state":"stopped"}"#), RemoteState::Gone);
    assert_eq!(parse_version("sbx version v0.55.0 4e3a1998 (build 46438929366.1)"), Some("v0.55.0"));
}

#[test]
fn errors_read_as_sbx_says_them() {
    let e = "error: sandbox 'wisp-nope-1' not found\n  try: sbx ls\n";
    assert_eq!(said(e), "sandbox 'wisp-nope-1' not found (try: sbx ls)");
    assert!(not_found(e));
    let p = "Error: global network policy has not been initialized\n  try: sbx policy init <allow-all|balanced|deny-all>\n";
    assert!(no_policy(p) && said(p).contains("sbx policy init"));
    assert_eq!(said(""), "no reason given");
}
