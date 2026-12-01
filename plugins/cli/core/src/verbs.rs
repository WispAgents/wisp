//! `wisp <plugin> <verb> [words] [--flags]`, generated from the catalogue (ADR-0022): a command
//! `crew.set_layout` is `wisp crew set-layout`, `runtime.queue.sendNow` is `wisp runtime queue send-now`.
//! Flags and `--help` come from the argument type; the required fields also take plain words, in order.

use std::fmt::Write as _;

use serde_json::{Map, Value, json};
use wisp_kernel::CommandInfo;

use crate::decl::{ArgSpec, Field, Kind, kebab, parse};

/// A command line that doesn't fit the command: said with what to type instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage(pub String);

impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone)]
pub struct Verb {
    pub info: CommandInfo,
    /// the first word (`crew`)
    pub plugin: String,
    /// the rest (`["queue", "send-now"]`)
    pub words: Vec<String>,
    pub spec: ArgSpec,
}

impl Verb {
    pub fn path(&self) -> String {
        format!("{} {}", self.plugin, self.words.join(" "))
    }
}

/// The words a command id is typed as.
pub fn path_of(id: &str) -> (String, Vec<String>) {
    let mut it = id.split('.');
    let ns = kebab(it.next().unwrap_or_default());
    (ns, it.map(kebab).collect())
}

/// `send_now`, `sendNow` and `send-now` are one word.
fn same(a: &str, b: &str) -> bool {
    // typed with a capital (`machines Remove bee`, `runtime Stop <id>`) is no verb: it ran it (QA round 50); a case
    // variant is refused as a slip
    // (any capital: `set-Mode` changed a task's mode; round 51)
    !a.contains(|c: char| c.is_ascii_uppercase()) && kebab(a) == b
}

/// What `wisp` does with the options it reads itself before a generated verb sees the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Own {
    pub json: bool,
    pub help: bool,
    /// `--on`/`--port`/`--cwd` taken off the verb's words: the caller checks wisp read them (`runtime rename --on bee
    /// last q2` ran here: the parser had kept `--on bee` as words; QA round 54)
    pub globals: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    pub verbs: Vec<Verb>,
}

impl Catalogue {
    pub fn new(list: Vec<CommandInfo>) -> Self {
        let mut verbs: Vec<Verb> = list
            .into_iter()
            .map(|info| {
                let (plugin, words) = path_of(&info.id);
                let spec = parse(info.args.as_deref());
                Verb { info, plugin, words, spec }
            })
            .collect();
        verbs.sort_by_key(Verb::path);
        Self { verbs }
    }

    /// Each first word with its verbs, in order.
    pub fn plugins(&self) -> Vec<(&str, Vec<&Verb>)> {
        let mut out: Vec<(&str, Vec<&Verb>)> = Vec::new();
        for v in &self.verbs {
            match out.last_mut() {
                Some((p, list)) if *p == v.plugin => list.push(v),
                _ => out.push((&v.plugin, vec![v])),
            }
        }
        out
    }

    pub fn has_plugin(&self, word: &str) -> bool {
        self.verbs.iter().any(|v| same(word, &v.plugin))
    }

    pub fn by_id(&self, id: &str) -> Option<&Verb> {
        self.verbs.iter().find(|v| v.info.id == id)
    }

    /// The verb `words` start with (the longest that fits), and how many words it took. A dotted word
    /// (`queue.send-now`) is its parts.
    pub fn resolve(&self, words: &[String]) -> Option<(&Verb, usize)> {
        let first = words.first()?;
        let mut best: Option<(&Verb, usize)> = None;
        for v in self.verbs.iter().filter(|v| same(first, &v.plugin)) {
            // the words after the first, a dotted word split in its parts, until the verb is matched
            let mut parts: Vec<String> = Vec::new();
            let mut taken = 1;
            while parts.len() < v.words.len() {
                let Some(next) = words.get(taken) else { break };
                taken += 1;
                parts.extend(next.split('.').map(str::to_owned));
            }
            let fits = parts.len() == v.words.len() && parts.iter().zip(&v.words).all(|(a, b)| same(a, b));
            if fits && best.is_none_or(|(_, n)| taken > n) {
                best = Some((v, taken));
            }
        }
        best
    }

