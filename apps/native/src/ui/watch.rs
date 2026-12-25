//! What an agent shows while it works, beside its task: what it says it's doing, its page, and how to run it yourself.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, icon_button, words};
use crate::icons;
use crate::state::App;
use crate::theme;

/// `localhost:5173/settings`
fn short(url: &str) -> &str {
    url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/')
}

/// A line to paste in a terminal, wherever it's open.
fn line(run: &Value) -> String {
    let (cwd, cmd) = (s(run, "cwd"), s(run, "command"));
    if cwd.is_empty() {
        return cmd.to_owned();
    }
    let plain = cwd.chars().all(|c| c.is_ascii_alphanumeric() || "_./~-".contains(c));
    let cwd = if plain { cwd.to_owned() } else { format!("'{}'", cwd.replace('\'', "'\\''")) };
    format!("cd {cwd} && {cmd}")
}

pub fn view(app: &App, l: &Look) -> El {
    let Some(w) = app.watched() else { return words("none", "It shows nothing now.", theme::row(), l.t.mut_).px(20.0) };
    let closed = w.get("closed").and_then(Value::as_bool) == Some(true);
    let busy = !closed && app.task(app.draft_key()).is_some_and(|t| matches!(s(t, "state"), "running" | "waiting"));
    let said = match s(w, "caption") {
        "" if closed => "Finished",
        "" if busy => "Working",
        "" => "Stopped",
        t => t,
    };
    let mut top = row().w_full().min_h(32.0).px(20.0).gap(8.0).center_y();
    if busy {
        top = top.child(super::at_work(13.0, l));
    }
    top = top.child(text(said.to_owned()).key("said").font(theme::row()).color(l.t.ink).truncate().grow(1.0).min_w(0.0));
    let url = s(w, "url").to_owned();
    if !url.is_empty() {
        let to = url.clone();
        top = top.child(text(short(&url).to_owned()).font(theme::CODE).color(l.t.mut_).truncate().shrink()).child(
            icon_button("watch-out", &icons::OPEN, "Open in the browser", l).help("Open in the browser").on_press(move |s: &mut App| {
                let id = s.draft_key().to_owned();
                s.go_out(&id, &to);
            }),
        );
    }
    let page = match &app.watch {
        Some(x) if !x.wrong.is_empty() => col().grow(1.0).w_full().px(20.0).child(words("wrong", x.wrong.clone(), theme::row(), l.t.mut_)),
        Some(crate::watch::Watch { web: Some(web), .. }) => {
            el().key("watch-page").grow(1.0).min_h(0.0).w_full().native_view(&web.slot).on_layout(|s: &mut App, _: [f32; 4]| {
                if let Some(w) = &s.waker {
                    w();
                }
            })
        }
        _ => el().grow(1.0),
    };
    let mut c = col().key("watch").grow(1.0).min_h(0.0).w_full().gap(8.0).child(top).child(page);
    if let Some(r) = w.get("run").filter(|r| !s(r, "command").is_empty()) {
        let cmd = line(r);
        let mut run = col().w_full().px(20.0).py(8.0).gap(4.0).child(text("Run it yourself").font(theme::small()).color(l.t.mut_)).child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(text(s(r, "command").to_owned()).font(theme::CODE).color(l.t.ink).truncate().grow(1.0).min_w(0.0))
                .child(
                    icon_button("watch-copy", &icons::COPY, "Copy the command", l)
                        .help("Copy the command")
                        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(cmd.clone(), "the command", tx)),
                ),
        );
        if !s(r, "note").is_empty() {
            run = run.child(words("note", s(r, "note").to_owned(), theme::small(), l.t.mut_));
        }
        c = c.child(run);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::{line, short};
    use serde_json::json;

    #[test]
    fn the_command_goes_to_its_folder_first() {
        assert_eq!(line(&json!({ "command": "npm run dev", "cwd": "/a/b" })), "cd /a/b && npm run dev");
        assert_eq!(line(&json!({ "command": "x", "cwd": "/a b/it's" })), "cd '/a b/it'\\''s' && x");
        assert_eq!(short("http://localhost:5173/a/"), "localhost:5173/a");
    }
}
