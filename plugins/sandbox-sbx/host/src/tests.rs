#![allow(clippy::unwrap_used)]

use std::sync::{Arc, Mutex};

use wisp_proc::Exit;
use wisp_proc::sim::{SimIo, SimProc};
use wisp_sandbox_api::provider::QuietSetup;

use super::*;

const HOST: &str = "h0011aabbccdd";
const NAME: &str = "wisp-h0011aabbccdd-0123abcd";

fn dest() -> DestConfig {
    DestConfig { name: "local".into(), provider: "sbx".into(), host: HOST.into(), ..DestConfig::default() }
}

fn spec() -> CreateSpec {
    CreateSpec { sandbox_id: "0123abcd".into(), claim_hash: format!("sha256:{}", "c".repeat(64)), ..CreateSpec::default() }
}

/// How the fake sbx answers: by its first argument, (stdout, stderr, exit code).
type Answer = Arc<dyn Fn(&[String]) -> (String, String, i32) + Send + Sync>;

/// A fake `sbx` answering as `answer` says, every argv it got kept.
fn fake(answer: Answer) -> (Sbx, SimProc, Arc<Mutex<Vec<Vec<String>>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let sim = SimProc::new().program("sbx", move |io: SimIo| {
        s.lock().unwrap().push(io.args.clone());
        let (out, err, code) = answer(&io.args);
        async move {
            io.print(out.as_bytes()).await;
            io.eprint(err.as_bytes()).await;
            Exit { code: Some(code), signal: None }
        }
    });
    (Sbx::with(Arc::new(sim.clone())), sim, seen)
}

fn ok(out: &str) -> (String, String, i32) {
    (out.to_owned(), String::new(), 0)
}

fn fails(err: &str) -> (String, String, i32) {
    (String::new(), err.to_owned(), 1)
}

#[tokio::test]
async fn a_sandbox_is_made_its_wisp_fetched_then_served_from_a_detached_session() {
    let (sbx, sim, seen) = fake(Arc::new(|a| ok(if a[0] == "version" { "sbx version v0.55.0 4e3a" } else { "" })));
    let made = sbx.create(&dest(), spec()).await.unwrap();
    assert_eq!(made.id, NAME);
    let port: u16 = made.endpoint.strip_prefix("http://127.0.0.1:").unwrap().parse().unwrap();
    assert!(made.tls_pin.is_none());
    let calls = seen.lock().unwrap().clone();
    assert_eq!(calls.len(), 2, "create, install; the session is detached: {calls:?}");
    let create = calls[0].join(" ");
    assert!(create.starts_with(&format!("create claude --name {NAME} --publish 127.0.0.1:{port}:4477")), "{create}");
    assert_eq!(calls[1][..2], ["exec".to_owned(), NAME.to_owned()]);
    assert!(calls[1][4].contains(&format!("v='{VERSION}'")), "this wisp's own release");
    let spawned = sim.spawned();
    let serve = spawned.iter().find(|s| s.detached).unwrap();
    assert_eq!(serve.bin, "sbx");
    assert!(serve.args.iter().any(|a| a.starts_with("WISP_SANDBOX_CLAIM=sha256:")));
    assert!(serve.args.last().unwrap().contains("serve --port 4477"));
}

#[tokio::test]
async fn an_unreleased_linux_wisp_from_this_computer_goes_in_by_sbx_cp_in_place_of_the_release() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let sim = SimProc::new().program("sbx", move |io: SimIo| {
        s.lock().unwrap().push(io.args.clone());
        async move { Exit { code: Some(0), signal: None } }
    });
    let sbx = Sbx::with_local(Arc::new(sim.clone()), "/tmp/build/wisp");
    sbx.create(&dest(), spec()).await.unwrap();
    let calls = seen.lock().unwrap().clone();
    assert_eq!(calls[1], ["cp", "/tmp/build/wisp", &format!("{NAME}:{}", core::STAGED)].map(str::to_owned), "{calls:?}");
    assert_eq!(calls[2][..2], ["exec".to_owned(), NAME.to_owned()]);
    assert!(
        calls[2][4].contains(&format!(".wisp-agents/{VERSION}\"")) && !calls[2][4].contains("registry.npmjs.org"),
        "placed, not fetched"
    );
    assert!(sim.spawned().iter().any(|s| s.detached && s.args.last().unwrap().contains(&format!(".wisp-agents/{VERSION}/bin/wisp"))));
}

#[tokio::test]
async fn a_sandbox_whose_wisp_cant_be_fetched_is_removed() {
    let (sbx, sim, seen) = fake(Arc::new(|a| match a[0].as_str() {
        "exec" => fails("curl: (6) Could not resolve host: registry.npmjs.org"),
        _ => ok(""),
    }));
    let e = sbx.create(&dest(), spec()).await.unwrap_err();
    assert!(e.message.contains("Couldn't put wisp") && e.message.contains("registry.npmjs.org"), "{}", e.message);
    let calls = seen.lock().unwrap().clone();
    assert_eq!(calls.last().unwrap(), &["rm", "--force", NAME].map(str::to_owned).to_vec());
    assert!(!sim.spawned().iter().any(|s| s.detached), "no session for a sandbox that's gone");
}

