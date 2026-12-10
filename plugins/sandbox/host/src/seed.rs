//! `sandbox.seed`, inside a sandbox only (`WISP_SANDBOX=1`, ADR-0047): the project comes in as a bundle and its
//! uncommitted changes, lands in `~/code/<name>` with its origin and author, and its `.wisp/sandbox.sh` runs once.

use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use wisp_kernel::{Ctx, Result, WireError};
use wisp_proc::{Env, ExecOpts, Proc};
use wisp_sandbox_api as api;
use wisp_sandbox_core as core;

/// Whether this wisp is a sandbox's (the grid starts a sandbox's box with `WISP_SANDBOX=1`).
pub fn in_sandbox(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env("WISP_SANDBOX").is_some_and(|v| v == "1")
}

pub(crate) async fn run(
    proc: &Proc,
    cwd: &Path,
    bin: &str,
    args: &[String],
    input: Option<Vec<u8>>,
    secs: u64,
) -> std::result::Result<String, String> {
    let opts = ExecOpts {
        cwd: Some(cwd.to_owned()),
        env: Env::default().with("GIT_TERMINAL_PROMPT", "0"),
        input,
        timeout: Some(Duration::from_secs(secs)),
        // a patch back is up to 16 MB (machines' cap); more is refused, never cut short
        max_output: 17 << 20,
        ..ExecOpts::default()
    };
    let r = proc.exec(bin, args, opts).await.map_err(|e| e.to_string())?;
    if r.truncated {
        return Err(format!("{bin} wrote more than 17 MB"));
    }
    if r.exit.success() { Ok(r.stdout_text()) } else { Err(format!("{}{}", r.stdout_text(), r.stderr_text()).trim().to_owned()) }
}

/// `~/.sandbox/incoming`: uploads waiting for their `sandbox.seed` (ADR-0060).
pub(crate) fn incoming(home: &Path) -> PathBuf {
    home.join(".sandbox").join("incoming")
}

/// An upload's bytes (`POST /api/sandbox/seed/<key>/<part>`), kept for `sandbox.seed {key}`.
pub async fn receive(home: &Path, key: &str, part: &str, bytes: &[u8]) -> Result<()> {
    let Some(name) = core::upload_name(key, part) else { return Err(WireError::invalid("a seed's part is a bundle or a patch")) };
    let dir = incoming(home);
    tokio::fs::create_dir_all(&dir).await.map_err(|e| WireError::internal(format!("~/.sandbox: {e}")))?;
    tokio::fs::write(dir.join(name), bytes).await.map_err(|e| WireError::internal(format!("the upload: {e}")))
}

/// One chunk of a chunked upload (`POST /api/sandbox/seed/<key>/<part>/<index>`, ADR-0192 §3.4), kept until
/// `sandbox.seed` joins them.
pub async fn receive_chunk(home: &Path, key: &str, part: &str, index: &str, bytes: &[u8]) -> Result<()> {
    let Some(name) = core::chunk_name(key, part, index) else {
        return Err(WireError::invalid("a seed's chunk is a bundle's or a patch's, numbered from 0"));
    };
    let dir = incoming(home);
    tokio::fs::create_dir_all(&dir).await.map_err(|e| WireError::internal(format!("~/.sandbox: {e}")))?;
    tokio::fs::write(dir.join(name), bytes).await.map_err(|e| WireError::internal(format!("the upload: {e}")))
}

