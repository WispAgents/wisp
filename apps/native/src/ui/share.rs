//! Sharing on screen: the card with a task's links, what a guest sent over the prompt box, and a link someone sent you.

use rune::{El, col, el, row, text, text_input};
use serde_json::Value;
use wisp_view::model::s;

use super::desk::act;
use super::{Look, button, ic, icon_button, words, wrong};
use crate::icons;
use crate::settings::Part;
use crate::share::{Sent, Sharing, ends_in, goes, guest_key, hidden, live, share_key};
use crate::state::{App, Page, now_ms};
use crate::theme;

pub fn view(app: &App, l: &Look) -> El {
    let Some(x) = app.share_open() else { return el() };
    let kinds = [("copy".to_owned(), "A link to it".to_owned()), ("live".to_owned(), "Live, for one guest".to_owned())];
    let now = if x.live { "live" } else { "copy" };
    let pick = super::settings::segments("share-kind", &kinds, now, l, |s: &mut App, v: &str| {
        if let Some(x) = &mut s.sharing {
            (x.live, x.stopping) = (v == "live", false);
            x.bad.clear();
            x.said.clear();
        }
    });
    let body = if x.live { guest(app, x, l) } else { link(app, x, l) };
    let c = col().w_full().gap(16.0).child(row().child(pick)).child(body);
    let name = app.task(&x.task).map_or("this", |t| s(t, "title"));
    super::desk::card(&format!("Share \u{201c}{name}\u{201d}"), 560.0, c, |s: &mut App| (s.card, s.sharing) = (None, None), l)
}

fn sign_in(l: &Look) -> El {
    col()
        .w_full()
        .gap(12.0)
        .child(words("why", "Links live on a wisp Grid. Sign in to one first, then share.", theme::row(), l.t.ink))
        .child(row().child(button("share-in", "Sign in", true, l).on_press(|s: &mut App| {
            (s.card, s.sharing) = (None, None);
            s.go(Page::Settings(Part::Grid));
        })))
}

/// A line with its name on the left and what answers it on the right.
fn line(name: &str, hint: &str, right: El, l: &Look) -> El {
    // a phone has no room for the two beside each other; a switch always fits
    if l.phone && hint.is_empty() {
        return col().w_full().gap(8.0).child(text(name.to_owned()).font(theme::row()).color(l.t.ink)).child(right.self_start());
    }
    row()
        .w_full()
        .gap(16.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(text(name.to_owned()).font(theme::row()).color(l.t.ink))
                .children((!hint.is_empty()).then(|| words("hint", hint, theme::small(), l.t.mut_))),
        )
        .child(right)
}

fn address(url: &str, l: &Look) -> El {
    let own = url.to_owned();
    row()
        .key("share-url")
        .w_full()
        .pl(12.0)
        .pr(4.0)
        .h(if l.finger { 44.0 } else { 40.0 })
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .child(text(url.to_owned()).font(theme::CODE).color(l.t.ink).selectable(true).truncate().grow(1.0).min_w(0.0))
        .child(act("share-copy", "Copy", l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
            tx.copy(own.clone());
            if let Some(x) = &mut s.sharing {
                "Copied".clone_into(&mut x.said);
            }
        }))
        // the phone's own sheet: a message, a note, another app
        .children(crate::pocket::is().then(|| {
            let own = url.to_owned();
            act("share-out", "Send\u{2026}", l).on_press(move |s: &mut App| {
                let of = s
                    .sharing
                    .as_ref()
                    .and_then(|x| s.task(&x.task))
                    .map_or_else(String::new, |t| wisp_view::model::s(t, "title").to_owned());
                s.share_out(&of, "", &own);
            })
        }))
}

