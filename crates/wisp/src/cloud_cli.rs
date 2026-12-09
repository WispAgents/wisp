//! wisp and a wisp Grid from the terminal (ADR-0010, 0038, 0041), over wisp.grid-client's commands:
//!
//! - `wisp cloud signin [grid]` (the device flow: a code to approve in the browser; another grid or account is added
//!   next to the others and becomes current), `status`, `signout` (the current account), and `accounts`,
//!   `switch <account>`, `remove <account>` (ADR-0061; an account is `handle`, `handle@host` or its key);
//! - `wisp computer on [--grid <grid>]|off|status`: this computer on the grid, reachable from your other wisps; `on`
//!   signs in first when it needs to (to that grid, the way the Grid's Add a computer prints it);
//! - `wisp share <kind>.<name> --to cloud`: a setup (with what it references) to wisp Cloud, previewed;
//!   `wisp share <task> --to cloud` is `share_cli`'s, through `share.send`;
//! - `wisp shares [--revoke <id>] [--updates]`: what you've shared (access, views, imports, versions), and
//!   what you imported that has an update;
//! - `wisp open <link>`: a share link (`…/s/<id>`, `grid://<handle>/<name>[#<cap>]`, `wisp://open/<id>`): a setup's
//!   plan, then apply it (`--yes`); a task goes to `wisp open`'s choices.
use std::fmt::Write as _;
use std::io::IsTerminal as _;
use std::path::Path;

use serde_json::{Value, json};
use wisp_cli_core::term::{BOLD, DIM, GREEN, RED, YELLOW, paint};
use wisp_resources_api::{Plan, Resource};

use crate::client::{CliError, Client, Result};
use crate::code::Opts;
use crate::scripted::say;

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn tty() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

/// `7d`, `12h`, `30m` → ms.
pub fn duration_ms(d: &str) -> Option<i64> {
    let (n, unit) = d.split_at(d.len().checked_sub(1)?);
    let n: i64 = n.parse().ok()?;
    Some(
        n * match unit {
            "d" => 86_400_000,
            "h" => 3_600_000,
            "m" => 60_000,
            _ => return None,
        },
    )
}

/// `anyone`, `people:ada,bo`, `teams:acme`, `password` (with `--password`).
pub fn access_of(a: &str, password: Option<&str>) -> std::result::Result<Value, String> {
    let (kind, list) = a.split_once(':').unwrap_or((a, ""));
    let names: Vec<&str> = list.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
    match kind {
        "anyone" => Ok(json!({ "kind": "anyone" })),
        "people" if !names.is_empty() => Ok(json!({ "kind": "people", "people": names })),
        "teams" if !names.is_empty() => Ok(json!({ "kind": "teams", "teams": names })),
        "password" => password
            .filter(|p| !p.is_empty())
            .map(|p| json!({ "kind": "password", "password": p }))
            .ok_or_else(|| "--access password needs --password <it>".to_owned()),
        _ => Err(format!("--access {a}: anyone, people:<handles>, teams:<teams> or password")),
    }
}

/// The access, expiry and gallery flags as `share.send`'s fields.
pub fn send_args(o: &Opts) -> Result<Value> {
    let mut v = json!({ "to": "wisp-cloud" });
    if let Some(a) = &o.access {
        v["access"] = access_of(a, o.password.as_deref()).map_err(CliError::usage)?;
    }
    if let Some(e) = &o.expires {
        let ms = duration_ms(e).ok_or_else(|| CliError::usage(format!("--expires {e}: like 7d, 12h or 30m")))?;
        v["expiresAt"] = json!(now_ms() + ms);
    }
    if o.publish {
        v["publish"] = json!(true);
    }
    Ok(v)
}

/// Whether wisp Cloud takes shares now; says how to sign in (or share to a file) when it doesn't.
pub async fn ready(c: &Client) -> Result<bool> {
    let d = c.cmd("share.destinations", json!({})).await?;
    let cloud = d.as_array().into_iter().flatten().find(|x| s(x, "id") == "wisp-cloud");
    match cloud {
        Some(x) if x["ready"] == json!(true) => Ok(true),
        Some(x) => {
            eprintln!("  ✗ {}", s(x, "why"));
            Ok(false)
        }
        None => {
            eprintln!("  ✗ wisp Cloud isn't in this build (wisp.grid-client); share to a file: --to file");
            Ok(false)
        }
    }
}

