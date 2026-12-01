//! Formulas as folders (ADR-0034) from the terminal: every `*.wisp.yml` (and `wisp.yml`) in `.wisp/` or
//! the folder given is one configuration, evaluated by wisp-resources-core's `module::configure`. Here is
//! what needs files and processes: reading the folder, variables (`WISP_VAR_*`, the workspace's var file,
//! `--var-file`, `-var`), modules (a path, or git fetched by `wisp init` into `.wisp/modules/` and pinned
//! in `.wisp/lock.yml`), workspaces, and `init`, `output`, `graph`, `fmt`, `mv`, `import`, `destroy`, and
//! `export` to a folder (split by kind, `--with-deps`).
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use wisp_cli_core::term::{GREEN, YELLOW, paint};
use wisp_resources_api::{KindInfo, Resource};
use wisp_resources_core::export;
use wisp_resources_core::formula::{self, Format};
use wisp_resources_core::module::{self, Config, Env, Input};

use crate::client::{CliError, Client, Result};
use crate::code::Opts;
use crate::scripted::say;

/// Folders a formula folder holds that aren't formula files.
const SKIP: [&str; 5] = ["modules", "tasks", "history", "workspaces", "formulas"];

fn is_formula(name: &str) -> bool {
    name == "wisp.yml" || [".wisp.yml", ".wisp.yaml", ".wisp.json", ".wisp.toml"].iter().any(|e| name.ends_with(e))
}

/// The folder a command works on: `-f <folder>`, else `.wisp/`, else this folder when it has formula files.
pub fn folder(o: &Opts, cwd: &Path) -> Option<PathBuf> {
    if let Some(f) = o.files.first() {
        let p = cwd.join(f);
        return p.is_dir().then_some(p);
    }
    let dot = cwd.join(".wisp");
    if dot.is_dir() {
        return Some(dot);
    }
    let any = std::fs::read_dir(cwd).ok()?.flatten().any(|e| e.file_name().to_str().is_some_and(|n| n.ends_with(".wisp.yml")));
    if any {
        return Some(cwd.to_owned());
    }
    repo_dot(cwd)
}

/// The repo's `.wisp/` from a folder inside it (`wisp plan` in `src/` printed two usage lines and exited 2, where
/// `wisp run` found it; workflows QA round 11): up to the repo's top (the folder with `.git`), never past it, so a home
/// folder's own `~/.wisp` is never read as a formula folder.
fn repo_dot(cwd: &Path) -> Option<PathBuf> {
    for d in cwd.ancestors().skip(1) {
        let dot = d.join(".wisp");
        if dot.is_dir() && d.join(".git").exists() {
            return Some(dot);
        }
        if d.join(".git").exists() {
            return None;
        }
    }
    None
}

/// Every formula file under `dir` (its `modules/`, `tasks/`, `history/`, `workspaces/` aside), sorted.
pub fn files_in(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !name.starts_with('.') && (d != dir || !SKIP.contains(&name.as_str())) {
                    stack.push(p);
                }
            } else if is_formula(&name) && !name.ends_with(".vars.yml") {
                let shown = p.strip_prefix(dir).map_or_else(|_| p.display().to_string(), |r| r.display().to_string());
                if let Ok(text) = std::fs::read_to_string(&p) {
                    out.push((shown, text));
                }
            } else if let Some(better) = unread_formula(&p, &name) {
                say_unread(&p, dir, &better);
            }
        }
    }
    out.sort();
    out
}

/// A `.yml`/`.yaml` file that reads as a formula (it starts with `wisp:`) but isn't named one, so it isn't read: the
/// name it would be read under (`workflows/sub.yml` → `sub.wisp.yml`; workflows QA round 24: `.wisp/workflows/sub.yml`,
/// the `.github/workflows` habit, was skipped without a word and `wisp run sub` said no such workflow).
fn unread_formula(p: &Path, name: &str) -> Option<String> {
    let stem = name.strip_suffix(".yml").or_else(|| name.strip_suffix(".yaml"))?;
    if name.ends_with(".vars.yml") || name.ends_with(".vars.yaml") || stem == "lock" {
        return None;
    }
    let text = std::fs::read_to_string(p).ok()?;
    let first = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#') && *l != "---")?;
    first.starts_with("wisp:").then(|| format!("{stem}.wisp.yml"))
}

/// Says (once per file) that a formula-looking file isn't read, and the name that would be.
fn say_unread(p: &Path, dir: &Path, better: &str) {
    static SAID: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());
    if !SAID.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(p.to_owned()) {
        return;
    }
    let shown = p.strip_prefix(dir).map_or_else(|_| p.display().to_string(), |r| r.display().to_string());
    eprintln!("  ! {shown} isn't read: wisp reads wisp.yml and *.wisp.yml files (name it {better})");
}

/// The workspace selected in `dir` (`.wisp/.workspace`; `default` when none).
pub fn workspace(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(".workspace"))
        .map(|s| s.trim().to_owned())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "default".into())
}

fn yaml_map(path: &Path) -> Result<Map<String, Value>> {
    let text = std::fs::read_to_string(path).map_err(|e| CliError::said(crate::words::unreadable(path, &e)))?;
    let v = formula::documents(&text, formula::format_of(&path.display().to_string()))
        .map_err(CliError::said)?
        .into_iter()
        .next()
        .unwrap_or_default();
    Ok(v.as_object().cloned().unwrap_or_default())
}

/// The variables' values, later over earlier: `WISP_VAR_*`, the workspace's var file, `--var-file`s, `-var`s.
pub fn vars(o: &Opts, dir: &Path) -> Result<Map<String, Value>> {
    let mut out = Map::new();
    for (k, v) in std::env::vars() {
        if let Some(name) = k.strip_prefix("WISP_VAR_") {
            out.insert(name.to_owned(), json!(v));
        }
    }
    let ws = dir.join("workspaces").join(format!("{}.vars.yml", workspace(dir)));
    if ws.is_file() {
        out.extend(yaml_map(&ws)?);
    }
    for f in &o.var_files {
        out.extend(yaml_map(&dir.parent().unwrap_or(dir).join(f)).or_else(|_| yaml_map(Path::new(f)))?);
    }
    for (k, v) in &o.vars {
        out.insert(k.clone(), json!(v));
    }
    Ok(out)
}

/// Each declared variable with no value and no default, asked for (`ask` gets the question, answers a line);
/// an answer that isn't its type is refused.
pub fn ask_missing(
    declared: &[module::Variable],
    have: &mut Map<String, Value>,
    ask: &mut dyn FnMut(&str) -> Option<String>,
) -> Result<()> {
    let missing: Vec<&module::Variable> = declared.iter().filter(|v| v.default.is_none() && !have.contains_key(&v.name)).collect();
    for v in missing {
        let about = if v.description.is_empty() { String::new() } else { format!(" ({})", v.description) };
        let ty = if v.ty.is_empty() { "any" } else { v.ty.as_str() };
        let Some(answer) = ask(&format!("  var.{} [{ty}]{about}: ", v.name)).filter(|a| !a.is_empty()) else { continue };
        let typed = module::typed(v, json!(answer)).map_err(CliError::said)?;
        have.insert(v.name.clone(), typed);
    }
    Ok(())
}