/// A chunked part joined into `<key>.<part>` (its chunks deleted), checked against its SHA-256. `parts == 0`: it came
/// whole, nothing to join.
pub(crate) async fn join(home: &Path, key: &str, part: &str, parts: u32, sha: &str) -> Result<()> {
    use sha2::Digest as _;
    use tokio::io::AsyncWriteExt as _;
    if parts == 0 {
        return Ok(());
    }
    if parts > core::MAX_PARTS {
        return Err(WireError::invalid(format!("a seed's {part} comes in at most {} chunks", core::MAX_PARTS)));
    }
    let Some(whole) = core::upload_name(key, part) else { return Err(WireError::invalid("no such upload")) };
    let dir = incoming(home);
    let mut out = tokio::fs::File::create(dir.join(&whole)).await.map_err(|e| WireError::internal(format!("the upload: {e}")))?;
    let mut hash = sha2::Sha256::new();
    let mut size = 0usize;
    for i in 0..parts {
        let Some(name) = core::chunk_name(key, part, &i.to_string()) else { return Err(WireError::invalid("no such upload")) };
        let bytes = tokio::fs::read(dir.join(&name))
            .await
            .map_err(|_| WireError::not_found(format!("The {part}'s chunk {i} of {parts} never came: send it again.")))?;
        size += bytes.len();
        if size > wisp_machines_api::MAX_CARRY {
            return Err(WireError::invalid(format!("the {part} is over {} MB", wisp_machines_api::MAX_CARRY >> 20)));
        }
        hash.update(&bytes);
        out.write_all(&bytes).await.map_err(|e| WireError::internal(format!("the upload: {e}")))?;
        let _ = tokio::fs::remove_file(dir.join(name)).await;
    }
    out.flush().await.map_err(|e| WireError::internal(format!("the upload: {e}")))?;
    let got = crate::dest::hex(&hash.finalize());
    if !got.eq_ignore_ascii_case(sha.trim()) {
        let _ = tokio::fs::remove_file(dir.join(&whole)).await;
        return Err(WireError::invalid(format!("The {part} came in changed on the way (its SHA-256 isn't what was sent): send it again.")));
    }
    Ok(())
}

/// The folder's whole working state (tracked, changed and new files, not ignored ones) as a tree, read through a
/// scratch index: the folder's own index stays as it was.
pub(crate) async fn tree_of(proc: &Proc, dir: &Path) -> std::result::Result<String, String> {
    let scratch = std::env::temp_dir().join(format!("wisp-sbx-{}.index", wisp_kernel::ids::uuid7()));
    let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
    let out = async {
        run_in(proc, dir, &s(&["read-tree", "HEAD"]), &scratch).await?;
        run_in(proc, dir, &s(&["add", "-A"]), &scratch).await?;
        run_in(proc, dir, &s(&["write-tree"]), &scratch).await
    }
    .await;
    let _ = tokio::fs::remove_file(&scratch).await;
    out.map(|t| t.trim().to_owned())
}

async fn run_in(proc: &Proc, cwd: &Path, args: &[String], index: &Path) -> std::result::Result<String, String> {
    let opts = ExecOpts {
        cwd: Some(cwd.to_owned()),
        env: Env::default().with("GIT_TERMINAL_PROMPT", "0").with("GIT_INDEX_FILE", index.display().to_string()),
        timeout: Some(Duration::from_secs(120)),
        max_output: 1 << 20,
        ..ExecOpts::default()
    };
    let r = proc.exec("git", args, opts).await.map_err(|e| e.to_string())?;
    if r.exit.success() { Ok(r.stdout_text()) } else { Err(format!("{}{}", r.stdout_text(), r.stderr_text()).trim().to_owned()) }
}

/// Where the bundle is and what isn't committed: the upload `key` names (ADR-0060), or the inline ones.
async fn bundle_and_patch(home: &Path, name: &str, a: &api::SeedArgs) -> Result<Option<(PathBuf, Vec<u8>, Vec<PathBuf>)>> {
    if !a.key.is_empty() {
        join(home, &a.key, "bundle", a.bundle_parts, &a.bundle_sha256).await?;
        join(home, &a.key, "patch", a.patch_parts, &a.patch_sha256).await?;
        let (Some(b), Some(p)) = (core::upload_name(&a.key, "bundle"), core::upload_name(&a.key, "patch")) else {
            return Err(WireError::invalid("no such upload"));
        };
        let (b, p) = (incoming(home).join(b), incoming(home).join(p));
        if !tokio::fs::metadata(&b).await.is_ok_and(|m| m.is_file()) {
            return Err(WireError::not_found("Nothing was sent here for that seed."));
        }
        let patch = tokio::fs::read(&p).await.unwrap_or_default();
        return Ok(Some((b.clone(), patch, vec![b, p])));
    }
    if a.bundle.is_empty() {
        return Ok(None);
    }
    let bytes =
        base64::engine::general_purpose::STANDARD.decode(a.bundle.as_bytes()).map_err(|_| WireError::invalid("the bundle isn't base64"))?;
    let bundle = home.join(".sandbox").join(format!("{name}.bundle"));
    if let Some(p) = bundle.parent() {
        let _ = tokio::fs::create_dir_all(p).await;
    }
    tokio::fs::write(&bundle, bytes).await.map_err(|e| WireError::internal(format!("the bundle: {e}")))?;
    Ok(Some((bundle.clone(), a.patch.clone().into_bytes(), vec![bundle])))
}