pub fn said_shared(v: &Value) {
    let st = crate::cli::style();
    let access = v.pointer("/access/kind").and_then(Value::as_str).unwrap_or("anyone");
    say(&format!(
        "  {} {}  {}",
        paint(&st, GREEN, "✓"),
        s(v, "url"),
        paint(&st, DIM, &format!("v{} · {access} · {}", v["version"], s(v, "source")))
    ));
}

/// The device flow (`wisp cloud signin [grid]`): the link and code to check, then waits for the browser's answer.
/// 0 signed in, 1 refused or expired (said why).
async fn signin(c: &Client, grid: Option<&str>) -> Result<i32> {
    let st = crate::cli::style();
    let mut args = json!({});
    if let Some(g) = grid {
        args["grid"] = json!(g);
    }
    let f = c.cmd("grid-client.signin", args).await?;
    say(&format!("  Open {}\n  and check the code: {}", paint(&st, BOLD, s(&f, "verifyUrl")), paint(&st, BOLD, s(&f, "userCode"))));
    if tty() {
        crate::serve::open_url(s(&f, "verifyUrl"));
    }
    let id = s(&f, "id").to_owned();
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        let f = c.cmd("grid-client.signinStatus", json!({ "id": id })).await?;
        match s(&f, "state") {
            "waiting" => {}
            "done" => {
                say(&format!("  {} signed in to {} as {}", paint(&st, GREEN, "✓"), s(&f, "grid"), s(&f, "handle")));
                return Ok(0);
            }
            _ => {
                eprintln!("  ✗ {}", s(&f, "error"));
                return Ok(1);
            }
        }
    }
}

/// `wisp computer on [--grid <grid>]` (what the Grid's Add a computer prints, QA round 9 #1; v1 did the same): this wisp
/// signed in there first. Already its current account: nothing to do; signed in there too: that account becomes the
/// current one; else the device flow (no `--grid`: only when signed in nowhere, to wisp Cloud). Some(exit) when it
/// couldn't.
async fn onto_grid(c: &Client, grid: Option<&str>) -> Result<Option<i32>> {
    let st = crate::cli::style();
    let status = c.cmd("grid-client.status", json!({})).await?;
    let signed_in = status["signedIn"] == json!(true);
    if let Some(grid) = grid {
        let want = grid_host(grid);
        if signed_in && grid_host(s(&status, "grid")) == want {
            return Ok(None);
        }
        let all = c.cmd("grid-client.accounts", json!({})).await?;
        if let Some(a) = all.as_array().into_iter().flatten().find(|a| grid_host(s(a, "grid")) == want) {
            let v = c.cmd("grid-client.accountSwitch", json!({ "key": s(a, "key") })).await?;
            say(&format!("  {} now {}@{}", paint(&st, GREEN, "✓"), s(&v, "handle"), host_of(s(&v, "grid"))));
            return Ok(None);
        }
    } else if signed_in {
        return Ok(None);
    }
    let code = signin(c, grid).await?;
    if code != 0 {
        return Ok(Some(code));
    }
    // signed in beside another account (it stays current, setup audit F16): `--grid` named this one, so it's the one
    if let Some(grid) = grid {
        let want = grid_host(grid);
        let all = c.cmd("grid-client.accounts", json!({})).await?;
        if let Some(a) = all.as_array().into_iter().flatten().find(|a| grid_host(s(a, "grid")) == want && a["current"] != json!(true)) {
            c.cmd("grid-client.accountSwitch", json!({ "key": s(a, "key") })).await?;
        }
    }
    Ok(None)
}