/// A module source that git fetches (`git::…`, a URL, `github.com/…`), not a path.
fn remote(source: &str) -> bool {
    source.starts_with("git::") || source.contains("://") || source.starts_with("github.com/") || source.starts_with("gitlab.com/")
}

struct DirEnv {
    dir: PathBuf,
}

/// What a formula's evaluation reads from outside (`file()`, `env()`, a module's files) for a formula in `dir`: a
/// `-f` file's or `--formula`'s folder evaluates as `.wisp/` does (ADR-0111).
pub fn env_at(dir: &Path) -> impl Env {
    DirEnv { dir: dir.to_owned() }
}

impl Env for DirEnv {
    fn outside(&self, f: &str, arg: &str) -> std::result::Result<Value, String> {
        match f {
            "file" => std::fs::read_to_string(self.dir.join(arg)).map(Value::String).map_err(|e| format!("file(\"{arg}\"): {e}")),
            _ => Ok(std::env::var(arg).map_or(Value::Null, Value::String)),
        }
    }
    fn module(&mut self, name: &str, source: &str, from: &str) -> std::result::Result<Vec<(String, String)>, String> {
        let at = if remote(source) {
            let p = self.dir.join("modules").join(name);
            if !p.is_dir() {
                return Err(format!("{source} isn't fetched: run wisp init"));
            }
            p
        } else {
            let base = self.dir.join(from).parent().map_or_else(|| self.dir.clone(), Path::to_path_buf);
            let p = base.join(source);
            if !p.is_dir() {
                return Err(format!("{} isn't a folder", p.display()));
            }
            p
        };
        let (sub, _) = split_source(source);
        let at = if remote(source) && !sub.is_empty() { at.join(sub) } else { at };
        Ok(files_in(&at))
    }
}

/// `repo//sub/dir?ref=v1` → (`sub/dir`, `v1`).
fn split_source(source: &str) -> (String, String) {
    let (body, r) = source.split_once("?ref=").unwrap_or((source, ""));
    let body = body.trim_start_matches("git::");
    let after_scheme = body.find("://").map_or(0, |i| i + 3);
    let sub = body[after_scheme..].split_once("//").map(|(_, s)| s.to_owned()).unwrap_or_default();
    (sub, r.to_owned())
}

/// A `grid://<handle>/<key>[?ref=v2][#<cap>]` module source at the version to fetch: its own `?ref=`, else `pinned`
/// (`v3`, from lock.yml), else the latest. The `#<cap>` an unlisted share opens with (ADR-0130) stays, at the end.
fn grid_link(source: &str, pinned: Option<i64>) -> String {
    let (rest, cap) = source.split_once('#').map_or((source, String::new()), |(r, c)| (r, format!("#{c}")));
    // a cap written before `?ref=` (`#<cap>?ref=v2`) is still the cap, and its ref still the ref
    let (cap, late) = cap.split_once("?ref=").map_or((cap.clone(), String::new()), |(c, r)| (c.to_owned(), r.to_owned()));
    let (base, r) = rest.split_once("?ref=").unwrap_or((rest, ""));
    let r = if r.is_empty() { late } else { r.to_owned() };
    let want = if r.is_empty() { pinned.map(|v| format!("v{v}")).unwrap_or_default() } else { r };
    if want.is_empty() { format!("{base}{cap}") } else { format!("{base}?ref={want}{cap}") }
}

/// The folder evaluated: resources, outputs, graph.
pub fn config(o: &Opts, ks: &[KindInfo], dir: &Path) -> Result<Config> {
    let files = files_in(dir);
    if files.is_empty() {
        return Err(CliError::said(format!("no *.wisp.yml in {}", dir.display())));
    }
    let mut have = vars(o, dir)?;
    if std::io::IsTerminal::is_terminal(&std::io::stdin()) && std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        ask_missing(&module::declared(&files), &mut have, &mut |q| {
            eprint!("{q}");
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).ok().map(|_| line.trim().to_owned())
        })?;
    }
    let input = Input { files, vars: have, workspace: workspace(dir), ..Input::default() };
    let mut c = module::configure(&input, ks, &mut DirEnv { dir: dir.to_owned() }).map_err(CliError::said)?;
    let mut missing = BTreeSet::new();
    let src = crate::code::Files { cwd: dir.to_owned() };
    for r in &mut c.resources {
        formula::fill_env_spec(r, ks, &src, &mut missing);
    }
    if !missing.is_empty() {
        return Err(CliError::said(format!("unset environment variables: {}", missing.into_iter().collect::<Vec<_>>().join(", "))));
    }
    Ok(c)
}

fn git(args: &[&str], cwd: &Path) -> Result<String> {
    let o = std::process::Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|e| CliError::said(format!("git: {e}")))?;
    if !o.status.success() {
        return Err(CliError::said(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&o.stderr).trim())));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

/// The modules the folder uses, by name, from its files (without evaluating anything).
fn declared_modules(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (f, text) in files_in(dir) {
        for doc in formula::documents(&text, formula::format_of(&f)).unwrap_or_default() {
            for (k, d) in doc.get("modules").and_then(Value::as_object).into_iter().flatten() {
                if let Some(s) = d.get("source").and_then(Value::as_str) {
                    out.push((k.clone(), s.to_owned()));
                }
            }
        }
    }
    out
}