    /// The plugin's verbs whose first word is `word`, for "did you mean".
    pub fn near(&self, plugin: &str, word: &str) -> Vec<String> {
        self.verbs
            .iter()
            .filter(|v| same(plugin, &v.plugin) && v.words.first().is_some_and(|w| w.starts_with(word) || word.starts_with(w.as_str())))
            .map(Verb::path)
            .collect()
    }
}

/// `wisp`'s own options among a generated verb's words: `--json`, `--help`, and the options every command takes that
/// the caller already read (`--port N`, `--on <machine>`, `--cwd <dir>`, `--yes`, `--no-open`), unless the verb
/// declares one as its own field (`crew create --on done`, `machines add --port 22`). They were stripped only before
/// the verb's words: `wisp runtime list --on laptop` said "has no --on", and `machines add --port 22` lost its port
/// to the CLI's own (QA 2026-11-30).
pub fn own(rest: &[String], spec: &ArgSpec) -> (Own, Vec<String>) {
    // a global option with a value, a global switch; `None`: not one
    fn global(a: &str) -> Option<(&str, bool)> {
        match a {
            "--port" | "-p" => Some(("port", true)),
            "--on" => Some(("on", true)),
            "--cwd" | "-C" => Some(("cwd", true)),
            "--yes" | "-y" => Some(("yes", false)),
            "--no-open" => Some(("noOpen", false)),
            _ => None,
        }
    }
    let mut o = Own::default();
    let mut out = Vec::new();
    // after `--` everything is the verb's words; `--on`/`--port`/`--cwd` between two of its words are words too (`runtime
    // rename <id> deploy --on friday please` renamed it here, the machine dropped; QA round 53)
    let end = rest.iter().position(|a| a == "--").unwrap_or(rest.len());
    // the verb's words: neither a flag nor a flag's value (`--since-seq 3`'s `3`)
    let mut word = vec![false; end];
    let mut k = 0;
    while k < end {
        let a = &rest[k];
        if a.starts_with('-') && a.len() > 1 && !a.contains('=') {
            let field = a.strip_prefix("--").and_then(|n| spec.field(n)).is_some_and(|f| f.kind != Kind::Bool);
            k += if field || global(a).is_some_and(|(_, v)| v) { 2 } else { 1 };
            continue;
        }
        word[k] = !a.starts_with('-');
        k += 1;
    }
    let mut it = rest[..end].iter().enumerate();
    while let Some((i, a)) = it.next() {
        let (flag, inline) = a.split_once('=').map_or((a.as_str(), false), |(f, _)| (f, true));
        let valued = global(flag).is_some_and(|(_, v)| v) && !inline;
        let between = word[..i].iter().any(|w| *w) && word.get(i + 1 + usize::from(valued)..).is_some_and(|r| r.iter().any(|w| *w));
        // (the ones that say where it runs, `=` form too: `--json`/`--yes` between words stay wisp's switches)
        if between && global(flag).is_some_and(|(_, v)| v) {
            out.push(a.clone());
            continue;
        }
        match a.as_str() {
            "--json" => o.json = true,
            "--help" | "-h" => o.help = true,
            _ => match global(flag) {
                // the verb's own field of that name (long form only): it reads it
                Some((name, _)) if flag.starts_with("--") && spec.field(name).is_some() => out.push(a.clone()),
                Some((name, true)) => {
                    let v = if inline { a.split_once('=').map(|(_, v)| v.to_owned()) } else { it.next().map(|(_, v)| v.clone()) };
                    o.globals.push(format!("--{name} {}", v.unwrap_or_default()));
                }
                Some((_, false)) if !inline => {}
                _ => out.push(a.clone()),
            },
        }
    }
    out.extend(rest[end..].iter().cloned());
    (o, out)
}

fn value_of(f: &Field, raw: &str) -> Result<Value, Usage> {
    if f.nullable && raw == "null" {
        return Ok(Value::Null);
    }
    match &f.kind {
        Kind::Str => Ok(json!(raw)),
        Kind::Num => raw
            .parse::<i64>()
            .map(Value::from)
            // a finite one: `nan`/`inf` parse as f64 and went out as null (QA round 53)
            .or_else(|_| raw.parse::<f64>().ok().filter(|x| x.is_finite()).map(Value::from).ok_or(()))
            .map_err(|()| Usage(format!("--{} takes a number, not {raw:?}", f.flag()))),
        Kind::Bool => match raw {
            "true" | "yes" | "on" | "1" => Ok(json!(true)),
            "false" | "no" | "off" | "0" => Ok(json!(false)),
            _ => Err(Usage(format!("--{} is true or false, not {raw:?}", f.flag()))),
        },
        Kind::List => Ok(json!(raw.split(',').map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>())),
        Kind::Choice(c) => {
            if c.iter().any(|x| x == raw) {
                Ok(json!(raw))
            } else {
                Err(Usage(format!("--{} is one of {}, not {raw:?}", f.flag(), c.join(", "))))
            }
        }
        Kind::Json => Ok(serde_json::from_str(raw).unwrap_or_else(|_| json!(raw))),
    }
}