/// `wisp cloud signin|status|signout|accounts|switch|remove`.
pub async fn cloud(c: &Client, o: &Opts) -> Result<i32> {
    let st = crate::cli::style();
    // these take nothing after them: `wisp cloud signout alice` signed out the current account, whichever (QA round 42)
    if let (Some(verb @ ("signout" | "logout" | "status" | "accounts")), Some(extra)) =
        (o.words.first().map(String::as_str), o.words.get(1))
    {
        let one = if matches!(verb, "signout" | "logout") { " (one account: wisp cloud remove <handle>)" } else { "" };
        return Err(CliError::usage(format!("wisp cloud {verb} takes nothing, not {extra}{one}")));
    }
    match o.words.first().map(String::as_str) {
        Some("signin" | "login") => signin(c, o.words.get(1).map(String::as_str)).await,
        Some("signout" | "logout") => {
            c.cmd("grid-client.signout", json!({})).await?;
            say(&format!("  {} signed out", paint(&st, GREEN, "✓")));
            Ok(0)
        }
        Some("status") | None => {
            let v = c.cmd("grid-client.status", json!({})).await?;
            if o.json {
                say(&v.to_string());
            } else if v["signedIn"] == json!(true) {
                say(&format!("  signed in to {} as {}", s(&v, "grid"), s(&v, "handle")));
                say(&format!("  this computer: {}", computer_line(&v["computer"])));
            } else {
                say("  not signed in (wisp cloud signin)");
            }
            Ok(0)
        }
        Some("accounts") => {
            let v = c.cmd("grid-client.accounts", json!({})).await?;
            if o.json {
                say(&v.to_string());
            } else if v.as_array().is_none_or(Vec::is_empty) {
                say("  not signed in (wisp cloud signin)");
            } else {
                for a in v.as_array().into_iter().flatten() {
                    let mark = if a["current"] == json!(true) { paint(&st, GREEN, "●") } else { " ".to_owned() };
                    say(&format!("  {mark} {}@{}", s(a, "handle"), host_of(s(a, "grid"))));
                }
            }
            Ok(0)
        }
        Some(verb @ ("switch" | "remove" | "rm")) => {
            let Some(want) = o.words.get(1) else { return Err(CliError::usage(format!("wisp cloud {verb} <handle | handle@host>"))) };
            let all = c.cmd("grid-client.accounts", json!({})).await?;
            let key = pick_account(all.as_array().map_or(&[][..], Vec::as_slice), want).map_err(CliError::said)?;
            let cmd = if verb == "switch" { "grid-client.accountSwitch" } else { "grid-client.accountRemove" };
            let v = c.cmd(cmd, json!({ "key": key })).await?;
            if verb == "switch" {
                say(&format!("  {} now {}@{}", paint(&st, GREEN, "✓"), s(&v, "handle"), host_of(s(&v, "grid"))));
            } else {
                say(&format!("  {} signed out of {want}", paint(&st, GREEN, "✓")));
            }
            Ok(0)
        }
        Some("users") => crate::hub_sso_cli::users(c, o).await,
        Some("audit") => crate::hub_sso_cli::audit(c, "", o.words.get(1..).unwrap_or_default(), o).await,
        Some(other) => {
            Err(CliError::usage(format!("wisp cloud {other}: signin, status, accounts, switch, remove, signout, users or audit")))
        }
    }
}

fn host_of(url: &str) -> &str {
    url.split_once("://").map_or(url, |(_, h)| h)
}

/// A grid's host as typed or stored (`https://Grid.trywisp.dev/home` → `grid.trywisp.dev`), to compare two.
pub(crate) fn grid_host(url: &str) -> String {
    host_of(url.trim()).split('/').next().unwrap_or_default().to_lowercase()
}

/// The account `want` names (its key, `handle@host`, or a handle signed in to on one grid only) → its key.
pub fn pick_account(all: &[Value], want: &str) -> std::result::Result<String, String> {
    let (handle, host) = want.split_once('@').map_or((want, None), |(h, g)| (h, Some(g)));
    let hits: Vec<&Value> = all
        .iter()
        .filter(|a| s(a, "key") == want || (s(a, "handle") == handle && host.is_none_or(|g| host_of(s(a, "grid")) == g)))
        .collect();
    match hits.as_slice() {
        [one] => Ok(s(one, "key").to_owned()),
        [] => Err(format!("not signed in as {want} here (wisp cloud accounts)")),
        _ => Err(format!("{want} is signed in on several grids: say which, like {handle}@{}", host_of(s(hits[0], "grid")))),
    }
}