/// A folder's content hash (its formula files), for the lock file.
fn hash_of(files: &[(String, String)]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (n, t) in files {
        for b in n.bytes().chain(t.bytes()) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

/// `wisp init [-upgrade]`: `.wisp/` made if it isn't there, git modules fetched into `.wisp/modules/<name>`,
/// every module pinned in `.wisp/lock.yml` (a git module by its commit, a path by its files' hash).
pub fn init_modules(dir: &Path, upgrade: bool) -> Result<Vec<String>> {
    let lock_path = dir.join("lock.yml");
    let had = if lock_path.is_file() { yaml_map(&lock_path)? } else { Map::new() };
    let had = had.get("modules").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut lock = Map::new();
    let mut said = Vec::new();
    for (name, source) in declared_modules(dir) {
        if source.starts_with("grid://") {
            // a share on the grid: pinned by its version, moved by -upgrade (or its own ?ref=); lock.yml keeps the
            // source as written, its `#<cap>` too
            let pinned = had.get(&name).and_then(|m| m.get("version")).and_then(Value::as_i64).filter(|_| !upgrade);
            let (files, version) = crate::cloud_cli::fetch_module(&grid_link(&source, pinned))?;
            let at = dir.join("modules").join(&name);
            let _ = std::fs::remove_dir_all(&at);
            std::fs::create_dir_all(&at).map_err(|e| CliError::said(e.to_string()))?;
            for (f, text) in &files {
                std::fs::write(at.join(f), text).map_err(|e| CliError::said(e.to_string()))?;
            }
            said.push(format!("{name}: {source} at v{version}"));
            lock.insert(name, json!({ "source": source, "version": version }));
            continue;
        }
        if remote(&source) {
            let (_, r) = split_source(&source);
            let url = source.trim_start_matches("git::").split("?ref=").next().unwrap_or_default();
            let url = match url.find("://") {
                Some(i) => url[..i + 3].to_owned() + url[i + 3..].split("//").next().unwrap_or_default(),
                None => format!("https://{}", url.split("//").next().unwrap_or_default()),
            };
            let at = dir.join("modules").join(&name);
            let pinned = had.get(&name).and_then(|m| m.get("commit")).and_then(Value::as_str).map(str::to_owned);
            if !at.is_dir() {
                std::fs::create_dir_all(dir.join("modules")).map_err(|e| CliError::said(e.to_string()))?;
                git(&["clone", "--quiet", &url, &at.display().to_string()], dir)?;
            } else if upgrade {
                git(&["fetch", "--quiet", "--tags", "origin"], &at)?;
            }
            let want = match (&pinned, upgrade) {
                (Some(c), false) => c.clone(),
                _ if !r.is_empty() => r.clone(),
                _ => "origin/HEAD".into(),
            };
            git(&["checkout", "--quiet", &want], &at)
                .or_else(|_| git(&["checkout", "--quiet", "FETCH_HEAD"], &at).map(|_| String::new()))?;
            let commit = git(&["rev-parse", "HEAD"], &at)?;
            said.push(format!("{name}: {source} at {}", &commit[..commit.len().min(10)]));
            lock.insert(name, json!({ "source": source, "commit": commit }));
        } else {
            let p = dir.join(&source);
            let h = hash_of(&files_in(&p));
            said.push(format!("{name}: {source} ({h})"));
            lock.insert(name, json!({ "source": source, "hash": h }));
        }
    }
    if !lock.is_empty() {
        let text =
            format!("# wisp's module lock (wisp init; wisp init -upgrade to move them)\n{}", formula_yaml(&json!({ "modules": lock })));
        std::fs::write(&lock_path, text).map_err(|e| CliError::said(e.to_string()))?;
    }
    Ok(said)
}

fn formula_yaml(v: &Value) -> String {
    wisp_resources_core::export::yaml(v)
}

/// `wisp output [name] [--json]`.
pub fn output(c: &Config, o: &Opts) -> i32 {
    // a name the folder declares no output for is said, exit 1: it printed nothing (`null` with --json), exit 0, so
    // `url=$(wisp output nope)` was quietly empty (QA 2026-11-30)
    if let Some(w) = o.words.iter().find(|w| !c.outputs.iter().any(|(k, _)| k == *w)) {
        let have: Vec<&String> = c.outputs.iter().map(|(k, _)| k).collect();
        let list = if have.is_empty() {
            "it declares none".to_owned()
        } else {
            format!("it has {}", have.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", "))
        };
        eprintln!("  ✗ no output {w} here: {list}");
        return 1;
    }
    let pick: Vec<(&String, &Value)> = c.outputs.iter().filter(|(k, _)| o.words.is_empty() || o.words.contains(k)).collect();
    if o.json || (o.words.len() == 1 && pick.len() == 1) {
        let v = if o.words.len() == 1 {
            pick.first().map_or(Value::Null, |(_, v)| (*v).clone())
        } else {
            Value::Object(pick.iter().map(|(k, v)| ((*k).clone(), (*v).clone())).collect())
        };
        say(&match &v {
            Value::String(s) if !o.json => s.clone(),
            other => serde_json::to_string_pretty(other).unwrap_or_default(),
        });
        return 0;
    }
    for (k, v) in pick {
        say(&format!(
            "{k} = {}",
            match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            }
        ));
    }
    0
}

/// `wisp graph`: every address and what it references, as Graphviz.
pub fn graph(c: &Config) -> i32 {
    let mut s = String::from("digraph wisp {\n  rankdir = LR;\n");
    for (a, ..) in &c.addresses {
        let _ = writeln!(s, "  \"{a}\";");
    }
    for (a, b) in &c.edges {
        let _ = writeln!(s, "  \"{a}\" -> \"{b}\";");
    }
    s.push('}');
    say(&s);
    0
}

