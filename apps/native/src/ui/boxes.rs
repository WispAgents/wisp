//! A task whose sandbox is coming up: its line in the list and its page. And what every sandbox gets, in Settings.

use rune::{El, PopupItem, PopupMenu, col, el, row, text, text_input};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, line, part, quiet};
use super::{Look, button, column, header, ic, icon_button, words};
use crate::boxes::{At, steps};
use crate::icons;
use crate::state::{App, Page};
use crate::theme;

/// The ones starting, over the tasks in the list.
#[must_use]
pub fn lines(app: &App, row_h: f32, l: &Look) -> Option<El> {
    let list = app.starting();
    if list.is_empty() {
        return None;
    }
    let mut c = col().key("starting").w_full().mt(8.0).shrink_by(0.0);
    for (id, v) in list {
        let (go, menu, failed) = (id.to_owned(), id.to_owned(), s(v, "state") == "failed");
        let on = app.page == Page::Launch(id.to_owned());
        let dot = |c: rune::Color| el().size(16.0, 16.0).center().child(el().size(8.0, 8.0).radius(4.0).fill(c));
        let (mark, says) = match s(v, "state") {
            "failed" => (dot(l.t.bad), "Didn't start"),
            "signin" => (dot(l.t.ask), "Sign in"),
            _ => (el().size(16.0, 16.0).center().child(super::ring(12.0, l)), "Sandbox"),
        };
        let mut r = row()
            .key(format!("start-{id}"))
            .role("button")
            .label(format!("{}, {says}", s(v, "title")))
            .focusable(true)
            .w_full()
            .h(row_h)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(theme::round(8.0))
            .child(mark)
            .child(text(s(v, "title").to_owned()).font(theme::row()).color(l.t.ink).truncate().grow(1.0).min_w(0.0))
            .child(text(says).font(theme::small()).color(l.t.mut_).nowrap())
            .on_press(move |s: &mut App| s.go(Page::Launch(go.clone())))
            .on_secondary_press(move |_: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| {
                let mut m = PopupMenu::new();
                if failed {
                    m = m.item(PopupItem::new("again", "Try again"));
                }
                m = m.item(PopupItem::new("drop", if failed { "Dismiss" } else { "Cancel" }).destructive(!failed));
                let id = menu.clone();
                tx.popup_menu(m, at, move |s: &mut App, picked, _| match picked {
                    Some("again") => s.retry_launch(&id),
                    Some("drop") => s.drop_launch(&id),
                    _ => {}
                });
            });
        r = if on { r.fill(l.t.hov) } else { r.my(1.0).hover_fill(l.t.hov) };
        c = c.child(r);
    }
    Some(c)
}

/// Its page, until the task's own.
#[must_use]
pub fn page(app: &App, id: &str, l: &Look) -> El {
    let Some(v) = app.launch_row(id) else {
        let c = col()
            .w_full()
            .pt(40.0)
            .gap(12.0)
            .child(words("gone", "This one is no longer starting", theme::title(), l.t.ink))
            .child(button("home", "New task", false, l).self_start().on_press(|s: &mut App| s.go(Page::New)));
        return col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("launch", c, l));
    };
    let state = s(v, "state");
    let tail = v.pointer("/setup/tail").and_then(Value::as_str).filter(|_| v.pointer("/setup/ok") == Some(&Value::Bool(false)));
    let says = match state {
        "signin" => "It waits for you to sign in to Claude.",
        "failed" => "The sandbox didn't start.",
        "started" if tail.is_some() => "The task started, but your project's .wisp/sandbox.sh failed.",
        _ => "About half a minute. You can leave: it's in your list, and the task opens here once it's ready.",
    };
    let mut c = col()
        .w_full()
        .pt(24.0)
        .child(words("line", s(v, "title").to_owned(), theme::title(), l.t.ink))
        .child(words("sub", says, theme::body(), l.t.mut_).mt(6.0));
    if state == "signin" {
        c = c.child(sign_in(app, l).mt(24.0));
    }
    if let Some(t) = tail {
        c = c.child(output("tail", t, l).mt(20.0));
    } else {
        c = c.child(col().key("steps").w_full().mt(24.0).gap(2.0).children(steps(v).into_iter().map(|(name, at)| step(&name, at, l))));
    }
    if state == "failed" {
        c = c.child(output("why", s(v, "error"), l).mt(16.0));
    }
    let (a, b, task) = (id.to_owned(), id.to_owned(), s(v, "task").to_owned());
    let mut foot = row().mt(24.0).gap(8.0);
    if tail.is_some() {
        foot = foot.child(button("open", "Open the task", true, l).on_press(move |s: &mut App| {
            if s.task(&task).is_some() {
                s.go(Page::Task(task.clone()));
            } else {
                s.say("Its computer is still waking".to_owned());
            }
        }));
    } else {
        if state == "failed" {
            foot = foot.child(button("again", "Try again", true, l).on_press(move |s: &mut App| s.retry_launch(&a)));
        }
        let name = if state == "failed" { "Dismiss" } else { "Cancel" };
        foot = foot.child(button("drop", name, false, l).on_press(move |s: &mut App| s.drop_launch(&b)));
    }
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("launch", c.child(foot), l))
}

/// What something printed, as it printed it, never taller than the page.
fn output(key: &str, words: &str, l: &Look) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .max_h(300.0)
        .px(12.0)
        .py(12.0)
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .scroll(rune::ScrollSpec::default())
        .child(text(words.trim().to_owned()).font(theme::small().mono()).color(l.t.ink).wrap().w_full().selectable(true))
}

