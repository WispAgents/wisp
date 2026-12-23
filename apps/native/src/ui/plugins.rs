//! Settings, Plugins: yours and what wisp is made of; and, for Privacy, what wisp sends about itself.

use rune::{El, col, row, text_input};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, line, part, quiet};
use super::parts::note;
use super::settings::switch;
use super::{Look, button, icon_button, words};
use crate::desk::{Kind, Sheet, field};
use crate::icons;
use crate::settings::capital;
use crate::state::App;
use crate::theme;

const AGAIN: [&str; 1] = ["plugins"];
const IDEAS: [&str; 3] = [
    "When a task finishes with failing tests, send it back once to fix them",
    "Codex tasks always run the linter before they report",
    "A \"deploy\" block agents can use to show where they deployed",
];

/// What a permission lets a plugin do, in words.
fn may(p: &str) -> String {
    let (ns, rest) = p.split_once(':').unwrap_or((p, ""));
    let (verb, args) = rest.split_once('{').map_or((rest, ""), |(v, a)| (v, a.trim_end_matches('}')));
    let what = args.split(',').find_map(|x| x.split_once(':')).map_or(args, |x| x.1).trim();
    let any = |x: &str, all: &str| if x.is_empty() || x == "*" { all.to_owned() } else { x.to_owned() };
    match ns {
        "proc" => format!("run {} on this computer", any(what, "any program")),
        "net" => format!("reach {}", any(what, "any address")),
        "fs" if verb == "write" => format!("change files in {}", any(what, "any folder")),
        "fs" => format!("read files in {}", any(what, "any folder")),
        _ if matches!(verb, "read" | "list" | "get") => format!("read your {ns}"),
        _ => format!("{verb} {ns}"),
    }
}

/// "wisp.grid-client" as "Grid client".
fn called(p: &Value) -> String {
    let n = s(p, "name");
    if n.is_empty() { capital(&s(p, "id").trim_start_matches("wisp.").replace('-', " ")) } else { n.to_owned() }
}

impl App {
    pub fn ask_plugins(&mut self) {
        self.read("plugins", "plugins.list", json!({}));
        self.open_pieces();
        self.read("plugin-folder", "plugins.folder", json!({}));
    }

    /// A task whose agent writes the plugin you described.
    fn cast(&mut self) {
        let ask = self.typing.remove("cast").map_or_default(|e| e.text.trim().to_owned());
        if !ask.is_empty() {
            self.cast_plugin(&ask);
        }
    }