fn computer_line(c: &Value) -> String {
    let state = s(c, "state");
    if c["on"] != json!(true) && state == "gone" {
        // removed on the Grid's Home: `on` adds it anew (QA round 9 #1)
        return "off · removed from the grid: wisp computer on adds it again".to_owned();
    }
    let mut line = if c["on"] == json!(true) { format!("on, {state}") } else { "off".to_owned() };
    if !s(c, "url").is_empty() {
        let _ = write!(line, " · {}", s(c, "url"));
    }
    if !s(c, "error").is_empty() {
        let _ = write!(line, " · {}", s(c, "error"));
    }
    line
}

/// grid-client said this wisp's sign-in is missing or ended (its refusal's reason, `sign_in`).
fn needs_signin(e: &CliError) -> bool {
    matches!(e, CliError::Http { body, .. } if body.pointer("/error/reason") == Some(&json!("sign_in")))
}

/// `wisp computer on [--grid <grid>]|off|status`.
pub async fn computer(c: &Client, o: &Opts) -> Result<i32> {
    let st = crate::cli::style();
    let verb = o.words.first().map(String::as_str);
    if let Some(g) = o.grid.as_ref().filter(|_| verb != Some("on")) {
        eprintln!("  ✗ --grid goes with wisp computer on: wisp computer on --grid {g}");
        return Ok(crate::cli::USAGE_EXIT);
    }
    if verb == Some("on")
        && let Some(code) = onto_grid(c, o.grid.as_deref()).await?
    {
        return Ok(code);
    }
    let v = match verb {
        Some("on") => match c.cmd("grid-client.computer", json!({ "on": true })).await {
            // signed in, but its sign-in is gone (revoked on the grid, its token lost): sign in again, then on
            Err(e) if needs_signin(&e) => {
                if signin(c, o.grid.as_deref()).await? != 0 {
                    return Ok(1);
                }
                c.cmd("grid-client.computer", json!({ "on": true })).await?
            }
            v => v?,
        },
        Some("off") => c.cmd("grid-client.computer", json!({ "on": false })).await?,
        _ => c.cmd("grid-client.status", json!({})).await?["computer"].clone(),
    };
    // on: how the grid answered the dial (online, or why not), not that it's still connecting (QA round 10 #3)
    let v = if verb == Some("on") { dialed(c, v).await? } else { v };
    if o.json {
        say(&v.to_string());
    } else {
        say(&format!("  {} this computer: {}", paint(&st, GREEN, "◌"), computer_line(&v)));
    }
    Ok(0)
}

/// This computer's state once its dial has answered: polled while it's connecting, up to 10 s (then as it is).
async fn dialed(c: &Client, mut v: Value) -> Result<Value> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while s(&v, "state") == "connecting" && std::time::Instant::now() < until {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        v = c.cmd("grid-client.status", json!({})).await?["computer"].clone();
    }
    Ok(v)
}

/// `wisp shares`.
/// `wisp sandbox new [name…] | ls | rm <id>`: a box of its own on the grid for one task, kept as a machine
/// (`wisp run --on "Sandbox …" …` runs there).
pub async fn sandbox(c: &Client, o: &Opts) -> Result<i32> {
    let st = crate::cli::style();
    let verb = o.words.first().map_or("ls", String::as_str);
    let rest = o.words.get(1..).unwrap_or_default().join(" ");
    match verb {
        "dest" | "destinations" => return crate::sandbox_dest_cli::run(c, o, o.words.get(1..).unwrap_or_default()).await,
        "new" | "add" => {
            let v = c.cmd("grid-client.sandbox", json!({ "name": rest })).await?;
            if o.json {
                say(&v.to_string());
            } else {
                say(&format!(
                    "  {} sandbox {} at {}  {}",
                    paint(&st, GREEN, "✓"),
                    s(&v, "id"),
                    s(&v, "url"),
                    paint(&st, DIM, &format!("(machine {})", s(&v, "machine")))
                ));
            }
        }
        "ls" | "list" => {
            let v = c.cmd("grid-client.sandboxes", json!({})).await?;
            if o.json {
                say(&v.to_string());
                return Ok(0);
            }
            let list = v.as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                say("  no sandboxes: wisp sandbox new <what it's for>");
            }
            for x in &list {
                let here = if s(x, "machine").is_empty() { paint(&st, DIM, "(not a machine here)") } else { String::new() };
                say(&format!("  {}  {:<28} {} {here}", s(x, "id"), s(x, "name"), s(x, "url")));
            }
        }
        "rm" | "remove" | "delete" => {
            let id = o.words.get(1).ok_or_else(|| CliError::usage("wisp sandbox rm <id>"))?;
            c.cmd("grid-client.sandboxRemove", json!({ "id": id })).await?;
            say(&format!("  {} sandbox {id} deleted, with its home", paint(&st, GREEN, "✓")));
        }
        other => return Err(CliError::usage(format!("wisp sandbox {other}: new, ls or rm, or dest"))),
    }
    Ok(0)
}