/// One file in wisp's layout: tabs to two spaces, no trailing blanks, one final newline.
pub fn fmt_text(text: &str) -> String {
    // a block scalar's text (`body: |`) is the value itself: a Makefile's tabs, Markdown's trailing double space. It
    // was rewritten like the rest, and `plan` then showed the skill changed (QA 2026-11-30). Elsewhere tabs and
    // trailing spaces are layout.
    let mut block: Option<usize> = None;
    let mut out: Vec<String> = Vec::new();
    for l in text.lines() {
        let indent = l.len() - l.trim_start().len();
        if let Some(b) = block {
            if l.trim().is_empty() || indent > b {
                out.push(l.to_owned());
                continue;
            }
            block = None;
        }
        let line = l.replace('\t', "  ").trim_end().to_owned();
        if block_start(&line) {
            block = Some(line.len() - line.trim_start().len());
        }
        out.push(line);
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

/// A line whose value is a block scalar to come (`body: |`, `- >-`, `text: |2+`).
fn block_start(line: &str) -> bool {
    let v = line.trim_end().rsplit_once(": ").map_or_else(|| line.trim_start().strip_prefix("- ").unwrap_or(""), |(_, v)| v).trim();
    let v = v.strip_prefix('|').or_else(|| v.strip_prefix('>'));
    v.is_some_and(|rest| rest.chars().all(|c| matches!(c, '-' | '+' | '0'..='9')))
}

/// `wisp fmt [--check]`: the folder's files in wisp's layout. → the files that changed (or would).
pub fn fmt(dir: &Path, check: bool) -> Result<Vec<String>> {
    let mut changed = Vec::new();
    for (f, text) in files_in(dir) {
        let t = fmt_text(&text);
        if t != text {
            if !check {
                std::fs::write(dir.join(&f), t).map_err(|e| CliError::said(e.to_string()))?;
            }
            changed.push(f);
        }
    }
    Ok(changed)
}

/// Replaces the address `from` (`kind.name`) by `to` in a text: its references and, on `line` (1-based,
/// its declaration), its name.
pub fn rename_text(text: &str, from: &str, to: &str, line: Option<usize>) -> String {
    let (_, old) = from.split_once('.').unwrap_or(("", from));
    let (_, new) = to.split_once('.').unwrap_or(("", to));
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mut out = String::new();
    for (i, l) in text.split_inclusive('\n').enumerate() {
        let mut l = l.to_owned();
        if Some(i + 1) == line {
            l = l.replacen(&format!("name: {old}"), &format!("name: {new}"), 1);
            if l.trim_start().starts_with(&format!("{old}:")) {
                l = l.replacen(&format!("{old}:"), &format!("{new}:"), 1);
            }
        }
        let mut s = String::new();
        let mut rest = l.as_str();
        while let Some(at) = rest.find(from) {
            let next = rest[at + from.len()..].chars().next();
            let before = rest[..at].chars().last();
            s.push_str(&rest[..at]);
            if next.is_some_and(ident) || before.is_some_and(|c| ident(c) || c == '.') {
                s.push_str(from);
            } else {
                s.push_str(to);
            }
            rest = &rest[at + from.len()..];
        }
        s.push_str(rest);
        out.push_str(&s);
    }
    out
}

/// The stored name and kind of an address (`agent.reviewer` → `reviewer`, inside a module `rev-reviewer`).
pub fn stored_name(c: &Config, address: &str) -> Option<(String, String)> {
    c.addresses.iter().find(|(a, ..)| a == address).map(|(_, k, n, _)| (n.clone(), k.clone()))
}

/// `wisp mv <from> <to>`: the declaration and every reference renamed in the folder's files.
/// The folder's config files as they are, to put back ([`restore`]) when a change to them can't be finished.
pub fn snapshot(dir: &Path) -> Vec<(String, String)> {
    files_in(dir)
}

/// The files as [`snapshot`] read them.
pub fn restore(dir: &Path, files: &[(String, String)]) {
    for (f, text) in files {
        let _ = std::fs::write(dir.join(f), text);
    }
}

pub fn mv(dir: &Path, c: &Config, from: &str, to: &str) -> Result<usize> {
    let (fk, _) = from.split_once('.').ok_or_else(|| CliError::said("wisp mv <kind>.<name> <kind>.<new name>"))?;
    if to.split_once('.').map(|(k, _)| k) != Some(fk) {
        return Err(CliError::said("wisp mv keeps the kind: agent.reviewer agent.critic"));
    }
    let decl = c.addresses.iter().find(|(a, ..)| a == from).ok_or_else(|| CliError::said(format!("{from} isn't declared here")))?;
    if c.addresses.iter().any(|(a, ..)| a == to) {
        return Err(CliError::said(format!("{to} is declared already")));
    }
    let (file, line) = decl.3.rsplit_once(':').map(|(f, l)| (f.to_owned(), l.parse().ok())).unwrap_or_default();
    let mut n = 0;
    for (f, text) in files_in(dir) {
        let t = rename_text(&text, from, to, if f == file { line } else { None });
        let t = rename_bare(&t, from, to);
        if t != text {
            std::fs::write(dir.join(&f), t).map_err(|e| CliError::said(e.to_string()))?;
            n += 1;
        }
    }
    Ok(n)
}

/// `kind.old` renamed `kind.new` where a field names it bare (AAC-2: `agent: builder` in a workflow's steps,
/// `skills: [tidy]`, a `- tidy` under `skills:`): only in a field whose name names that kind ([`kinds_named_by`]), never
/// the same word in another field, another kind's field, or a block of text (`prompt: |`). Line by line, so the file
/// keeps its comments, quotes and layout.
pub fn rename_bare(text: &str, from: &str, to: &str) -> String {
    let (Some((kind, old)), Some((_, new))) = (from.split_once('.'), to.split_once('.')) else { return text.to_owned() };
    let names = |key: &str| kinds_named_by(key.trim().trim_matches(|c| c == '"' || c == '\'')).contains(&kind);
    // the keys whose value goes on below them (indent, key), and the indent a block scalar's text is under
    let mut open: Vec<(usize, String)> = Vec::new();
    let mut block: Option<usize> = None;
    let mut out = String::with_capacity(text.len());
    for raw in text.split_inclusive('\n') {
        let body = raw.trim_end_matches(['\n', '\r']);
        let indent = body.len() - body.trim_start().len();
        if let Some(b) = block {
            if body.trim().is_empty() || indent > b {
                out.push_str(raw);
                continue;
            }
            block = None;
        }
        if body.trim().is_empty() || body.trim_start().starts_with('#') {
            out.push_str(raw);
            continue;
        }
        // `- ` markers: an item's key sits after its dash
        let mut rest = &body[indent..];
        let mut item = false;
        loop {
            if let Some(r) = rest.strip_prefix("- ") {
                rest = r.trim_start();
            } else if rest == "-" {
                rest = "";
            } else {
                break;
            }
            item = true;
        }
        let at = body.len() - rest.len();
        // what this line is under: an item may sit at its key's own indent (`skills:` then `- tidy` below it)
        open.retain(|(i, _)| if item { *i <= indent } else { *i < at });
        let (head, comment) = split_comment(rest);
        let line = match split_key(head) {
            Some((key, value)) => {
                let v = value.trim();
                if v.is_empty() {
                    open.push((at, key.to_owned()));
                    head.to_owned()
                } else if v.starts_with('|') || v.starts_with('>') {
                    block = Some(at);
                    head.to_owned()
                } else if names(key) {
                    format!("{key}:{}", rename_value(value, old, new))
                } else if v.starts_with('{') || v.starts_with('[') {
                    format!("{key}:{}", rename_flow(value, old, new, &names, false))
                } else {
                    head.to_owned()
                }
            }
            None if item && head.starts_with('{') => rename_flow(head, old, new, &names, false),
            // a bare item (`- tidy`) names what the key it's under names
            None if item && open.last().is_some_and(|(_, k)| names(k)) => rename_value(head, old, new),
            None => head.to_owned(),
        };
        out.push_str(&body[..body.len() - rest.len()]);
        out.push_str(&line);
        out.push_str(comment);
        out.push_str(&raw[body.len()..]);
    }
    out
}

/// `text` and its trailing ` # comment` (outside quotes).
fn split_comment(text: &str) -> (&str, &str) {
    let mut quote: Option<char> = None;
    let mut prev = ' ';
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '#') if prev.is_whitespace() => return text.split_at(i),
            _ => {}
        }
        prev = c;
    }
    (text, "")
}

/// `key: value` → (`key`, ` value`); None for a bare value. A `:` inside quotes or a flow isn't the key's.
fn split_key(text: &str) -> Option<(&str, &str)> {
    let mut quote: Option<char> = None;
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') if i == 0 => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '{' | '[') => return None,
            (None, ':') if text[i + 1..].is_empty() || text[i + 1..].starts_with(' ') => return Some((&text[..i], &text[i + 1..])),
            _ => {}
        }
    }
    None
}

/// A scalar value (` builder`, ` "builder"`) or a flow list (` [tidy, builder]`) with `old` made `new`.
fn rename_value(value: &str, old: &str, new: &str) -> String {
    let v = value.trim();
    if v.starts_with('[') {
        return rename_flow(value, old, new, &|_| true, true);
    }
    let lead = &value[..value.len() - value.trim_start().len()];
    let tail = &value[value.trim_end().len()..];
    let bare = v.trim_matches(|c| c == '"' || c == '\'');
    if bare == old && v.len() - bare.len() != 1 { format!("{lead}{}{tail}", v.replacen(old, new, 1)) } else { value.to_owned() }
}