/// The git commands for this seed: a thin one (ADR-0197) clones the origin and fetches the bundle of what it lacks
/// (an empty bundle: nothing), a whole one clones the bundle.
async fn seed_plan(a: &api::SeedArgs, bundle: &Path, dir: &Path) -> Result<Vec<Vec<String>>> {
    let (b, d) = (bundle.display().to_string(), dir.display().to_string());
    if !a.thin {
        return Ok(core::seed_commands(&b, &d, &a.branch, &a.origin));
    }
    let Some(url) = core::clone_url(&a.origin) else {
        return Err(WireError::invalid("a thin seed needs an origin this sandbox can reach"));
    };
    if a.head.is_empty() || !a.head.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(WireError::invalid("a thin seed needs the commit to check out"));
    }
    let empty = tokio::fs::metadata(bundle).await.map_or(true, |m| m.len() == 0);
    Ok(core::seed_thin_commands(&url, (!empty).then_some(b.as_str()), &d, &a.branch, &a.head, &a.origin))
}

/// A folder a warm sandbox seeded ahead (ADR-0202) brought to `a.head` in place: the bundle of what the origin lacks
/// in, the origin's newer commits fetched when the head isn't there yet, the head checked out over what the seed ahead
/// left, untracked files cleared. False: it isn't such a folder or a step failed; the seed clones afresh.
async fn refresh(proc: &Proc, code: &Path, a: &api::SeedArgs, bundle: &Path, dir: &Path) -> bool {
    let Some(url) = core::clone_url(&a.origin) else { return false };
    let is_repo = tokio::fs::metadata(dir.join(".git")).await.is_ok_and(|m| m.is_dir());
    if !a.thin || a.head.is_empty() || !a.head.chars().all(|c| c.is_ascii_hexdigit()) || !is_repo {
        return false;
    }
    let d = dir.display().to_string();
    let empty = tokio::fs::metadata(bundle).await.map_or(true, |m| m.len() == 0);
    let b = bundle.display().to_string();
    let head_check = ["-C", d.as_str(), "cat-file", "-e", &format!("{}^{{commit}}", a.head)].map(str::to_owned).to_vec();
    let mut commands = core::refresh_commands((!empty).then_some(b.as_str()), &d, &a.branch, &a.head);
    // the bundle first: the head may be one of its commits
    if !empty && run(proc, code, "git", &commands.remove(0), None, 300).await.is_err() {
        return false;
    }
    // a head newer than the one seeded ahead: the origin's commits since
    if run(proc, code, "git", &head_check, None, 30).await.is_err()
        && (run(proc, code, "git", &core::refresh_fetch(&url, &d), None, 300).await.is_err()
            || run(proc, code, "git", &head_check, None, 30).await.is_err())
    {
        return false;
    }
    for args in commands {
        if let Err(e) = run(proc, code, "git", &args, None, 300).await {
            tracing::info!(error = %e, "sandbox: a warm folder couldn't be refreshed: it's cloned afresh");
            return false;
        }
    }
    true
}