/// `wisp team ls | new <slug> [name…] | show <slug> | add <slug> <handle> [role] | rm <slug> <handle>`
pub async fn team(c: &Client, o: &Opts) -> Result<i32> {
    let word = |i: usize| o.words.get(i).cloned().unwrap_or_default();
    let op = if o.words.is_empty() { "ls".to_owned() } else { word(0) };
    let mut args = json!({ "op": op, "slug": word(1) });
    match op.as_str() {
        "new" | "create" => args["name"] = json!(o.words.get(2..).unwrap_or_default().join(" ")),
        "add" => {
            args["handle"] = json!(word(2));
            args["role"] = json!(word(3));
        }
        "rm" | "remove" => args["handle"] = json!(word(2)),
        _ => {}
    }
    let v = c.cmd("grid-client.teams", args).await?;
    if o.json || !matches!(op.as_str(), "ls" | "list" | "show") {
        // who and what changed, not the verb back ("✓ add acme" said nothing of bo or their role)
        let done = match op.as_str() {
            "new" | "create" => format!("team {} made, with its hub", word(1)),
            "add" => format!("{} is {} in {}", word(2), if word(3).is_empty() { "member".to_owned() } else { word(3) }, word(1)),
            "rm" | "remove" => format!("{} is out of {}", word(2), word(1)),
            _ => format!("{op} {}", word(1)),
        };
        say(&if o.json { v.to_string() } else { format!("  ✓ {done}") });
        return Ok(0);
    }
    let teams = v.get("teams").and_then(Value::as_array).or_else(|| v.as_array()).cloned().unwrap_or_default();
    for t in &teams {
        say(&format!("  {:<20} {:<24} {}", s(t, "slug"), s(t, "name"), s(t, "role")));
    }
    for m in v.get("members").and_then(Value::as_array).into_iter().flatten() {
        say(&format!("  {:<20} {}", s(m, "handle"), s(m, "role")));
    }
    Ok(0)
}

pub async fn shares(c: &Client, o: &Opts) -> Result<i32> {
    let st = crate::cli::style();
    if let Some(id) = &o.revoke {
        c.cmd("grid-client.revoke", json!({ "id": id })).await?;
        say(&format!("  {} {id} isn't shared any more", paint(&st, GREEN, "✓")));
        return Ok(0);
    }
    if o.updates {
        let list = c.cmd("grid-client.updates", json!({})).await?;
        if o.json {
            say(&list.to_string());
            return Ok(0);
        }
        let items = list.as_array().cloned().unwrap_or_default();
        if items.is_empty() {
            say("  everything you imported is up to date");
        }
        for u in &items {
            say(&format!(
                "  {} {}  v{} → v{}  {}",
                paint(&st, YELLOW, "↑"),
                s(u, "title"),
                u["have"],
                u["latest"],
                paint(&st, DIM, &format!("wisp open {}", s(u, "url")))
            ));
        }
        return Ok(0);
    }
    let list = c.cmd("grid-client.shares", json!({})).await?;
    if o.json {
        say(&list.to_string());
        return Ok(0);
    }
    let items = list.as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        say("  nothing shared yet (wisp share <id|kind.name> --to cloud)");
    }
    for v in &items {
        let gone = if v["revoked"] == json!(true) { paint(&st, RED, " revoked") } else { String::new() };
        say(&format!(
            "  {:<9} {}  {}{gone}\n            {}",
            s(v, "kind"),
            paint(&st, BOLD, s(v, "title")),
            paint(
                &st,
                DIM,
                &format!(
                    "v{} · {} · {} views · {} imports",
                    v["version"],
                    v.pointer("/access/kind").and_then(Value::as_str).unwrap_or("anyone"),
                    v["views"],
                    v["imports"]
                )
            ),
            s(v, "url")
        ));
    }
    Ok(0)
}