    pub fn cast_plugin(&mut self, ask: &str) {
        let prompt = [
            &format!("Make a wisp plugin that does this: {ask}"),
            "",
            "Write it as a user plugin, not a change to wisp or to this repo: run `wisp plugin new <short-name>` (it makes ~/.wisp/plugins/<short-name>/wisp-plugin.json), build what is asked there, then `wisp plugin install ~/.wisp/plugins/<short-name>`.",
            "It installs off. End by saying what it asks for, and that it is switched on in Settings, Plugins.",
        ]
        .join("\n");
        let mut a =
            json!({ "prompt": prompt, "title": ask.chars().take(60).collect::<String>(), "ext": { "wisp.plugins": { "kind": "cast" } } });
        if !self.pick.agent.is_empty() {
            a["agent"] = json!(self.pick.agent);
        }
        self.act("runtime.create", a, "Its agent is writing it. It comes in off", &[]);
    }
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    if let Some(say) = app.unread("plugins") {
        return vec![quiet(&say, l)];
    }
    let all: Vec<&Value> = app.got("plugins").as_array().into_iter().flatten().collect();
    let (built, mine): (Vec<&Value>, Vec<&Value>) = all.into_iter().partition(|p| p.get("builtin") == Some(&Value::Bool(true)));
    let none = rune::TextEdit::new("");
    let e = app.typing.get("cast").unwrap_or(&none);
    let some = !e.text.trim().is_empty();
    let ask = col()
        .key("cast")
        .w_full()
        .mt(12.0)
        .padding(12.0)
        .gap(8.0)
        .radius(12.0)
        .fill(l.t.up)
        .child(super::tall(
            "cast-box",
            160.0,
            text_input(e, theme::BODY)
                .wrap()
                .min_h(44.0)
                .key("cast-in")
                .label("What should wisp do?")
                .placeholder("What should wisp do that it doesn't? An agent writes it as a plugin", l.t.mut_)
                .color(l.t.ink)
                .w_full()
                .on_edit(|s: &mut App| s.typing.entry("cast".to_owned()).or_insert_with(|| rune::TextEdit::new("")))
                .on_submit(|s: &mut App, _: &mut rune::Tx| s.cast()),
        ))
        .child(row().w_full().justify_end().child(button("cast-go", "Write it", some, l).on_press(App::cast)));
    let mut out = vec![ask];
    if !some {
        out.push(col().key("ideas").w_full().mt(6.0).children(IDEAS.iter().enumerate().map(|(i, x)| {
            act(&format!("idea-{i}"), x, l).ml(4.0).self_start().max_w(700.0).truncate().on_press(move |s: &mut App| {
                s.typing.insert("cast".to_owned(), rune::TextEdit::new(*x));
            })
        })));
    }
    let install = button("plugin-add", "Install one", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| {
        let sheet = Sheet::new("Install a plugin", "Install", |s, v| {
            s.act("plugins.install", v, "It's here, off. Look at what it may do first", &AGAIN);
        })
        .note("A folder a colleague sent, or its git address. It comes in off.")
        .with(field("source", "Folder or address", Kind::Line).must().hint("~/code/my-plugin"));
        s.open_sheet(sheet, tx);
    });
    let rows = if mine.is_empty() {
        vec![quiet("None yet.", l)]
    } else {
        mine.into_iter()
            .map(|p| {
                let shows = app.pieces.iter().filter(|x| x.plugin == s(p, "id"));
                let own = app.settings.iter().filter(|x| s(x, "owner") == s(p, "id")).map(|x| s(x, "key"));
                let own: Vec<El> = own.filter_map(|k| super::settings::line_of(app, k, l)).collect();
                yours(p, l)
                    .children((!own.is_empty()).then(|| col().key("own").w_full().pb(8.0).children(own)))
                    .children(shows.map(|x| super::piece::view(app, x, l)))
            })
            .collect()
    };
    let mut acts = vec![install];
    let at = s(app.got("plugin-folder"), "path").to_owned();
    if !at.is_empty() && app.is_local() {
        acts.insert(
            0,
            button("plugin-folder", "Show their folder", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.reveal(&at, tx)),
        );
    }
    out.push(part("Yours", acts, rows, l));
    let off = built.iter().filter(|p| p.get("enabled") != Some(&Value::Bool(true))).count();
    let open = app.whole;
    let show = act("built", if open { "Hide them" } else { "Show them" }, l).mr(-8.0).on_press(|s: &mut App| s.whole = !s.whole);
    let rows = if open {
        built.into_iter().map(|p| builtin(p, l)).collect()
    } else {
        vec![quiet(
            &format!("wisp is made of {} plugins{}.", built.len(), if off > 0 { format!(", {off} of them off") } else { String::new() }),
            l,
        )]
    };
    out.push(part("Built in", vec![show], rows, l));
    out
}

fn toggle(p: &Value, l: &Look) -> El {
    let (id, on) = (s(p, "id").to_owned(), p.get("enabled") == Some(&Value::Bool(true)));
    switch(&format!("plug-{id}"), &called(p), on, l)
        .on_press(move |s: &mut App| s.act("plugins.setEnabled", json!({ "id": id, "enabled": !on }), "", &AGAIN))
}