/// Takes the project into `home/code/<name>`; its folder, and what its setup said when it ran.
pub async fn seed(ctx: &Ctx, home: &Path, a: &api::SeedArgs) -> Result<api::Seeded> {
    let proc = ctx.service::<Proc>()?;
    let name = core::name_of(&a.name);
    let code = home.join("code");
    let dir = code.join(&name);
    tokio::fs::create_dir_all(&code).await.map_err(|e| WireError::internal(format!("~/code: {e}")))?;
    let Some((bundle, patch, used)) = bundle_and_patch(home, &name, a).await? else {
        tokio::fs::create_dir_all(&dir).await.map_err(|e| WireError::internal(format!("{name}: {e}")))?;
        return Ok(api::Seeded { cwd: dir.display().to_string(), setup: None, setup_failed: false });
    };
    // a warm sandbox's folder, seeded ahead (ADR-0202): brought to this head in place, else cloned afresh below
    let refreshed = a.refresh && refresh(&proc, &code, a, &bundle, &dir).await;
    // the same folder again (a delegate's or judges' sandbox, the next time): a fresh copy of what came now. A crew
    // member's own sandbox names each seed's folder apart (`core::seed_folder`), so a job never wipes another's
    if !refreshed {
        let _ = wisp_proc::remove_tree(&dir).await;
    }
    let commands = if refreshed { Vec::new() } else { seed_plan(a, &bundle, &dir).await? };
    let cloned = async {
        for args in commands {
            run(&proc, &code, "git", &args, None, 300)
                .await
                .map_err(|e| WireError::internal(format!("git {}: {e}", args.first().map_or("", String::as_str))))?;
        }
        Ok::<(), WireError>(())
    }
    .await;
    for f in used {
        let _ = tokio::fs::remove_file(f).await;
    }
    if cloned.is_err() {
        // a thin seed that couldn't reach its origin leaves nothing half made: the whole project comes next
        let _ = wisp_proc::remove_tree(&dir).await;
    }
    cloned?;
    let set = |k: &str, v: &str| ["config", k, v].map(str::to_owned).to_vec();
    if !a.author_name.is_empty() {
        let _ = run(&proc, &dir, "git", &set("user.name", &a.author_name), None, 10).await;
    }
    if !a.author_email.is_empty() {
        let _ = run(&proc, &dir, "git", &set("user.email", &a.author_email), None, 10).await;
    }
    if !patch.iter().all(u8::is_ascii_whitespace) {
        let apply = ["apply", "--whitespace=nowarn", "-"].map(str::to_owned).to_vec();
        run(&proc, &dir, "git", &apply, Some(patch), 120)
            .await
            .map_err(|e| WireError::internal(format!("the uncommitted changes didn't apply: {e}")))?;
    }
    // what it was when it came, new files too: a delegate's changes go back as the difference from this (no commit
    // made, no ref moved, the folder's index untouched)
    let base = tree_of(&proc, &dir).await.map_err(|e| WireError::internal(format!("the project's state: {e}")))?;
    let _ = tokio::fs::write(home.join(".sandbox").join(format!("base-{name}")), base).await;
    let (setup, setup_failed) = match setup_once(&proc, home, &dir, &name).await {
        Some((said, ok)) => (Some(said), !ok),
        None => (None, false),
    };
    Ok(api::Seeded { cwd: dir.display().to_string(), setup, setup_failed })
}

/// The project's `.wisp/sandbox.sh`, until it once succeeds in this folder (a mark in `~/.sandbox`): the end of what it
/// said, and whether it exited 0. A failed run leaves no mark, so the next seed runs it again (a mark written either
/// way kept a setup that failed once from ever running).
async fn setup_once(proc: &Proc, home: &Path, dir: &Path, name: &str) -> Option<(String, bool)> {
    let script = dir.join(".wisp").join("sandbox.sh");
    if !tokio::fs::metadata(&script).await.is_ok_and(|m| m.is_file()) {
        return None;
    }
    let mark: PathBuf = home.join(".sandbox").join(format!("setup-{name}"));
    if tokio::fs::metadata(&mark).await.is_ok() {
        return None;
    }
    let (said, ok) = match run(proc, dir, "sh", &[".wisp/sandbox.sh".to_owned()], None, 900).await {
        Ok(o) => (o, true),
        Err(e) => (format!("setup failed: {e}"), false),
    };
    if ok {
        let _ = tokio::fs::write(&mark, b"").await;
    }
    Some((said.chars().rev().take(4000).collect::<Vec<_>>().into_iter().rev().collect(), ok))
}