/// A setup's content for wisp Cloud: its resources (with specs, for the receiver's plan) and its formula.
fn setup_content(list: &[Resource], ks: &[wisp_resources_api::KindInfo]) -> Value {
    let resources: Vec<Value> = list
        .iter()
        .map(|r| {
            let keys: Vec<String> = r
                .spec
                .as_object()
                .map(|o| {
                    o.iter()
                        .filter(|(_, v)| v.is_string() || v.is_number() || v.is_boolean())
                        .take(3)
                        .map(|(k, v)| format!("{k}: {}", v.as_str().map_or_else(|| v.to_string(), str::to_owned)))
                        .collect()
                })
                .unwrap_or_default();
            json!({ "kind": r.kind, "name": r.name, "summary": keys.join(", "), "spec": r.spec })
        })
        .collect();
    json!({ "resources": resources, "files": [{ "name": "wisp.yml", "text": wisp_resources_core::export::write(list, ks, wisp_resources_core::formula::Format::Yaml) }] })
}

/// `wisp share <kind>.<name> --to cloud`: the setup, with what it references, previewed, then shared.
pub async fn share_setup(c: &Client, o: &Opts) -> Result<i32> {
    let st = crate::cli::style();
    let addr = o.words.first().cloned().unwrap_or_default();
    if !ready(c).await? {
        return Ok(1);
    }
    let ks = crate::code::kinds(c).await?;
    let all: Vec<Resource> =
        serde_json::from_value(c.cmd("resources.export", json!({})).await?).map_err(|e| CliError::said(e.to_string()))?;
    let list = crate::folder::with_deps(&all, std::slice::from_ref(&addr));
    if list.is_empty() {
        return Err(CliError::said(format!("{addr} isn't set up here (wisp export shows what is)")));
    }
    let content = setup_content(&list, &ks);
    say(&format!(
        "{} {addr}  {}",
        paint(&st, BOLD, "Share setup"),
        paint(&st, DIM, &format!("({} resources, secrets as ${{secret:…}})", list.len()))
    ));
    for r in &list {
        say(&format!("  {} {}.{}", paint(&st, GREEN, "+"), r.kind, r.name));
    }
    if !o.yes {
        if !tty() {
            eprintln!("  ✗ not a terminal: share with --yes once you've read what goes");
            return Ok(crate::cli::USAGE_EXIT);
        }
        let mut l = String::new();
        eprint!("\n  Share it to wisp Cloud? [y/N] ");
        let _ = std::io::stdin().read_line(&mut l);
        if !matches!(l.trim(), "y" | "Y" | "yes") {
            say("  nothing shared");
            return Ok(1);
        }
    }
    let name = addr.split_once('.').map_or(addr.as_str(), |(_, n)| n).to_owned();
    let mut send = send_args(o)?;
    send["kind"] = json!("setup");
    send["key"] = json!(name);
    send["title"] = json!(addr);
    send["content"] = content;
    let v = c.cmd("share.send", send).await?;
    said_shared(&v);
    Ok(0)
}

/// Whether a word is a share link `wisp open` should fetch from a grid.
pub fn is_link(w: &str) -> bool {
    w.starts_with("grid://")
        || w.starts_with("wisp://open/")
        || ((w.starts_with("http://") || w.starts_with("https://")) && w.contains("/s/"))
}