/// A flow (`{ agent: builder, model: x }`, `[a, b]`) with `old` made `new` where it's a value of a key that names the
/// kind, or an item of a list that does (`all`).
fn rename_flow(text: &str, old: &str, new: &str, names: &dyn Fn(&str) -> bool, all: bool) -> String {
    let mut out = String::with_capacity(text.len());
    // per depth: whether this list's items name the kind (a map's: false)
    let mut lists: Vec<bool> = Vec::new();
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String, lists: &[bool]| {
        if token.is_empty() {
            return;
        }
        if let Some((k, v)) = token.split_once(':').filter(|(_, v)| v.is_empty() || v.starts_with(' ')) {
            let renamed = if names(k) { rename_value(v, old, new) } else { v.to_owned() };
            out.push_str(k);
            out.push(':');
            out.push_str(&renamed);
        } else if lists.last().copied().unwrap_or(false) {
            out.push_str(&rename_value(token, old, new));
        } else {
            out.push_str(token);
        }
        token.clear();
    };
    let mut quote: Option<char> = None;
    for c in text.chars() {
        if let Some(q) = quote {
            token.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => {
                quote = Some(c);
                token.push(c);
            }
            '[' => {
                // a list right after `key:` names what the key names
                let under = token.trim_end().strip_suffix(':').map(str::trim);
                let names_it = if lists.is_empty() && under.is_none() { all } else { under.is_some_and(names) };
                out.push_str(&token);
                token.clear();
                out.push(c);
                lists.push(names_it);
            }
            '{' => {
                out.push_str(&token);
                token.clear();
                out.push(c);
                lists.push(false);
            }
            ']' | '}' | ',' => {
                flush(&mut token, &mut out, &lists);
                out.push(c);
                if c != ',' {
                    lists.pop();
                }
            }
            _ => token.push(c),
        }
    }
    flush(&mut token, &mut out, &lists);
    out
}

/// Which kinds a field's value names, by the field's name (`agent: reviewer`, `skills: [tidy]`).
fn kinds_named_by(key: &str) -> &'static [&'static str] {
    match key {
        "goal" | "goals" => &["goal"],
        "agent" | "agents" | "judge" | "judges" | "review" | "lead" | "profile" => &["agent"],
        "skill" | "skills" => &["skill"],
        "team" => &["team"],
        "connector" | "connectors" => &["connector"],
        "project" | "cwd" => &["project"],
        "crew" | "members" => &["crew"],
        "machine" | "machines" => &["machine"],
        "channel" | "to" => &["channel"],
        "task" | "tasks" => &["task"],
        "workflow" => &["workflow"],
        _ => &[],
    }
}

fn names_in(v: &Value, key: &str, out: &mut Vec<(String, String)>) {
    match v {
        Value::String(s) => {
            for k in kinds_named_by(key) {
                out.push(((*k).to_owned(), s.clone()));
            }
        }
        Value::Array(a) => a.iter().for_each(|x| names_in(x, key, out)),
        Value::Object(m) => {
            for (k, x) in m {
                names_in(x, k, out);
                if kinds_named_by(key) == ["crew"] || key == "members" {
                    out.push(("crew".into(), k.clone()));
                }
            }
        }
        _ => {}
    }
}

/// `addresses` and everything they reference, transitively (`--with-deps`).
pub fn with_deps(all: &[Resource], addresses: &[String]) -> Vec<Resource> {
    let mut want: Vec<(String, String)> =
        addresses.iter().filter_map(|a| a.split_once('.').map(|(k, n)| (k.to_owned(), n.to_owned()))).collect();
    let mut i = 0;
    while i < want.len() {
        let (k, n) = want[i].clone();
        if let Some(r) = all.iter().find(|r| r.kind == k && r.name == n) {
            let mut refs = Vec::new();
            names_in(&r.spec, "", &mut refs);
            for d in refs {
                if all.iter().any(|r| r.kind == d.0 && r.name == d.1) && !want.contains(&d) {
                    want.push(d);
                }
            }
        }
        i += 1;
    }
    all.iter().filter(|r| want.iter().any(|(k, n)| *k == r.kind && *n == r.name)).cloned().collect()
}

/// `wisp export … -o <folder>`: one file per kind (`agents.wisp.yml`), or one file with `--single-file`.
pub fn write_folder(list: &[Resource], ks: &[KindInfo], out: &Path, single: bool) -> Result<Vec<String>> {
    std::fs::create_dir_all(out).map_err(|e| CliError::said(format!("{}: {e}", out.display())))?;
    let mut written = Vec::new();
    if single {
        std::fs::write(out.join("wisp.yml"), export::write(list, ks, Format::Yaml)).map_err(|e| CliError::said(e.to_string()))?;
        return Ok(vec!["wisp.yml".into()]);
    }
    for k in ks {
        let mine: Vec<Resource> = list.iter().filter(|r| k.named(&r.kind)).cloned().collect();
        if mine.is_empty() {
            continue;
        }
        let name = format!("{}.wisp.yml", k.section);
        std::fs::write(out.join(&name), export::write(&mine, ks, Format::Yaml)).map_err(|e| CliError::said(e.to_string()))?;
        written.push(name);
    }
    Ok(written)
}

/// `wisp import <kind>.<name>`: what the app made, written into the folder's file for its kind.
pub async fn import_address(c: &Client, ks: &[KindInfo], dir: &Path, address: &str) -> Result<i32> {
    let (kind, name) = address.split_once('.').ok_or_else(|| CliError::said("wisp import <kind>.<name>"))?;
    let k = ks.iter().find(|k| k.named(kind)).ok_or_else(|| CliError::said(format!("no kind {kind}")))?;
    let list: Vec<Resource> = serde_json::from_value(c.cmd("resources.export", json!({ "kinds": [k.kind] })).await?)
        .map_err(|e| CliError::said(e.to_string()))?;
    let r = list.into_iter().find(|r| r.name == name).ok_or_else(|| CliError::said(format!("wisp has no {kind} named {name}")))?;
    // declared by its address, of this kind: a text search refused `agent.rev` for a file declaring `agent.reviewer`
    // (QA 2026-11-30)
    let declared = config(&Opts::default(), ks, dir).is_ok_and(|cfg| stored_name(&cfg, address).is_some());
    if declared {
        return Err(CliError::said(format!("{address} is in the files already")));
    }
    let file = dir.join(format!("{}.wisp.yml", k.section));
    let text = export::write(std::slice::from_ref(&r), ks, Format::Yaml);
    let body = if file.is_file() {
        let had = std::fs::read_to_string(&file).unwrap_or_default();
        format!("{had}\n---\n{text}")
    } else {
        text
    };
    std::fs::write(&file, body).map_err(|e| CliError::said(e.to_string()))?;
    say(&format!("  {} {address} → {}", paint(&crate::cli::style(), GREEN, "✓"), file.display()));
    Ok(0)
}