#[tokio::test]
async fn a_failed_create_says_what_sbx_said() {
    let (sbx, _, seen) = fake(Arc::new(|a| match a[0].as_str() {
        "create" => fails("Error: global network policy has not been initialized\n  try: sbx policy init <allow-all|balanced|deny-all>\n"),
        _ => ok(""),
    }));
    let e = sbx.create(&dest(), spec()).await.unwrap_err();
    assert!(e.message.contains("network policy has not been initialized") && e.message.contains("try: sbx policy init"), "{}", e.message);
    assert_eq!(seen.lock().unwrap().len(), 1);
    let bad = DestConfig { config: [("agent".to_owned(), json!("rm -rf"))].into_iter().collect(), ..dest() };
    assert!(sbx.create(&bad, spec()).await.unwrap_err().message.contains("isn't a Docker Sandboxes agent"));
}

#[tokio::test]
async fn list_probe_and_remove_read_sbx() {
    let ls = format!(
        r#"[{{"name":"{NAME}","status":"running"}},{{"name":"wisp-hffff-01","status":"stopped"}},{{"name":"claude-x","status":"running"}}]"#
    );
    let (sbx, _, seen) = fake(Arc::new(move |a| match (a[0].as_str(), a.get(1).map(String::as_str)) {
        ("ls", _) => ok(&ls),
        ("inspect", Some(NAME)) => ok(r#"{"name":"x","state":"running"}"#),
        ("inspect" | "rm", _) => fails("error: sandbox 'wisp-h1-02' not found\n  try: sbx ls\n"),
        _ => ok(""),
    }));
    let l = sbx.list(&dest()).await.unwrap();
    assert_eq!(
        l.iter().map(|s| (s.host.as_str(), s.state)).collect::<Vec<_>>(),
        [(HOST, RemoteState::Running), ("hffff", RemoteState::Gone)]
    );
    assert_eq!(sbx.probe(&dest(), NAME).await.unwrap(), RemoteState::Running);
    assert_eq!(sbx.probe(&dest(), "wisp-h1-02").await.unwrap(), RemoteState::Gone);
    assert_eq!(sbx.probe(&dest(), "claude-x").await.unwrap(), RemoteState::Gone, "never asks about another's");
    sbx.remove(&dest(), "wisp-h1-02").await.unwrap();
    assert!(sbx.remove(&dest(), "claude-x").await.is_err(), "never removes a sandbox wisp didn't make");
    seen.lock().unwrap().clear();
    sbx.teardown(&dest()).await.unwrap();
    let rms: Vec<String> = seen.lock().unwrap().iter().filter(|a| a[0] == "rm").map(|a| a[2].clone()).collect();
    assert_eq!(rms, [NAME], "only this computer's");
}

#[tokio::test]
async fn status_says_what_is_missing() {
    let (sbx, _, _) = fake(Arc::new(|a| match a[0].as_str() {
        "policy" => fails("Error: global network policy has not been initialized\n"),
        _ => ok("[]"),
    }));
    let s = sbx.status(&dest()).await.unwrap();
    assert!(!s.ready && s.message.contains("sbx policy init balanced"), "{}", s.message);
    assert!(s.note.unwrap().contains("microVM"));
    assert!(sbx.bootstrap(&dest(), &QuietSetup).await.is_err());

    let (signed_out, _, _) = fake(Arc::new(|_| fails("error: not signed in to Docker\n  try: sbx login\n")));
    let s = signed_out.status(&dest()).await.unwrap();
    assert!(!s.ready && s.message.contains("not signed in") && s.message.contains("sbx login"), "{}", s.message);

    let missing = Sbx::with(Arc::new(SimProc::new()));
    assert!(missing.status(&dest()).await.unwrap().message.contains("isn't installed"));
    assert!(missing.detect().await.unwrap().is_none());
}

#[tokio::test]
async fn a_ready_sbx_is_detected_and_set_up() {
    let (sbx, _, _) = fake(Arc::new(|a| ok(if a[0] == "version" { "sbx version v0.55.0 4e3a (build 1)" } else { "[]" })));
    assert_eq!(sbx.detect().await.unwrap().unwrap().found.as_deref(), Some("Docker Sandboxes v0.55.0"));
    assert!(sbx.status(&dest()).await.unwrap().ready);
    assert_eq!(sbx.bootstrap(&dest(), &QuietSetup).await.unwrap().state, json!({ "agent": "claude" }));
}

#[test]
fn sbx_is_a_local_provider_with_no_secret_field() {
    assert_eq!(SbxPlugin.manifest().id, "wisp.sandbox-sbx");
    let m = Sbx::default().meta();
    assert_eq!((m.id.as_str(), m.local, m.self_tls), ("sbx", true, false));
    assert!(m.fields.iter().all(|f| !f.secret && f.optional));
}