/// The one thing to do: its word, and what it does.
type Go = (&'static str, fn(&mut App));

/// Stop on the left, the one thing to do on the right, and what happened between them.
fn foot(x: &Sharing, shared: bool, go: Option<Go>, l: &Look) -> El {
    let mut r = row().w_full().gap(8.0).center_y();
    if shared {
        let (name, ink) = if x.stopping { ("Stop it now?", l.t.bad) } else { ("Stop sharing", l.t.mut_) };
        r = r.child(
            super::pressable("share-stop", name, false, l).child(text(name).font(theme::row_b()).color(ink)).on_press(App::share_stop),
        );
    }
    r = r.child(if x.bad.is_empty() {
        text(x.said.clone()).key("share-said").role("status").font(theme::row()).color(l.t.mut_).wrap().grow(1.0).min_w(0.0)
    } else {
        wrong("share-said", x.bad.clone(), l).grow(1.0).min_w(0.0)
    });
    if let Some((name, does)) = go {
        r = r.child(if x.busy {
            super::pressable("share-go", name, true, l).opacity(0.6).child(text(name.to_owned()).font(theme::row_b()).color(l.t.bg))
        } else {
            // a new guest link ends the one they have: not the thing to press first
            button("share-go", name, name != "New link", l).on_press(does)
        });
    }
    r
}

fn link(app: &App, x: &Sharing, l: &Look) -> El {
    let key = share_key(&x.task);
    if let Some(say) = app.unread(&key) {
        return super::desk::unread(app, &key, &say, l);
    }
    let p = app.got(&key);
    let made = p.get("shared").filter(|v| !v.is_null());
    if made.is_none() && p.get("targets").and_then(Value::as_array).is_none_or(Vec::is_empty) {
        return sign_in(l);
    }
    let locked = app.share_locked(x);
    let who = [("any".to_owned(), "Anyone with it".to_owned()), ("pass".to_owned(), "Only with a passkey".to_owned())];
    let who = super::settings::segments("share-who", &who, if locked { "pass" } else { "any" }, l, |s: &mut App, v: &str| {
        s.share_locks(v == "pass");
    });
    let mut c = col().w_full().gap(16.0);
    if let Some(m) = made {
        c = c.child(address(s(m, "url"), l));
    }
    c = c.child(line("Who can open it", "", who, l));
    if locked {
        let kept = made.is_some_and(|m| m.get("locked") == Some(&Value::Bool(true)));
        let field = text_input(&x.key, theme::CODE)
            .single_line()
            .key("share-key")
            .label("Passkey")
            .placeholder(if kept { "As it was. Type another to change it" } else { "Passkey" }, l.t.mut_)
            .color(l.t.ink)
            .w_full()
            .on_edit_opt(|s: &mut App| s.sharing.as_mut().map(|x| &mut x.key))
            .on_submit(|s: &mut App, _: &mut rune::Tx| s.share_go());
        c = c.child(el().w_full().px(12.0).py(8.0).radius(theme::round(8.0)).fill(l.t.up).child(field));
    }
    let has_work = p.get("work").is_some_and(|w| !w.is_null());
    if has_work {
        let on = super::settings::switch("share-work", "Its answers too", x.work, l).on_press(|s: &mut App| {
            if let Some(x) = &mut s.sharing {
                x.work = !x.work;
            }
        });
        c = c.child(line("Its answers too", "And the names of the files it changed, never what's in them", on, l));
    }
    let out = hidden(p, x.work);
    let mut goes_ = col().w_full().gap(4.0).child(words("goes", format!("{} will be in it.", goes(p, x.work)), theme::row(), l.t.mut_));
    if !out.is_empty() {
        let all: Vec<String> = out
            .iter()
            .take(4)
            .map(|(k, was, n)| {
                let k = lower_first(k);
                let k = if was.is_empty() { k } else { format!("{k} ({was})") };
                if *n > 1 { format!("{k}, {n} times") } else { k }
            })
            .collect();
        let more = if out.len() > 4 { format!("; and {} more", out.len() - 4) } else { String::new() };
        goes_ = goes_.child(words("hides", format!("Taken out first: {}{more}.", all.join("; ")), theme::row(), l.t.mut_));
    }
    c.child(goes_).child(foot(x, made.is_some(), Some((if made.is_some() { "Update it" } else { "Make the link" }, App::share_go)), l))
}

fn lower_first(w: &str) -> String {
    let mut c = w.chars();
    c.next().map_or_else(String::new, |f| f.to_lowercase().chain(c).collect())
}

fn guest(app: &App, x: &Sharing, l: &Look) -> El {
    let what = "They watch this task as it happens, in one browser, with no account, for 24 hours. What they send waits here until you send it on.";
    let mut c = col().w_full().gap(16.0);
    if app.conf("share.guestLinks").as_bool() != Some(true) {
        return c.child(words("what", what, theme::row(), l.t.ink)).child(line(
            "Guest links are off",
            "",
            button("guests-on", "Turn them on", true, l).on_press(App::guests_on),
            l,
        ));
    }
    let key = guest_key(&x.task);
    if let Some(say) = app.unread(&key) {
        return c.child(super::desk::unread(app, &key, &say, l));
    }
    let v = app.got(&key);
    let link = v.get("link").filter(|k| live(k, now_ms()));
    if let Some(k) = link {
        let ends = ends_in(k.get("expiresAt").and_then(Value::as_i64).unwrap_or(0), now_ms());
        let opened = app.guest_of(&x.task).or(Some(k)).and_then(|k| k.get("openedAt")).is_some_and(Value::is_i64);
        let say = if opened { format!("They opened it. {ends}.") } else { format!("Nobody opened it yet. {ends}.") };
        return c
            .child(address(s(k, "url"), l))
            .child(words("state", say, theme::row(), l.t.ink))
            .child(words("what", "It opens in one browser. A new link ends this one.", theme::row(), l.t.mut_))
            .child(foot(x, true, Some(("New link", App::guest_go)), l));
    }
    c = c.child(words("what", what, theme::row(), l.t.ink));
    let needs = s(v, "needs");
    if needs.is_empty() {
        c.child(foot(x, false, Some(("Make the link", App::guest_go)), l))
    } else if app.got(&share_key(&x.task)).get("targets").and_then(Value::as_array).is_some_and(|t| !t.is_empty()) {
        // signed in, but this computer isn't reachable through the grid
        c.child(words(
            "needs",
            "A guest reaches this task through your wisp Grid, so this computer has to be on it.",
            theme::row(),
            l.t.mut_,
        ))
        .child(foot(x, false, Some(("Put it on the grid", App::share_reach)), l))
    } else {
        c.child(words("needs", needs.to_owned(), theme::row(), l.t.mut_)).child(row().child(
            button("share-in", "Sign in", true, l).on_press(|s: &mut App| {
                (s.card, s.sharing) = (None, None);
                s.go(Page::Settings(Part::Grid));
            }),
        ))
    }
}

/// A line over the prompt box, as wide as it.
pub fn over(key: String, l: &Look) -> El {
    row().key(key).w_full().pl(16.0).pr(8.0).py(6.0).mb(6.0).gap(8.0).center_y().radius(theme::round(12.0)).fill(l.t.up)
}

/// A line over the box that asks: its words beside its buttons, or over them where the two have no room side by side.
pub fn asking(key: String, head: El, says: El, buttons: Vec<El>, l: &Look) -> El {
    if super::blocks::wide(l) >= 540.0 {
        return over(key, l).child(head).child(says.grow(1.0).min_w(0.0)).children(buttons);
    }
    // with little height the buttons share the first line, so all of it is seen at once
    if l.free() < 420.0 && !l.phone {
        let first = row().w_full().gap(8.0).center_y().child(head).child(el().grow(1.0)).children(buttons);
        return col()
            .key(key)
            .w_full()
            .px(12.0)
            .pt(4.0)
            .pb(12.0)
            .mb(6.0)
            .radius(theme::round(12.0))
            .fill(l.t.up)
            .child(first)
            .child(says.w_full());
    }
    let words = col().w_full().gap(4.0).child(head).child(says.w_full());
    let acts = row().w_full().gap(8.0).justify_end().children(buttons);
    col().key(key).w_full().px(12.0).py(12.0).mb(6.0).gap(12.0).radius(theme::round(12.0)).fill(l.t.up).child(words).child(acts)
}

/// What a guest sent, each waiting for you.
pub fn asks(app: &App, id: &str, l: &Look) -> Vec<El> {
    app.guest_asks(id)
        .into_iter()
        .map(|(ask, say)| {
            let does = |key: &str, name: &str, main: bool, send: bool| {
                let (task, ask) = (id.to_owned(), ask.clone());
                button(&format!("{key}-{ask}"), name, main, l).on_press(move |s: &mut App| s.guest_says(&task, &ask, send))
            };
            asking(
                format!("guest-{ask}"),
                text("Guest").font(theme::row_b()).color(l.t.mut_).nowrap(),
                text(say.clone()).font(theme::row()).color(l.t.ink).wrap_anywhere().max_lines(3),
                vec![does("guest-no", "Dismiss", false, false), does("guest-yes", "Send", true, true)],
                l,
            )
        })
        .collect()
}

/// The task's bar while a guest can watch it.
pub fn watched(app: &App, id: &str, l: &Look) -> Option<El> {
    let k = app.guest_of(id)?;
    let ends = ends_in(k.get("expiresAt").and_then(Value::as_i64).unwrap_or(0), now_ms()).to_lowercase();
    let own = id.to_owned();
    let label = format!("A guest can watch this. It {ends}");
    Some(icon_button("guest-live", &icons::GLOBE, &label, l).help(label.clone()).on_press(move |s: &mut App| s.share(&own, true)))
}

/// The link in the new task's box, opened: who sent it, what it asks, and what to do with it.
pub fn sent(app: &App, x: &Sent, l: &Look) -> El {
    let c = col().key("sent").w_full().px(16.0).py(12.0).mb(8.0).gap(8.0).radius(theme::round(12.0)).fill(l.t.up).border(1.0, l.t.line);
    if x.busy && x.got.is_none() {
        return c.child(row().gap(8.0).center_y().child(text("Opening the link").font(theme::row()).color(l.t.mut_)));
    }
    if x.locked {
        let field = text_input(&x.key, theme::row())
            .single_line()
            .secure()
            .key("sent-key")
            .label("Passkey")
            .placeholder("The passkey they gave you", l.t.mut_)
            .color(l.t.ink)
            .w_full()
            .on_edit_opt(|s: &mut App| s.sent.as_mut().map(|x| &mut x.key))
            .on_submit(|s: &mut App, _: &mut rune::Tx| s.fetch_sent());
        let bad = (!x.bad.is_empty()).then(|| wrong("bad", x.bad.clone(), l));
        return c
            .child(text("This task opens with a passkey").font(theme::strong()).color(l.t.ink))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(el().grow(1.0).min_w(0.0).px(12.0).py(8.0).radius(theme::round(8.0)).fill(l.t.bg).child(field))
                    .child(button("sent-open", "Open", true, l).on_press(App::fetch_sent)),
            )
            .children(bad);
    }
    let Some(got) = &x.got else {
        return c.child(text("That link doesn't open").font(theme::strong()).color(l.t.ink)).child(words(
            "bad",
            x.bad.clone(),
            theme::row(),
            l.t.mut_,
        ));
    };
    let b = got.get("content").cloned().unwrap_or_default();
    if b.get("wispTask").is_none() {
        return c
            .child(
                text(got.pointer("/card/title").and_then(Value::as_str).unwrap_or("Something shared").to_owned())
                    .font(theme::strong())
                    .color(l.t.ink),
            )
            .child(words("bad", "This link holds something else than a task. Open it in the browser.", theme::row(), l.t.mut_));
    }
    let from = got
        .pointer("/card/owner/name")
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| b.pointer("/from/name").and_then(Value::as_str).unwrap_or("Someone"));
    let who = if got.get("verified") == Some(&Value::Bool(true)) {
        format!("From {from}")
    } else {
        format!("Says it's from {from}, but its signature doesn't match")
    };
    let asks = crate::share::asked(got);
    let does = row()
        .w_full()
        .gap(8.0)
        .mt(4.0)
        .child(button("sent-use", "Use its words", true, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.use_sent(tx)))
        .child(button("sent-keep", "Import as a task", false, l).on_press(App::keep_sent));
    let bare = s(&b, "level") == "spec";
    let missing: Vec<&str> = b
        .get("needs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|n| n.strip_prefix("harness:"))
        .filter(|h| !app.agents.iter().any(|a| a.id == *h))
        .collect();
    c.child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(text(s(&b, "title").to_owned()).font(theme::strong()).color(l.t.ink).truncate().shrink())
            .child(ic(&icons::GLOBE, 14.0, l.t.mut_))
            .child(text(who).font(theme::row()).color(l.t.mut_).truncate().shrink()),
    )
    .children((!asks.is_empty()).then(|| text(asks).key("sent-asks").font(theme::row()).color(l.t.ink).wrap().w_full().max_lines(4)))
    .children(missing.first().map(|h| {
        words("missing", format!("It ran on {}, which isn't here. Yours will do it.", app.named(h, "").0), theme::row(), l.t.mut_)
    }))
    .children(bare.then(|| words("bare", "Its answers weren't shared, only what was asked.", theme::row(), l.t.mut_)))
    .child(does)
}