/// A project under `~/code` (spelled as the home is) and where its base is kept.
async fn project_at(home: &Path, cwd: &str) -> Result<(PathBuf, PathBuf)> {
    // spelled as the home is (ADR-0071): the task's folder may come in either spelling of one folder
    let dir = wisp_proc::plain_path(cwd).await;
    let name = core::name_of(&dir.to_string_lossy());
    if !dir.starts_with(home.join("code")) {
        return Err(WireError::invalid("only a project under ~/code has changes to give back"));
    }
    Ok((dir, home.join(".sandbox").join(format!("base-{name}"))))
}

/// `sandbox.patch` (inside a sandbox): what changed in a project since it came in (or since its changes last came
/// back, `sandbox.rebase`), new files too, as one binary diff; and the state it goes up to.
pub async fn patch(ctx: &Ctx, home: &Path, cwd: &str) -> Result<api::Patch> {
    let proc = ctx.service::<Proc>()?;
    let (dir, at) = project_at(home, cwd).await?;
    let base = tokio::fs::read_to_string(at).await.map_err(|_| WireError::not_found("That project didn't come in through a seed."))?;
    // new files count: the folder's whole state now, through a scratch index
    let now = tree_of(&proc, &dir).await.map_err(|e| WireError::internal(format!("the project's state: {e}")))?;
    let diff = run(&proc, &dir, "git", &["diff".to_owned(), "--binary".to_owned(), base.trim().to_owned(), now.clone()], None, 120)
        .await
        .map_err(|e| WireError::internal(format!("git diff: {e}")))?;
    // what deleting the sandbox loses (Done's question): uncommitted files, and whether its commits went up
    let git = |args: &[&str]| args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
    let (st, br) = (git(&["status", "--porcelain", "--untracked-files=all"]), git(&["branch", "--remotes", "--contains", "HEAD"]));
    let (status, remote) = tokio::join!(run(&proc, &dir, "git", &st, None, 60), run(&proc, &dir, "git", &br, None, 60));
    let uncommitted = status.map_or(0, |s| u32::try_from(s.lines().filter(|l| !l.trim().is_empty()).count()).unwrap_or(u32::MAX));
    let pushed = remote.is_ok_and(|r| r.lines().any(|l| !l.trim().is_empty()));
    Ok(api::Patch { patch: diff, tree: now, uncommitted, pushed })
}