/// What's wrong with it. One that's off has a reason too, which its switch says already.
fn why(p: &Value) -> &str {
    if s(p, "state") == "off" { "" } else { p.get("reason").and_then(Value::as_str).unwrap_or_default() }
}

fn builtin(p: &Value, l: &Look) -> El {
    let why = why(p);
    line(s(p, "id"), None, &called(p), why, vec![toggle(p, l)], l)
}

fn yours(p: &Value, l: &Look) -> El {
    let (id, name) = (s(p, "id").to_owned(), called(p));
    let trusted = p.get("trusted") == Some(&Value::Bool(true));
    let list: Vec<String> =
        p.get("permissions").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(may).collect();
    let asks = if list.is_empty() { "It asks for nothing beyond showing itself".to_owned() } else { format!("It may {}", list.join(", ")) };
    let says = if trusted { "Trusted: it runs with your files, keys and network".to_owned() } else { asks };
    let why = why(p);
    let (a, b, n, n2) = (id.clone(), id.clone(), name.clone(), name.clone());
    let trust = act("trust", if trusted { "Take trust back" } else { "Trust it" }, l).on_press(move |s: &mut App| {
        let id = a.clone();
        if trusted {
            return s.act("plugins.trust", json!({ "id": id, "trusted": false }), "It runs fenced in again", &AGAIN);
        }
        let note = "It then runs as a program of its own: it can read and change your files, use your keys and reach the network. Only trust one whose code you know.";
        s.sure(&format!("Trust {n}?"), note, "Trust it", move |s| s.act("plugins.trust", json!({ "id": id, "trusted": true }), "Trusted", &AGAIN));
    });
    let off = icon_button("rm", &icons::X, &format!("Remove {name}"), l).on_press(move |s: &mut App| {
        let id = b.clone();
        s.sure(
            &format!("Remove {n2}?"),
            "What it changed goes back to how wisp was. Its own folder stays where it is.",
            "Remove",
            move |s| {
                s.act("plugins.uninstall", json!({ "id": id }), "Removed", &AGAIN);
            },
        );
    });
    let c = col().key(format!("of-{id}")).w_full().child(line(
        &id,
        None,
        &format!("{name} {}", s(p, "version")),
        &says,
        vec![trust, toggle(p, l), off],
        l,
    ));
    if why.is_empty() { c } else { c.child(words("why", why.to_owned(), theme::ROW, l.t.bad).selectable(true).pb(8.0)) }
}

pub fn sends(app: &App, l: &Look) -> El {
    let v = app.rows_of("telemetry.state").next().map_or(&Value::Null, |x| x.1);
    let on = v.get("setting") == Some(&Value::Bool(true));
    let blocked = v.get("blocked") == Some(&Value::Bool(true));
    let says = if blocked {
        "Off: this computer's own settings say so"
    } else {
        "Agent, model, timings and cleaned-up errors. Never your words, paths or code"
    };
    let sw = if blocked {
        note("Off", l)
    } else {
        switch("stats", "Anonymous usage", on, l).on_press(move |s: &mut App| s.act("telemetry.set", json!({ "on": !on }), "", &[]))
    };
    let mut rows = vec![super::settings::setting("stats", "Anonymous usage", says, sw, l)];
    if v.get("feedback") != Some(&Value::Bool(false)) {
        rows.push(super::settings::setting(
            "tell",
            "Tell us",
            "A bug, or something you wish wisp did",
            button("feedback", "Write to us", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.feedback(false, tx)),
            l,
        ));
    }
    part("What wisp sends", Vec::new(), rows, l)
}

#[cfg(test)]
mod tests {
    use super::may;

    #[test]
    fn a_permission_is_said_in_words() {
        let is = [
            ("proc:exec{bin:gh}", "run gh on this computer"),
            ("net:connect", "reach any address"),
            ("fs:write{path:~/notes}", "change files in ~/notes"),
            ("runtime:read", "read your runtime"),
        ];
        for (p, w) in is {
            assert_eq!(may(p), w);
        }
    }
}