/// `wisp open <link>`.
pub async fn open_link(c: &Client, o: &Opts, cwd: &Path) -> Result<i32> {
    let st = crate::cli::style();
    let link = o.words.first().cloned().unwrap_or_default();
    let mut args = json!({ "link": link });
    if let Some(p) = &o.password {
        args["password"] = json!(p);
    }
    let f = c.cmd("grid-client.fetch", args).await?;
    let card = &f["card"];
    let ok = f["verified"] == json!(true);
    say(&format!(
        "{} {}  {}  {}",
        paint(&st, BOLD, s(card, "title")),
        paint(
            &st,
            DIM,
            &format!("({}, v{} by {})", s(card, "kind"), f["version"], card.pointer("/from/handle").and_then(Value::as_str).unwrap_or("?"))
        ),
        if ok { paint(&st, GREEN, "✓ signed") } else { paint(&st, RED, "✗ its signature doesn't match: it was changed after signing") },
        paint(&st, DIM, s(card, "source"))
    ));
    if !ok {
        return Ok(1);
    }
    if f["latest"].as_i64() > f["version"].as_i64() {
        say(&format!("  {} v{} is the latest", paint(&st, YELLOW, "!"), f["latest"]));
    }
    match s(card, "kind") {
        "task" => {
            let code = crate::share_cli::open_bundle(c, o, cwd, f["content"].clone()).await?;
            if code == 0 {
                let _ = c.cmd("grid-client.imported", json!({ "link": link, "version": f["version"] })).await;
            }
            Ok(code)
        }
        "setup" | "module" | "crew" | "workflow" | "agent" => apply_setup(c, o, &link, &f).await,
        other => {
            say(&serde_json::to_string_pretty(&f["content"]).unwrap_or_default());
            say(&paint(&st, DIM, &format!("  (a {other}: shown as it is)")));
            Ok(0)
        }
    }
}