/// `sandbox.rebase` (inside a sandbox): a job's changes came back (into the lead's folder, or kept in a file there),
/// so the project's changes now count from `tree`, the state that patch went up to. Without it every later job's
/// patch carried the earlier jobs' changes too, which clash with themselves in the lead's folder.
pub async fn rebase(ctx: &Ctx, home: &Path, a: &api::RebaseArgs) -> Result<api::Empty> {
    let proc = ctx.service::<Proc>()?;
    let (dir, at) = project_at(home, &a.cwd).await?;
    if tokio::fs::metadata(&at).await.is_err() {
        return Err(WireError::not_found("That project didn't come in through a seed."));
    }
    let tree = a.tree.trim();
    if tree.is_empty() || !tree.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(WireError::invalid("tree: a tree id the patch named"));
    }
    // one this project has, and a tree (never a ref or a path the caller made up)
    let kind = run(&proc, &dir, "git", &["cat-file".to_owned(), "-t".to_owned(), tree.to_owned()], None, 30)
        .await
        .map_err(|_| WireError::not_found("That project has no such state."))?;
    if kind.trim() != "tree" {
        return Err(WireError::invalid("tree: a tree id the patch named"));
    }
    tokio::fs::write(&at, tree).await.map_err(|e| WireError::internal(format!("the project's base: {e}")))?;
    Ok(api::Empty {})
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// ADR-0192 §3.4: chunks come in any order and join in index order into the part, checked by its hash; one
    /// missing, or one changed on the way, fails the seed and says so.
    #[tokio::test]
    async fn chunks_join_in_order_and_a_missing_or_changed_one_fails_the_seed() {
        use sha2::Digest as _;
        let home = std::env::temp_dir().join(format!("wisp-chunks-{}", wisp_kernel::ids::uuid7()));
        let whole: Vec<u8> = (0..2500u32).map(|i| u8::try_from(i % 251).unwrap()).collect();
        let sha = crate::dest::hex(&sha2::Sha256::digest(&whole));
        let cuts: Vec<&[u8]> = whole.chunks(1000).collect();
        for i in [2usize, 0, 1] {
            receive_chunk(&home, "seed-a", "bundle", &i.to_string(), cuts[i]).await.unwrap();
        }
        join(&home, "seed-a", "bundle", 3, &sha).await.unwrap();
        assert_eq!(tokio::fs::read(incoming(&home).join("seed-a.bundle")).await.unwrap(), whole);
        assert!(!incoming(&home).join("seed-a.bundle.0").exists(), "its chunks go once joined");
        // one never came
        receive_chunk(&home, "seed-b", "bundle", "0", cuts[0]).await.unwrap();
        let e = join(&home, "seed-b", "bundle", 2, &sha).await.unwrap_err();
        assert!(e.message.contains("chunk 1 of 2 never came"), "{}", e.message);
        // one changed on the way: nothing is kept
        for (i, c) in cuts.iter().enumerate() {
            let mut c = c.to_vec();
            if i == 1 {
                c[7] ^= 1;
            }
            receive_chunk(&home, "seed-c", "bundle", &i.to_string(), &c).await.unwrap();
        }
        let e = join(&home, "seed-c", "bundle", 3, &sha).await.unwrap_err();
        assert!(e.message.contains("changed on the way"), "{}", e.message);
        assert!(!incoming(&home).join("seed-c.bundle").exists());
        assert!(receive_chunk(&home, "seed-d", "bundle", "01", b"x").await.is_err());
        let _ = std::fs::remove_dir_all(&home);
    }

    fn sh(at: &Path, args: &[&str]) {
        let o = std::process::Command::new("git").current_dir(at).args(args).output().unwrap();
        assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }

    /// Round 188's sweep: `tree_of` starts from an empty index (`read-tree HEAD` records no stat data), so git
    /// re-hashes every file and a same-size edit in the real index's own second is never mistaken for clean.
    /// Stamps pinned as in carry.rs's test; a seeded copy with a fresh mtime would fail here.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_same_size_edit_in_the_index_s_own_second_is_a_change() {
        let dir = std::env::temp_dir().join(format!("wisp-sbx-racy-{}", wisp_kernel::ids::uuid7()));
        std::fs::create_dir_all(&dir).unwrap();
        sh(&dir, &["init", "-q"]);
        sh(&dir, &["config", "core.autocrlf", "false"]);
        sh(&dir, &["config", "core.trustctime", "false"]);
        let then = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let stamp = |p: &Path| std::fs::OpenOptions::new().write(true).open(p).unwrap().set_modified(then).unwrap();
        std::fs::write(dir.join("math.js"), "a - b\n").unwrap();
        stamp(&dir.join("math.js"));
        sh(&dir, &["add", "."]);
        sh(&dir, &["-c", "user.name=T", "-c", "user.email=t@e", "commit", "-qm", "one"]);
        stamp(&dir.join(".git/index"));
        std::fs::write(dir.join("math.js"), "a + b\n").unwrap();
        stamp(&dir.join("math.js"));
        let proc = wisp_proc::local();
        let tree = tree_of(&proc, &dir).await.unwrap();
        let o = std::process::Command::new("git").current_dir(&dir).args(["show", &format!("{tree}:math.js")]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout), "a + b\n", "the edit is seen");
        let _ = std::fs::remove_dir_all(dir);
    }
}