fn put(obj: &mut Map<String, Value>, f: &Field, v: Value) {
    if f.kind == Kind::List
        && let (Some(Value::Array(had)), Value::Array(more)) = (obj.get_mut(&f.name), &v)
    {
        had.extend(more.iter().cloned());
        return;
    }
    obj.insert(f.name.clone(), v);
}

/// `dry-run` → `dryRun`.
fn camel(flag: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for c in flag.chars() {
        if c == '-' || c == '_' {
            up = !out.is_empty();
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// An untyped flag's value: a number, `true`/`false`, `null` or JSON as such, else the text.
fn untyped(raw: &str) -> Value {
    match serde_json::from_str::<Value>(raw) {
        Ok(v @ (Value::Number(_) | Value::Bool(_) | Value::Null | Value::Array(_) | Value::Object(_))) => v,
        _ => json!(raw),
    }
}

/// `--args <raw>`: the JSON object escape (every field at once), else the command's own `args` field when it has one (a
/// connector's: `--args A,B`, as its help says; audit G GS8: "--args takes a JSON object" refused it). `Some`: a
/// non-object command's whole argument.
fn args_flag(spec: &ArgSpec, raw: &str, obj: &mut Map<String, Value>) -> Result<Option<Value>, Usage> {
    let parsed = serde_json::from_str::<Value>(raw);
    if let Ok(Value::Object(m)) = parsed {
        obj.extend(m);
        return Ok(None);
    }
    if let Some(f) = spec.field("args") {
        put(obj, f, value_of(f, raw)?);
        return Ok(None);
    }
    match parsed {
        Ok(other) if !spec.object => Ok(Some(other)),
        _ => Err(Usage(format!("--args takes a JSON object, not {raw:?}"))),
    }
}

/// The words a switch takes after it as its value.
const BOOL_WORDS: [&str; 8] = ["true", "false", "yes", "no", "on", "off", "1", "0"];

/// The command's arguments from the words after its verb.
#[allow(clippy::many_single_char_names)]
pub fn build(v: &Verb, rest: &[String]) -> Result<Value, Usage> {
    let spec = &v.spec;
    let mut obj = Map::new();
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    let mut literal = false;
    while i < rest.len() {
        let a = &rest[i];
        i += 1;
        if literal || !a.starts_with("--") || a == "-" {
            words.push(a.clone());
            continue;
        }
        if a == "--" {
            literal = true;
            continue;
        }
        let (name, inline) = match a[2..].split_once('=') {
            Some((n, x)) => (n.to_owned(), Some(x.to_owned())),
            None => (a[2..].to_owned(), None),
        };
        if name == "args" {
            let raw = match inline {
                Some(x) => x,
                None => rest.get(i).cloned().inspect(|_| i += 1).ok_or_else(|| Usage("--args needs a JSON object".into()))?,
            };
            if let Some(whole) = args_flag(spec, &raw, &mut obj)? {
                return Ok(whole);
            }
            continue;
        }
        // the field's own name or flag, exactly: `--no-Pinned` unpinned, `--turnid` set turnId (QA round 52)
        let exact = |n: &str| spec.fields.iter().find(|f| f.name == n || f.flag() == n);
        let negated = name.strip_prefix("no-").and_then(|n| exact(n).filter(|f| f.kind == Kind::Bool));
        if let Some(f) = negated {
            put(&mut obj, f, json!(false));
            continue;
        }
        if v.info.args.is_none() {
            // no declared type (an exec plugin's command): each flag is a field, `--dry-run` → `dryRun`
            let raw = match inline {
                Some(x) => Some(x),
                None if rest.get(i).is_some_and(|n| !n.starts_with("--")) => rest.get(i).cloned().inspect(|_| i += 1),
                None => None,
            };
            obj.insert(camel(&name), raw.map_or(json!(true), |r| untyped(&r)));
            continue;
        }
        // a flag typed with a capital (`--Name x` set the name; QA round 50) is none of the verb's
        let Some(f) = exact(&name) else {
            let known: Vec<String> = spec.fields.iter().map(|f| format!("--{}", f.flag())).collect();
            return Err(Usage(if known.is_empty() {
                format!("wisp {} takes no --{name} (see --help)", v.path())
            } else {
                format!("wisp {} has no --{name}: {}", v.path(), known.join(" "))
            }));
        };
        let raw = match (inline, &f.kind) {
            (Some(x), _) => x,
            // a switch takes a true/false said after it (`--paused false`: audit G12 read "false" as the member)
            (None, Kind::Bool) if rest.get(i).is_some_and(|n| BOOL_WORDS.contains(&n.to_ascii_lowercase().as_str())) => {
                rest.get(i).cloned().inspect(|_| i += 1).unwrap_or_default()
            }
            (None, Kind::Bool) => "true".into(),
            (None, _) => rest.get(i).cloned().inspect(|_| i += 1).ok_or_else(|| Usage(format!("--{} needs a value", f.flag())))?,
        };
        put(&mut obj, f, value_of(f, &raw)?);
    }
    // the words fill the required fields still unset, in order; the last text field takes the rest
    let open: Vec<&Field> = spec.positionals().into_iter().filter(|f| !obj.contains_key(&f.name)).collect();
    let mut wi = words.into_iter();
    for (n, f) in open.iter().enumerate() {
        let last = n + 1 == open.len();
        let raw = if last && f.kind == Kind::Str {
            let all: Vec<String> = wi.by_ref().collect();
            if all.is_empty() { None } else { Some(all.join(" ")) }
        } else if last && f.kind == Kind::List {
            // `queue order <id> b a` (or `b,a`, or "b a" quoted): every word left is an item (audit C #9: "b a" was one
            // id the queue didn't have, so it said ✓ done and changed nothing)
            let all: Vec<String> = wi.by_ref().flat_map(|w| w.split_whitespace().map(str::to_owned).collect::<Vec<_>>()).collect();
            if all.is_empty() { None } else { Some(all.join(",")) }
        } else {
            wi.next()
        };
        if let Some(raw) = raw {
            put(&mut obj, f, value_of(f, &raw)?);
        }
    }
    if let Some(extra) = wi.next() {
        return Err(Usage(format!("wisp {} doesn't take {extra:?} here (see --help)", v.path())));
    }
    if !spec.object {
        return Ok(Value::Object(obj));
    }
    required(v, spec, &mut obj)?;
    if spec.none && obj.is_empty() {
        return Ok(Value::Null);
    }
    Ok(Value::Object(obj))
}

/// The fields the verb needs: a switch its name says filled in, any other missing one asked for (exit 2).
fn required(v: &Verb, spec: &ArgSpec, obj: &mut serde_json::Map<String, Value>) -> Result<(), Usage> {
    // a switch the verb's name says, not typed: `runtime pin <task>` pins, `archive` archives, `mark-read` marks read (it
    // said "needs --pinned"; QA round 49). Only these: any other missing switch is asked for, never guessed (a guess
    // of "no" switched a plugin off and denied approvals; round 52)
    let verb = v.path();
    let verb = verb.rsplit(' ').next().unwrap_or_default().to_owned();
    for (vb, field, on) in [("pin", "pinned", true), ("archive", "archived", true), ("mark-read", "unread", false)] {
        if verb == vb && spec.fields.iter().any(|f| f.name == field && f.kind == Kind::Bool && !f.optional) && !obj.contains_key(field) {
            obj.insert(field.to_owned(), Value::Bool(on));
        }
    }
    if let Some(miss) = spec.fields.iter().find(|f| !f.optional && f.kind == Kind::Bool && !obj.contains_key(&f.name)) {
        let doc = if miss.doc.is_empty() { String::new() } else { format!(" ({})", miss.doc) };
        return Err(Usage(format!("wisp {} needs --{} or --no-{}{doc}", v.path(), miss.flag(), miss.flag())));
    }
    if let Some(miss) = spec.fields.iter().find(|f| !f.optional && f.kind != Kind::Bool && !obj.contains_key(&f.name)) {
        let doc = if miss.doc.is_empty() { String::new() } else { format!(" ({})", miss.doc) };
        return Err(Usage(format!("wisp {} needs --{}{doc}", v.path(), miss.flag())));
    }
    Ok(())
}

fn kind_hint(f: &Field) -> String {
    let base = match &f.kind {
        Kind::Str => "TEXT".to_owned(),
        Kind::Num => "N".to_owned(),
        Kind::Bool => String::new(),
        Kind::List => "A,B".to_owned(),
        Kind::Choice(c) => c.join("|"),
        Kind::Json => "JSON".to_owned(),
    };
    if f.nullable && !base.is_empty() { format!("{base}|null") } else { base }
}

/// `wisp <plugin> <verb> --help`.
pub fn help_verb(v: &Verb) -> String {
    let mut s = format!("wisp {}", v.path());
    if let Some(t) = &v.info.title {
        let _ = write!(s, " — {t}");
    }
    s.push('\n');
    if !v.spec.doc.is_empty() {
        let _ = writeln!(s, "  {}", v.spec.doc);
    }
    let pos: Vec<String> = v.spec.positionals().iter().map(|f| format!("<{}>", f.flag())).collect();
    let _ = write!(
        s,
        "\nusage: wisp {}{}{}",
        v.path(),
        if pos.is_empty() { String::new() } else { format!(" {}", pos.join(" ")) },
        if v.spec.fields.iter().any(|f| f.optional) { " [--flags]" } else { "" }
    );
    s.push_str("\n\n");
    let mut rows: Vec<(String, String)> = v
        .spec
        .fields
        .iter()
        .map(|f| {
            let hint = kind_hint(f);
            let flag = if hint.is_empty() { format!("--{}", f.flag()) } else { format!("--{} {hint}", f.flag()) };
            let req = if f.optional || f.kind == Kind::Bool { "" } else { "required. " };
            (flag, format!("{req}{}", f.doc))
        })
        .collect();
    if !v.spec.object || v.spec.fields.is_empty() {
        rows.push((
            "--args JSON".into(),
            if v.spec.object { "the arguments as one JSON object".into() } else { "the arguments as JSON".into() },
        ));
    }
    if v.info.args.is_none() {
        rows.push(("--<field> VALUE".into(), "any field: a number, true/false or JSON as such, else text (--dry-run is dryRun)".into()));
    }
    rows.push(("--json".into(), "print the result as JSON".into()));
    let w = rows.iter().map(|(f, _)| f.chars().count()).max().unwrap_or(0).min(34);
    for (f, d) in rows {
        let _ = writeln!(s, "  {f:<w$}  {d}");
    }
    let _ = write!(s, "\n{} · {}{}", v.info.id, v.info.permission, if v.info.read_only { " · read-only" } else { "" });
    s
}

/// `wisp help <plugin>`.
pub fn help_plugin(c: &Catalogue, plugin: &str) -> Option<String> {
    let (p, verbs) = c.plugins().into_iter().find(|(p, _)| same(plugin, p))?;
    let w = verbs.iter().map(|v| v.words.join(" ").chars().count()).max().unwrap_or(0);
    let mut s = format!("wisp {p} <verb>   ({} commands, from {})\n\n", verbs.len(), verbs.first().map_or("", |v| v.info.plugin.as_str()));
    for v in verbs {
        let _ = writeln!(s, "  {:<w$}  {}", v.words.join(" "), v.info.title.as_deref().unwrap_or(""));
    }
    let _ = write!(s, "\nwisp {p} <verb> --help: its flags");
    Some(s)
}

/// `wisp help`: the curated verbs, then every plugin's.
pub fn help_all(c: &Catalogue, curated: &str) -> String {
    let mut s = format!("{curated}\n\nEvery command, by plugin (wisp help <plugin> for its verbs):\n");
    for (p, verbs) in c.plugins() {
        let some: Vec<&str> = verbs.iter().take(6).map(|v| v.words.first().map_or("", String::as_str)).collect();
        let mut seen: Vec<&str> = Vec::new();
        for w in some {
            if !seen.contains(&w) {
                seen.push(w);
            }
        }
        let more = if verbs.len() > seen.len() { " …" } else { "" };
        let _ = writeln!(s, "  wisp {p:<12} {:>3}  {}{more}", verbs.len(), seen.join(", "));
    }
    s.pop();
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(id: &str, args: Option<&str>) -> CommandInfo {
        CommandInfo {
            id: id.into(),
            plugin: "wisp.x".into(),
            title: Some(format!("the {id}")),
            read_only: false,
            permission: id.replace('.', ":"),
            args: args.map(str::to_owned),
            ui_only: None,
        }
    }

    fn cat() -> Catalogue {
        Catalogue::new(vec![
            info("settings.set", Some("{ \n/**\n * the setting's key\n */\nkey: string, value: unknown, }")),
            info("crew.set_layout", Some("{ layout: Array<unknown>, }")),
            info(
                "crew.create",
                Some(
                    "{ name?: string, paused?: boolean, parallel?: number, on?: Array<string>, mode?: \"plan\" | \"auto\", wakeAt?: number | null, }",
                ),
            ),
            info("runtime.queue.sendNow", Some("{ id: SessionId, itemId: string, }")),
            info("runtime.create", Some("{ prompt: string, agent?: string, }")),
            info("runtime.list", None),
            info("plugins.list", Some("null")),
        ])
    }

    fn w(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_owned).collect()
    }

    /// Audit G12: `wisp crew update Ada --paused false` read "false" as the member ("Ada false": "No such crew member").
    /// A switch takes a following true/false (and `=false`); any other word after it is still a word.
    #[test]
    fn a_switch_takes_true_or_false_after_it_audit_g12() {
        let c = Catalogue::new(vec![info("crew.update", Some("{ id: string, paused?: boolean, name?: string, }"))]);
        let (v, _) = c.resolve(&w("crew update")).unwrap();
        for (said, want) in [
            ("Ada --paused false", json!({ "id": "Ada", "paused": false })),
            ("Ada --paused=false", json!({ "id": "Ada", "paused": false })),
            ("Ada --paused off", json!({ "id": "Ada", "paused": false })),
            ("Ada --paused true", json!({ "id": "Ada", "paused": true })),
            ("Ada --paused", json!({ "id": "Ada", "paused": true })),
            ("--paused Ada", json!({ "id": "Ada", "paused": true })),
            ("Ada --no-paused", json!({ "id": "Ada", "paused": false })),
        ] {
            assert_eq!(build(v, &w(said)).unwrap(), want, "{said}");
        }
    }

    /// Audit G GS8: `wisp connectors add --args A,B` (as its help says) was taken for the `--args JSON` escape.
    #[test]
    fn a_commands_own_args_field_takes_its_flag_audit_gs8() {
        let c = Catalogue::new(vec![info("connectors.add", Some("{ name: string, command?: string, args?: Array<string>, }"))]);
        let (v, _) = c.resolve(&w("connectors add")).unwrap();
        assert_eq!(
            build(v, &w("--name qa_tmp --command node --args /tmp/qa/mcp-echo.mjs,--agent")).unwrap(),
            json!({ "name": "qa_tmp", "command": "node", "args": ["/tmp/qa/mcp-echo.mjs", "--agent"] })
        );
        assert_eq!(build(v, &w("--name x --args=a,b")).unwrap(), json!({ "name": "x", "args": ["a", "b"] }));
        // the escape still works there: a JSON object is every field at once
        assert_eq!(build(v, &w("--args {\"name\":\"y\",\"args\":[\"z\"]}")).unwrap(), json!({ "name": "y", "args": ["z"] }));
        assert!(help_verb(v).contains("--args A,B"), "{}", help_verb(v));
    }

    #[test]
    fn a_command_with_no_declared_type_takes_any_flag() {
        let c = Catalogue::new(vec![info("user.hello.greet", None), info("plugins.list", Some("null"))]);
        let (v, n) = c.resolve(&w("user hello greet")).unwrap();
        assert_eq!(n, 3);
        let args = build(v, &w("--name Ada --times 2 --dry-run --loud --tags [\"a\"] --note=x=y")).unwrap();
        assert_eq!(args, json!({ "name": "Ada", "times": 2, "dryRun": true, "loud": true, "tags": ["a"], "note": "x=y" }));
        assert!(help_verb(v).contains("--<field> VALUE"), "{}", help_verb(v));
        let (typed, _) = c.resolve(&w("plugins list")).unwrap();
        assert!(build(typed, &w("--name Ada")).is_err(), "a command that declares it takes nothing still refuses flags");
        assert!(!help_verb(typed).contains("--<field>"));
    }

    #[test]
    fn every_command_has_a_path_that_resolves_back_to_it() {
        let c = cat();
        for v in &c.verbs {
            let mut words = vec![v.plugin.clone()];
            words.extend(v.words.iter().cloned());
            assert_eq!(c.resolve(&words).map(|(x, n)| (x.info.id.as_str(), n)), Some((v.info.id.as_str(), words.len())));
        }
        assert_eq!(c.resolve(&w("runtime queue.send-now S1 i1")).map(|(v, n)| (v.info.id.as_str(), n)), Some(("runtime.queue.sendNow", 2)));
        assert_eq!(c.resolve(&w("crew set_layout")).map(|(v, _)| v.info.id.as_str()), Some("crew.set_layout"));
        assert!(c.resolve(&w("fix the bug")).is_none());
    }

    #[test]
    fn words_and_flags_become_the_arguments() {
        let c = cat();
        let set = c.by_id("settings.set").unwrap();
        assert_eq!(build(set, &w("theme dark")).unwrap(), json!({ "key": "theme", "value": "dark" }));
        assert_eq!(build(set, &w("worktrees.max 4")).unwrap(), json!({ "key": "worktrees.max", "value": 4 }));
        let create = c.by_id("crew.create").unwrap();
        let got = build(create, &w("--name Ada --paused --parallel 2 --on ci --on=done --mode auto --wake-at null")).unwrap();
        assert_eq!(got, json!({ "name": "Ada", "paused": true, "parallel": 2, "on": ["ci", "done"], "mode": "auto", "wakeAt": null }));
        assert_eq!(build(create, &w("--no-paused")).unwrap(), json!({ "paused": false }));
        assert!(build(create, &w("--mode yolo")).unwrap_err().0.contains("plan, auto"));
        assert!(build(create, &w("--color red")).unwrap_err().0.contains("--name"));
        let send = c.by_id("runtime.queue.sendNow").unwrap();
        assert!(build(send, &w("S1")).unwrap_err().0.contains("--item-id"));
        let start = c.by_id("runtime.create").unwrap();
        assert_eq!(build(start, &w("fix the add bug --agent codex")).unwrap(), json!({ "prompt": "fix the add bug", "agent": "codex" }));
        assert_eq!(build(c.by_id("runtime.list").unwrap(), &w("--args {\"limit\":2}")).unwrap(), json!({ "limit": 2 }));
        assert_eq!(build(c.by_id("plugins.list").unwrap(), &[]).unwrap(), Value::Null);
    }

    #[test]
    fn help_comes_from_the_argument_docs() {
        let c = cat();
        let h = help_verb(c.by_id("settings.set").unwrap());
        assert!(h.starts_with("wisp settings set — the settings.set"), "{h}");
        assert!(h.contains("usage: wisp settings set <key> <value>"));
        assert!(h.contains("--key TEXT") && h.contains("required. the setting's key"), "{h}");
        let p = help_plugin(&c, "crew").unwrap();
        assert!(p.contains("set-layout") && p.contains("create"));
        assert!(help_all(&c, "usage: …").contains("wisp runtime"));
        let (o, rest) = own(&w("theme --json dark --port 9"), &ArgSpec::default());
        assert_eq!((o.json, rest), (true, w("theme dark")));
    }

    /// QA 2026-11-30: options every command takes were stripped only before the verb's words. `wisp runtime list --on
    /// laptop` said "has no --on" (so did `--yes` and `--cwd`); `machines add --port 22` lost its port.
    #[test]
    fn trailing_global_options_are_wisps_unless_the_verb_has_the_field() {
        let none = ArgSpec::default();
        let (_, rest) = own(&w("--on laptop --yes --cwd /tmp -C /x -y --no-open --on=box --port=9"), &none);
        assert!(rest.is_empty(), "{rest:?}");
        let c = cat();
        let crew = &c.by_id("crew.create").unwrap().spec;
        assert_eq!(own(&w("--name Bob --on done"), crew).1, w("--name Bob --on done"), "crew create's own --on");
        assert!(
            build(
                c.by_id("runtime.queue.sendNow").unwrap(),
                &own(&w("--id a --item-id b --on laptop --yes"), &c.by_id("runtime.queue.sendNow").unwrap().spec).1
            )
            .is_ok()
        );
        let add = parse(Some("{ name?: string, port?: number | string, }"));
        assert_eq!(own(&w("--name box --port 22 -p 9"), &add).1, w("--name box --port 22"), "its --port; -p is the CLI's");
    }
}