/// A shared setup's plan here, then (`--yes`, or yes in a terminal) applied, and recorded for updates.
async fn apply_setup(c: &Client, o: &Opts, link: &str, f: &Value) -> Result<i32> {
    let st = crate::cli::style();
    let resources: Vec<Value> = f
        .pointer("/content/resources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|r| json!({ "kind": r["kind"], "name": r["name"], "spec": r["spec"] }))
        .collect();
    let args = json!({ "resources": resources, "foreign": true, "trust": o.trust });
    let plan: Plan =
        serde_json::from_value(c.cmd("resources.plan", args.clone()).await?).map_err(|e| CliError::said(format!("resources.plan: {e}")))?;
    crate::code::show_plan(&plan, &st);
    if !plan.problems.is_empty() || !plan.missing_secrets.is_empty() {
        return Ok(1);
    }
    if plan.ops.is_empty() {
        say(&format!("  {} nothing to change: you have it", paint(&st, GREEN, "✓")));
        let _ = c.cmd("grid-client.imported", json!({ "link": link, "version": f["version"] })).await;
        return Ok(0);
    }
    if !plan.sensitive.is_empty() && !o.trust {
        eprintln!("  ✗ it comes from elsewhere and changes who may act: read the plan, then open it with --trust");
        return Ok(1);
    }
    if !o.yes {
        if !tty() {
            eprintln!("  ✗ not a terminal: apply it with --yes");
            return Ok(crate::cli::USAGE_EXIT);
        }
        let mut l = String::new();
        eprint!("\n  Apply it? [y/N] ");
        let _ = std::io::stdin().read_line(&mut l);
        if !matches!(l.trim(), "y" | "Y" | "yes") {
            say("  nothing applied");
            return Ok(1);
        }
    }
    let done = c.cmd("resources.apply", args).await?;
    let _ = c.cmd("grid-client.imported", json!({ "link": link, "version": f["version"] })).await;
    say(&format!("  {} applied {} change{}", paint(&st, GREEN, "✓"), done["applied"], if done["applied"] == 1 { "" } else { "s" }));
    Ok(0)
}

/// A `grid://<handle>/<name>[?ref=v2]` module source (ADR-0041): its files and the version they are, through
/// the running wisp's grid client (signature checked, the import recorded for "update available").
pub fn fetch_module(link: &str) -> Result<(Vec<(String, String)>, i64)> {
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async {
            let home =
                crate::services::home(std::env::var("WISP_HOME").ok().as_deref(), std::env::var("HOME").ok().map(std::path::PathBuf::from));
            let port = crate::client::discover(&home).unwrap_or(4477);
            let c = Client::connect(port, true).await?;
            let f = c.cmd("grid-client.fetch", json!({ "link": link })).await?;
            if f["verified"] != json!(true) {
                return Err(CliError::said(format!("{link}: its signature doesn't match: not fetched")));
            }
            let files: Vec<(String, String)> = f
                .pointer("/content/files")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|x| Some((x.get("name")?.as_str()?.to_owned(), x.get("text")?.as_str()?.to_owned())))
                .filter(|(n, _)| !n.contains('/') && !n.starts_with('.'))
                .collect();
            if files.is_empty() {
                return Err(CliError::said(format!("{link} has no formula files (a {} share)", s(&f["card"], "kind"))));
            }
            let v = f["version"].as_i64().unwrap_or(0);
            let _ = c.cmd("grid-client.imported", json!({ "link": link, "version": v })).await;
            Ok((files, v))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_and_expiry_flags() {
        assert_eq!(access_of("people:ada, bo", None), Ok(json!({ "kind": "people", "people": ["ada", "bo"] })));
        assert_eq!(access_of("teams:acme", None), Ok(json!({ "kind": "teams", "teams": ["acme"] })));
        assert!(access_of("password", None).is_err() && access_of("people:", None).is_err() && access_of("secret", None).is_err());
        assert_eq!(access_of("password", Some("x")), Ok(json!({ "kind": "password", "password": "x" })));
        assert_eq!(
            (duration_ms("7d"), duration_ms("12h"), duration_ms("30m"), duration_ms("7"), duration_ms("")),
            (Some(604_800_000), Some(43_200_000), Some(1_800_000), None, None)
        );
        assert!(
            is_link("grid://ada/review")
                && is_link("grid://ada/crew#abc")
                && is_link("http://wisp.localhost:8080/s/AbC")
                && is_link("wisp://open/AbC")
                && !is_link("https://example.com/x.wisp-task")
        );
    }

    /// cli-r6 L1: a bad `--access` or `--expires` is the command line (exit 2), never a refusal's 1.
    #[test]
    fn a_bad_share_flag_is_a_usage_error() {
        for o in [Opts { access: Some("secret".into()), ..Opts::default() }, Opts { expires: Some("soon".into()), ..Opts::default() }] {
            assert_eq!(send_args(&o).unwrap_err().exit_code(), crate::cli::USAGE_EXIT);
        }
        assert!(send_args(&Opts { expires: Some("7d".into()), ..Opts::default() }).is_ok());
    }

    #[test]
    fn computer_on_signs_in_again_only_when_grid_client_says_so_and_names_a_grid_by_its_host() {
        let http = |body: Value| CliError::Http { status: 400, message: "x".into(), body };
        // `POST /api/cmd`'s refusal (wisp-api `command_answer`): the reason beside the message
        assert!(needs_signin(&http(
            json!({ "ok": false, "error": { "code": "invalid", "message": "Not signed in", "reason": "sign_in" } })
        )));
        assert!(!needs_signin(&http(
            json!({ "ok": false, "error": { "code": "forbidden", "message": "A box never gets a laptop token" } })
        )));
        assert!(!needs_signin(&CliError::said("Not signed in to wisp Cloud: wisp cloud signin")));
        for g in ["wisp.localhost:4797", "http://wisp.localhost:4797", "HTTP://Wisp.localhost:4797/home ", "wisp.localhost:4797/"] {
            assert_eq!(grid_host(g), "wisp.localhost:4797", "{g}");
        }
        assert_ne!(grid_host("grid.trywisp.dev"), grid_host("wisp.localhost:4797"));
    }

    #[test]
    fn an_account_is_named_by_handle_handle_at_host_or_key() {
        let a = |g: &str, h: &str| json!({ "key": format!("{g}#{h}"), "grid": g, "handle": h });
        let all = [a("https://g1.dev", "ada"), a("https://g2.dev", "ada"), a("https://g1.dev", "bea")];
        assert_eq!(pick_account(&all, "bea"), Ok("https://g1.dev#bea".to_owned()));
        assert_eq!(pick_account(&all, "ada@g2.dev"), Ok("https://g2.dev#ada".to_owned()));
        assert_eq!(pick_account(&all, "https://g1.dev#ada"), Ok("https://g1.dev#ada".to_owned()));
        assert!(pick_account(&all, "ada").is_err_and(|e| e.contains("ada@g1.dev")), "on two grids: says which to name");
        assert!(pick_account(&all, "zed").is_err());
    }
}