/// `wisp workspace [list|show|select <name>|new <name>]`.
pub fn workspace_cmd(dir: &Path, words: &[String]) -> Result<i32> {
    let st = crate::cli::style();
    let now = workspace(dir);
    let ws_dir = dir.join("workspaces");
    // what was typed wrong is a usage error (exit 2), and a word too many is said, never dropped (`workspace select zz
    // extra` selected zz; QA 2026-11-30)
    let room = if matches!(words.first().map(String::as_str), Some("select" | "new")) { 2 } else { 1 };
    if words.len() > room {
        return Err(CliError::Usage(format!(
            "wisp workspace takes {}: not {}",
            if room == 2 { "a verb and a name" } else { "one verb" },
            words[room..].join(" ")
        )));
    }
    match words.first().map(String::as_str) {
        None | Some("show") => say(&now),
        Some("list") => {
            let mut names: BTreeSet<String> = std::fs::read_dir(&ws_dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".vars.yml")).map(str::to_owned))
                .collect();
            names.insert("default".into());
            for n in names {
                say(&format!("{} {n}", if n == now { "*" } else { " " }));
            }
        }
        Some(verb @ ("select" | "new")) => {
            let name = words
                .get(1)
                // never a flag's shape (`new -x` made `-x.vars.yml`)
                .filter(|n| !n.is_empty() && !n.starts_with('-') && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                .ok_or_else(|| CliError::Usage(format!("wisp workspace {verb} <name>")))?;
            // one name in another case is that workspace's file on a case-blind disk (macOS): `new Dev` beside `dev` read
            // dev's variables as Dev (QA 2026-11-30)
            let other = std::fs::read_dir(&ws_dir).into_iter().flatten().flatten().find_map(|e| {
                e.file_name()
                    .to_str()
                    .and_then(|f| f.strip_suffix(".vars.yml"))
                    .filter(|f| *f != name && f.eq_ignore_ascii_case(name))
                    .map(str::to_owned)
            });
            if let Some(o) = other {
                return Err(CliError::Usage(format!("{name} is workspace {o}, spelled another way: wisp workspace {verb} {o}")));
            }
            let file = ws_dir.join(format!("{name}.vars.yml"));
            if verb == "new" {
                std::fs::create_dir_all(&ws_dir).map_err(|e| CliError::said(e.to_string()))?;
                if !file.exists() {
                    std::fs::write(&file, format!("# variables for the {name} workspace\n")).map_err(|e| CliError::said(e.to_string()))?;
                }
            } else if name != "default" && !file.exists() {
                return Err(CliError::said(format!("no workspace {name}: wisp workspace new {name}")));
            }
            std::fs::write(dir.join(".workspace"), format!("{name}\n")).map_err(|e| CliError::said(e.to_string()))?;
            say(&format!("  {} workspace {name}", paint(&st, YELLOW, "→")));
        }
        Some(other) => return Err(CliError::Usage(format!("wisp workspace list|show|select|new, not {other}"))),
    }
    Ok(0)
}

/// The AGENTS.md section `wisp init` adds (ADR-0033), once.
pub const AGENTS_NOTE: &str = "\n## wisp: the tasks behind this code\n\nBefore changing a file, read the tasks that shaped it: `wisp tasks --touching <path>` (or `wisp blame <file>:<line>`), or the files in `.wisp/tasks/`. They hold what was asked, the agent's report and its transcript.\n";

/// `wisp init`: `.wisp/` with its `wisp.yml` (history tracked: `ask`), the AGENTS.md note (and CLAUDE.md's
/// when there is one), and the modules fetched and locked.
pub fn init(cwd: &Path, o: &Opts) -> Result<i32> {
    init_with(cwd, o, &ask_in_terminal)
}

/// A yes/no question in the terminal; None: there's no terminal to ask in.
fn ask_in_terminal(q: &str) -> Option<bool> {
    use std::io::{BufRead as _, IsTerminal as _, Write as _};
    if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        return None;
    }
    eprint!("  {q} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok()?;
    Some(matches!(line.trim().to_lowercase().as_str(), "y" | "yes"))
}

/// Whether `dir` is somewhere `.wisp/` belongs: in a git work tree (a `.git` here or above), or wisp's already.
fn a_project(dir: &Path) -> bool {
    // a `.git`, a `.wisp/` or a `*.wisp.yml` here or above
    dir.ancestors().any(|d| d.join(".git").exists() || folder(&Opts::default(), d).is_some())
}

/// `wisp init` with its question (`ask`: None when there's no terminal). QA round 12 #4: in a folder that's no git
/// repo or project (/tmp), it asks first, or refuses with `--here` to do it anyway; the note goes beside `.wisp/`.
pub fn init_with(cwd: &Path, o: &Opts, ask: &dyn Fn(&str) -> Option<bool>) -> Result<i32> {
    let st = crate::cli::style();
    let here_hint = "--here makes .wisp/ in a folder that isn't a git repo or a project";
    if let Some(bad) = o.words.iter().find(|w| w.starts_with('-')) {
        eprintln!("  ✗ wisp init doesn't take {bad} ({here_hint})");
        return Ok(crate::cli::USAGE_EXIT);
    }
    // its one word is how history is tracked (`wisp init foo` wrote `track: foo`)
    if let Some(bad) = o.words.first().filter(|w| !matches!(w.as_str(), "auto" | "ask" | "manual")) {
        eprintln!(
            "  ✗ wisp init {bad}: history is tracked auto, ask or manual   (a task that says this: {} -- init {bad})",
            crate::words::hint_head()
        );
        return Ok(crate::cli::USAGE_EXIT);
    }
    // where it goes: `-f <dir>`'s folder, else here
    let target = o.files.first().map_or_else(|| cwd.to_owned(), |f| cwd.join(f));
    if !o.here && !a_project(&target) {
        let q = format!("{} isn't a git repo or a project. Make .wisp/ here anyway?", target.display());
        match ask(&q) {
            Some(true) => {}
            Some(false) => {
                say("  nothing made");
                return Ok(1);
            }
            None => {
                eprintln!(
                    "  ✗ {} isn't a git repo or a project: run wisp init in one, or wisp init --here to make .wisp/ here anyway",
                    target.display()
                );
                return Ok(crate::cli::USAGE_EXIT);
            }
        }
    }
    let dir = folder(o, cwd).unwrap_or_else(|| cwd.join(".wisp"));
    std::fs::create_dir_all(dir.join("tasks")).map_err(|e| CliError::said(e.to_string()))?;
    let main = dir.join("wisp.yml");
    if !main.exists() {
        let track = o.words.first().map_or("ask", String::as_str);
        std::fs::write(&main, format!("wisp: 1\n# what the repo keeps of the agent work that built it (ADR-0033): auto | ask | manual\nhistory: {{ track: {track} }}\n")).map_err(|e| CliError::said(e.to_string()))?;
        say(&format!("  {} {}", paint(&st, GREEN, "+"), main.display()));
    }
    let readme = dir.join("README.md");
    if !readme.exists() {
        let _ = std::fs::write(
            &readme,
            "# .wisp\n\nThis repo's agent setup and history (wisp, ADR-0033/0034):\n\n- `*.wisp.yml`: the formula (agents, crew, workflows, rules).\n- `tasks/`: one file per task that built this code (`<id>.task.yml`, `<id>.report.md`), and `history/<id>.jsonl.zst`, its transcript, scrubbed.\n- `lock.yml`: the modules' pinned versions.\n\n`wisp log`, `wisp blame <file>:<line>`, `wisp tasks --touching <path>`, `wisp resume <id>`.\n",
        );
    }
    // beside `.wisp/`, or the folder that holds the formula itself (`app.wisp.yml`): never a parent's AGENTS.md
    let root = if dir.file_name().is_some_and(|n| n == ".wisp") { dir.parent().unwrap_or(cwd) } else { dir.as_path() };
    for name in ["AGENTS.md", "CLAUDE.md"] {
        let p = root.join(name);
        if name == "CLAUDE.md" && !p.exists() {
            continue;
        }
        let had = std::fs::read_to_string(&p).unwrap_or_default();
        if !had.contains("## wisp: the tasks behind this code") && (name != "CLAUDE.md" || !had.contains("@AGENTS.md")) {
            std::fs::write(&p, format!("{had}{AGENTS_NOTE}")).map_err(|e| CliError::said(e.to_string()))?;
            say(&format!("  {} {} (the note on reading the tasks behind the code)", paint(&st, GREEN, "~"), p.display()));
        }
    }
    for m in init_modules(&dir, o.upgrade)? {
        say(&format!("  {} module {m}", paint(&st, GREEN, "✓")));
    }
    say(&format!("  {} {} is ready", paint(&st, GREEN, "✓"), dir.display()));
    Ok(0)
}