fn step(name: &str, at: At, l: &Look) -> El {
    let mark = match at {
        At::Done => ic(&icons::CHECK, 16.0, l.t.fin),
        At::Now => super::ring(13.0, l),
        At::Failed => ic(&icons::X, 14.0, l.t.bad),
        At::Next => el().size(7.0, 7.0).radius(3.5).fill(l.t.line),
    };
    let c = if at == At::Next { l.t.mut_ } else { l.t.ink };
    row()
        .key(format!("step-{name}"))
        .w_full()
        .h(32.0)
        .gap(12.0)
        .center_y()
        .child(el().size(16.0, 16.0).center().child(mark))
        .child(text(name.to_owned()).font(theme::row()).color(c).nowrap())
}

/// Claude's sign-in for sandboxes: its page in your browser, and the code it may show.
fn sign_in(app: &App, l: &Look) -> El {
    let v = app.box_login().cloned().unwrap_or(Value::Null);
    let c = col().key("box-login").w_full().gap(12.0);
    match s(&v, "state") {
        "waiting" => c.child(row().gap(8.0).center_y().child(super::ring(13.0, l)).child(small("Starting Claude's sign-in", l))),
        "saving" => c.child(row().gap(8.0).center_y().child(super::ring(13.0, l)).child(small("Signing in", l))),
        "link" => {
            let url = s(&v, "link").to_owned();
            let none = rune::TextEdit::new("");
            let e = app.typing.get("box-code").unwrap_or(&none);
            let code = row()
                .w_full()
                .max_w(460.0)
                .gap(8.0)
                .center_y()
                .child(
                    el().grow(1.0).min_w(0.0).h(l.tall(32.0)).px(12.0).center_y().radius(theme::round(8.0)).fill(l.t.up).child(
                        text_input(e, theme::row())
                            .single_line()
                            .key("box-in")
                            .label("The code")
                            .placeholder("Paste its code here", l.t.mut_)
                            .color(l.t.ink)
                            .w_full()
                            .on_edit(|s: &mut App| s.typing.entry("box-code".to_owned()).or_insert_with(|| rune::TextEdit::new("")))
                            .on_submit(|s: &mut App, _: &mut rune::Tx| s.box_code()),
                    ),
                )
                .child(button("box-send", "Continue", true, l).on_press(App::box_code));
            c.child(small("Approve it in your browser, and it goes on by itself. If the page shows a code, bring it back here.", l))
                .child(code)
                .child(act("box-open", "Open the page again", l).ml(-8.0).self_start().on_press(move |_: &mut App, tx: &mut rune::Tx| {
                    let _ = tx.open_url(&url);
                }))
        }
        other => {
            let c = if other == "failed" {
                let why = if s(&v, "error").is_empty() { "That didn't sign in." } else { s(&v, "error") };
                c.child(words("why", why.to_owned(), theme::row(), l.t.bad))
            } else {
                c
            };
            let name = if other == "failed" { "Try again" } else { "Sign in to Claude" };
            c.child(button("box-login-go", name, true, l).self_start().on_press(App::box_sign_in))
        }
    }
}

fn small(say: &str, l: &Look) -> El {
    text(say.to_owned()).font(theme::row()).color(l.t.mut_).wrap().w_full().shrink()
}

/// What every sandbox starts with: Claude's sign-in and your variables.
#[must_use]
pub fn gets(app: &App, l: &Look) -> Option<El> {
    let v = app.got("boxes");
    if v.get("enabled") != Some(&Value::Bool(true)) {
        return None;
    }
    let all = |k: &str| v.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    let signed = all("logins").any(|x| x == "claude");
    let going = app.box_login().is_some_and(|x| !matches!(s(x, "state"), "" | "done"));
    let right = if signed {
        act("box-out", "Sign out", l).on_press(|s: &mut App| {
            s.sure("Sign Claude out of your sandboxes?", "The next one asks you to sign in again.", "Sign out", App::box_sign_out);
        })
    } else if going {
        el()
    } else {
        button("box-login-go", "Sign in", false, l).on_press(App::box_sign_in)
    };
    let mut rows = vec![line(
        "box-claude",
        crate::logos::of("claude", &l.t).map(|(i, c)| ic(i, 20.0, c)),
        "Claude",
        if signed { "Signed in for every sandbox" } else { "Sign in once, for every sandbox. Other agents sign in inside theirs" },
        vec![right],
        l,
    )];
    if going && !signed {
        rows.push(el().w_full().pl(32.0).pb(8.0).child(sign_in(app, l)));
    }
    for name in all("env") {
        let (a, b) = (name.to_owned(), name.to_owned());
        rows.push(line(
            &format!("var-{name}"),
            Some(ic(&icons::SHIELD, 20.0, l.t.mut_)),
            name,
            "A variable in every sandbox",
            vec![icon_button(&format!("var-off-{name}"), &icons::X, &format!("Remove {name}"), l).on_press(move |s: &mut App| {
                let b = b.clone();
                s.sure(&format!("Remove {a}?"), "New sandboxes start without it.", "Remove", move |s| {
                    s.act("sandbox.env", json!({ "key": b, "value": "" }), "Removed", &["boxes"]);
                });
            })],
            l,
        ));
    }
    let add = button("box-var", "Add a variable", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.box_var(tx));
    let used = v.get("used").and_then(Value::as_u64).zip(v.get("limit").and_then(Value::as_u64)).filter(|x| x.0 >= x.1);
    if let Some((_, most)) = used {
        rows.push(quiet(&format!("You have {most}, the most this grid keeps. Delete one to start another."), l));
    }
    Some(part("What every sandbox starts with", vec![add], rows, l))
}