/// `wisp fmt [--check]`.
pub fn fmt_cmd(o: &Opts, cwd: &Path) -> Result<i32> {
    let dir = folder(o, cwd).ok_or_else(|| CliError::said("no .wisp/ or *.wisp.yml here"))?;
    let changed = fmt(&dir, o.check)?;
    for f in &changed {
        say(&format!("  {} {f}", if o.check { "would format" } else { "formatted" }));
    }
    Ok(i32::from(o.check && !changed.is_empty()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wisp-init-{name}-{}", crate::services::hex(&rand::random::<[u8; 6]>())));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Workflows QA round 24: `.wisp/workflows/sub.yml` (a formula by its first line) was skipped without a word.
    #[test]
    fn a_formula_not_named_one_is_said_with_the_name_it_needs() {
        let d = scratch("unread");
        std::fs::create_dir_all(d.join("workflows")).unwrap();
        std::fs::write(d.join("workflows/sub.yml"), "# mine\nwisp: 1\nworkflows: {}\n").unwrap();
        std::fs::write(d.join("lock.yml"), "wisp: 1\n").unwrap();
        std::fs::write(d.join("notes.yml"), "a: 1\n").unwrap();
        std::fs::write(d.join("ok.wisp.yml"), "wisp: 1\n").unwrap();
        assert_eq!(unread_formula(&d.join("workflows/sub.yml"), "sub.yml").as_deref(), Some("sub.wisp.yml"));
        assert_eq!(unread_formula(&d.join("lock.yml"), "lock.yml"), None, "the lock file");
        assert_eq!(unread_formula(&d.join("notes.yml"), "notes.yml"), None, "not a formula");
        assert_eq!(files_in(&d).into_iter().map(|(n, _)| n).collect::<Vec<_>>(), ["ok.wisp.yml"]);
        std::fs::remove_dir_all(d).ok();
    }

    fn opts(words: &[&str], here: bool) -> Opts {
        Opts { words: words.iter().map(|w| (*w).to_owned()).collect(), here, ..Opts::default() }
    }

    /// QA round 12 #4: `wisp init --force` in /tmp made /tmp/.wisp and edited /tmp/AGENTS.md without a word. A folder
    /// that's no git repo and no project: asked first in a terminal, refused elsewhere (with `--here` to do it anyway);
    /// a flag it doesn't take is refused; and the AGENTS.md note goes beside `.wisp/`, never into a parent's.
    #[test]
    fn init_asks_before_making_wisp_in_a_folder_that_is_no_project_and_never_writes_a_parent_s_agents_md() {
        let no_term = |_: &str| None;
        // no repo, no project, no terminal: refused, nothing written
        let d = scratch("plain");
        assert_eq!(init_with(&d, &opts(&[], false), &no_term).unwrap(), 2);
        assert!(!d.join(".wisp").exists() && !d.join("AGENTS.md").exists());
        // its word is how history is tracked: anything else is refused (`wisp init foo` wrote `track: foo`)
        assert_eq!(init_with(&d, &opts(&["foo"], true), &no_term).unwrap(), 2);
        assert!(!d.join(".wisp").exists());
        // `--force` isn't how: refused with what is
        assert_eq!(init_with(&d, &opts(&["--force"], false), &no_term).unwrap(), 2);
        assert!(!d.join(".wisp").exists());
        // asked in a terminal: no is no; yes makes it
        assert_eq!(init_with(&d, &opts(&[], false), &|_| Some(false)).unwrap(), 1);
        assert!(!d.join(".wisp").exists());
        let asked = std::cell::RefCell::new(String::new());
        let yes = |q: &str| {
            q.clone_into(&mut asked.borrow_mut());
            Some(true)
        };
        assert_eq!(init_with(&d, &opts(&[], false), &yes).unwrap(), 0);
        assert!(asked.borrow().contains("isn't a git repo or a project"), "{}", asked.borrow());
        assert!(d.join(".wisp/wisp.yml").is_file() && d.join("AGENTS.md").is_file());
        // `--here`: made without asking
        let h = scratch("here");
        assert_eq!(init_with(&h, &opts(&[], true), &no_term).unwrap(), 0);
        assert!(h.join(".wisp/wisp.yml").is_file());
        // a sub-folder of a wisp project with no git repo: no question, and no second .wisp/ asked for
        let w = scratch("wproj");
        std::fs::create_dir_all(w.join(".wisp")).unwrap();
        std::fs::create_dir_all(w.join("web")).unwrap();
        assert!(a_project(&w.join("web")));
        // `auto --force`: refused whatever comes first
        assert_eq!(init_with(&d, &opts(&["auto", "--force"], false), &no_term).unwrap(), 2);
        // in a git repo (its sub-folder too): no question
        let r = scratch("repo");
        std::fs::create_dir_all(r.join(".git")).unwrap();
        std::fs::create_dir_all(r.join("web")).unwrap();
        assert_eq!(init_with(&r.join("web"), &opts(&[], false), &no_term).unwrap(), 0);
        // the formula beside the files (`x.wisp.yml` here): the note goes here, the parent's AGENTS.md is left alone
        let parent = scratch("parent");
        std::fs::write(parent.join("AGENTS.md"), "# parent\n").unwrap();
        let child = parent.join("svc");
        std::fs::create_dir_all(&child).unwrap();
        std::fs::write(child.join("app.wisp.yml"), "wisp: 1\n").unwrap();
        assert_eq!(init_with(&child, &opts(&[], false), &no_term).unwrap(), 0);
        assert_eq!(std::fs::read_to_string(parent.join("AGENTS.md")).unwrap(), "# parent\n");
        assert!(std::fs::read_to_string(child.join("AGENTS.md")).unwrap().contains("## wisp: the tasks behind this code"));
        for x in [d, h, r, parent] {
            let _ = std::fs::remove_dir_all(x);
        }
    }

    #[test]
    fn mv_renames_the_declaration_and_its_references_only() {
        let t = "agents:\n  - name: reviewer\n    model: x\ncrew:\n  ada: { agent: \"${agent.reviewer}\", model: \"${agent.reviewer.model}\", other: \"${agent.reviewers}\" }\n";
        let out = rename_text(t, "agent.reviewer", "agent.critic", Some(2));
        assert!(
            out.contains("- name: critic")
                && out.contains("${agent.critic}")
                && out.contains("${agent.critic.model}")
                && out.contains("${agent.reviewers}"),
            "{out}"
        );
        // AAC-2: a bare name in a field that names agents is the agent too; the word anywhere else isn't
        let t = "agents:\n  - name: builder\n    skills: [builder, tidy]\nworkflows:\n  ship:\n    steps:\n      - agent: builder\n      - { agent: \"builder\", skill: builder }\n    lead: builder # the one\n    reviewers:\n      judges:\n      - builder\n      - builders\n    prompt: |\n      agent: builder\n      ask builder\n    note: builder\ntasks:\n  - name: t\n    agent: builder\n    skill: builder\n    prompt: \"let builder do it\"\ncrew: { ada: { agent: builder, skills: [builder] } }\n";
        let mut out = rename_text(t, "agent.builder", "agent.maker", Some(2));
        out = rename_bare(&out, "agent.builder", "agent.maker");
        assert_eq!(
            out,
            "agents:\n  - name: maker\n    skills: [builder, tidy]\nworkflows:\n  ship:\n    steps:\n      - agent: maker\n      - { agent: \"maker\", skill: builder }\n    lead: maker # the one\n    reviewers:\n      judges:\n      - maker\n      - builders\n    prompt: |\n      agent: builder\n      ask builder\n    note: builder\ntasks:\n  - name: t\n    agent: maker\n    skill: builder\n    prompt: \"let builder do it\"\ncrew: { ada: { agent: maker, skills: [builder] } }\n"
        );
        // and a skill renamed: its list items, never an agent field
        let s = rename_bare("agents:\n  - name: a\n    skills:\n    - tidy\n    - lint\n    agent: tidy\n", "skill.tidy", "skill.neat");
        assert_eq!(s, "agents:\n  - name: a\n    skills:\n    - neat\n    - lint\n    agent: tidy\n");
    }

    #[test]
    fn deps_follow_the_names_a_spec_holds() {
        let r = |k: &str, n: &str, s: Value| Resource::new(k, n, s);
        let all = vec![
            r("crew", "ada", json!({ "agent": "reviewer" })),
            r("agent", "reviewer", json!({ "skills": ["tidy"], "harness": "codex" })),
            r("skill", "tidy", json!({})),
            r("agent", "other", json!({})),
        ];
        let got: Vec<String> = with_deps(&all, &["crew.ada".into()]).iter().map(|r| format!("{}.{}", r.kind, r.name)).collect();
        assert_eq!(got, ["crew.ada", "agent.reviewer", "skill.tidy"]);
    }

    #[test]
    fn a_missing_variable_is_asked_in_a_tty() {
        let files = vec![(
            "a.wisp.yml".to_owned(),
            "variables:\n  model: { type: string, description: the reviewer's model }\n  n: { type: number, default: 2 }\n".to_owned(),
        )];
        let mut have = Map::new();
        let mut asked = Vec::new();
        ask_missing(&module::declared(&files), &mut have, &mut |q| {
            asked.push(q.to_owned());
            Some("opus".into())
        })
        .unwrap();
        assert_eq!(asked, ["  var.model [string] (the reviewer's model): "], "only the one with no value or default");
        assert_eq!(have["model"], json!("opus"));
    }

    #[test]
    fn a_typed_answer_is_checked() {
        let files = vec![("a.wisp.yml".to_owned(), "variables: { n: { type: number } }".to_owned())];
        let e = ask_missing(&module::declared(&files), &mut Map::new(), &mut |_| Some("lots".into())).unwrap_err();
        assert!(e.to_string().contains("a number"), "{e}");
    }

    #[test]
    fn sources_and_fmt() {
        assert_eq!(split_source("git::https://github.com/acme/mods.git//review-team?ref=v1.2"), ("review-team".into(), "v1.2".into()));
        assert_eq!(split_source("github.com/acme/mods//team"), ("team".into(), String::new()));
        assert!(remote("github.com/acme/x") && !remote("./mods/team"));
        assert_eq!(fmt_text("a:\t1  \n\n\n"), "a:  1\n");
        // a block scalar's text as written: a Makefile's tab, Markdown's trailing double space (QA 2026-11-30)
        let mk = "skills:\n  - name: mk\n    body: |\n      all:\n      \techo hi  \n    model: m\t\n";
        assert_eq!(fmt_text(mk), "skills:\n  - name: mk\n    body: |\n      all:\n      \techo hi  \n    model: m\n");
    }

    /// ADR-0130: an unlisted module share is `grid://ada/team#<cap>`; pinning it in lock.yml put `?ref=` after the cap,
    /// and dropping the cap made it 404. The cap stays, last; the ref is its own, else the pinned one.
    #[test]
    fn a_grid_module_keeps_its_cap_when_pinned() {
        assert_eq!(grid_link("grid://ada/team#abc", Some(3)), "grid://ada/team?ref=v3#abc");
        assert_eq!(grid_link("grid://ada/team#abc", None), "grid://ada/team#abc");
        assert_eq!(grid_link("grid://ada/team?ref=v1#abc", Some(3)), "grid://ada/team?ref=v1#abc");
        assert_eq!(grid_link("grid://ada/team#abc?ref=v1", Some(3)), "grid://ada/team?ref=v1#abc");
        assert_eq!(grid_link("grid://ada/team", Some(2)), "grid://ada/team?ref=v2");
        assert_eq!(grid_link("grid://ada/team?ref=v1", None), "grid://ada/team?ref=v1");
    }
}
