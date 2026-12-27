//! The box over your other apps (ADR-0274): what goes with it, your words, and what it runs on.

use rune::{El, Key, col, el, row, text, text_input};
use wisp_view::model::s;

use super::{Look, home, ic, icon_button};
use crate::anywhere::{DONE, FIELD, How, KEY};
use crate::icons;
use crate::state::App;
use crate::theme;

/// The menu bar's window: what needs you with its answers, what's at work, what finished, and a new task.
pub fn tray(app: &App, cx: &mut rune::Cx<App>) -> El {
    let l = &look(app, cx);
    let t = &l.t;
    let need = home::needs(app);
    let cards = need.iter().map(|(id, x)| home::card(app, id, x, l));
    let works = home::working(app).into_iter().chain(home::finished(app).into_iter().take(DONE)).map(|(id, x)| {
        let to = id.clone();
        let logo = crate::logos::of(s(x, "agent"), t).map(|(i, c)| ic(i, 14.0, c));
        row()
            .key(format!("tray-{id}"))
            .role("button")
            .focusable(true)
            .w_full()
            .h(40.0)
            .px(8.0)
            .gap(12.0)
            .center_y()
            .radius(theme::round(8.0))
            .hover_fill(t.hov)
            .label(super::aloud(x, s(x, "title")))
            .child(super::dot_of(app, id, x, l))
            .child(text(s(x, "title").to_owned()).font(theme::row()).color(t.ink).grow(1.0).min_w(0.0).truncate())
            .children(logo)
            .child(row().min_w(30.0).justify_end().shrink_by(0.0).child(super::when(x, l)))
            .on_press(move |a: &mut App| a.go(crate::state::Page::Task(to.clone())))
    });
    let none = need.is_empty().then(|| text("Nothing needs you").font(theme::row()).color(t.mut_));
    let new = row()
        .key("tray-new")
        .role("button")
        .label("New task")
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h(44.0)
        .px(12.0)
        .center_y()
        .radius(theme::round(12.0))
        .fill(t.up)
        .hover_fill(t.hov)
        .child(text("What should get done?").font(theme::row()).color(t.mut_).grow(1.0))
        .child(text("\u{2325}W").font(theme::small()).color(t.mut_).nowrap())
        .on_press(App::tray_to_box);
    let call = call(app, "tray-call", l).map(|c| c.h(44.0).px(12.0).radius(theme::round(12.0)).fill(t.up));
    let list =
        col().w_full().grow(1.0).min_h(0.0).gap(8.0).scroll(rune::ScrollSpec::default()).children(none).children(cards).children(works);
    frame("tray", "wisp", l).child(list).child(row().w_full().gap(8.0).shrink_by(0.0).child(new).children(call))
}

/// Calls the agent New task has picked, while you're on no call.
fn call(app: &App, key: &'static str, l: &Look) -> Option<El> {
    let t = &l.t;
    app.may_ring().then(|| {
        row()
            .key(key)
            .role("button")
            .label("Call")
            .focusable(true)
            .h(32.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .shrink_by(0.0)
            .radius(theme::round(8.0))
            .hover_fill(t.hov)
            .child(ic(&icons::CALL, 16.0, t.ink))
            .child(text("Call").font(theme::small_b()).color(t.ink).nowrap())
            .children(app.has_call_key().then(|| super::key_hint("\u{2325}C", l)))
            .on_press(|s: &mut App, tx: &mut rune::Tx| {
                s.anywhere_call(tx);
            })
    })
}

/// What became of what you sent, for a moment.
pub fn note(app: &App, cx: &mut rune::Cx<App>) -> El {
    let l = &look(app, cx);
    let t = &l.t;
    let all = row().key("anywhere-note").role("status").w_full().h_full().px(16.0).gap(12.0).center_y();
    let all = all.radius(12.0).fill(t.bg).border(1.0, t.line);
    let Some(n) = app.anywhere.note() else { return all };
    let mark = match n.how {
        How::Goes => super::at_work(12.0, l),
        How::Done => ic(&icons::CHECK, 16.0, t.fin),
        How::Failed => ic(&icons::X, 16.0, t.bad),
    };
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(n.says).font(theme::row_b()).color(t.ink).nowrap())
        .child(text(home::first_line(&n.under)).font(theme::small()).color(t.mut_).truncate());
    all.child(el().size(16.0, 16.0).center().shrink_by(0.0).child(mark)).child(words)
}

fn look(app: &App, cx: &mut rune::Cx<App>) -> Look {
    let k = app.drawn_at();
    cx.zoom(k);
    let (w, h) = cx.window_size();
    let (w, h) = (w / k, h / k);
    Look {
        t: app.worn[usize::from(app.dark.unwrap_or_else(|| cx.system_dark()))],
        phone: false,
        finger: crate::sys::finger(),
        rows: app.shape.rows,
        width: w,
        col: w - 32.0,
        most: None,
        side: 0.0,
        lead: 0.0,
        trail: 0.0,
        height: h,
        top: 0.0,
        clock: 0.0,
        bottom: 0.0,
    }
}

fn frame(key: &'static str, name: &'static str, l: &Look) -> El {
    let all = col().key(key).role("group").label(name).w_full().h_full().px(16.0).py(16.0).gap(12.0);
    all.radius(16.0).fill(l.t.bg).border(1.0, l.t.line)
}

pub fn view(app: &App, cx: &mut rune::Cx<App>) -> El {
    let l = &look(app, cx);
    frame("anywhere", "New task", l)
        .window_drag()
        .child(with_it(app, l))
        .child(col().w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).children(field(app, l)))
        .children(super::dictate::took(app, KEY, l))
        .child(super::dictate::bar(app, KEY, l.col, true, l).unwrap_or_else(|| under(app, l)))
}

fn with_it(app: &App, l: &Look) -> El {
    let t = &l.t;
    let files = app.files.get(KEY).into_iter().flatten().map(|f| {
        let n = f.n;
        let ink = if f.sent.is_some() { t.ink } else { t.mut_ };
        row()
            .key(format!("anywhere-file-{n}"))
            .h(32.0)
            .pl(12.0)
            .gap(4.0)
            .center_y()
            .radius(theme::round(8.0))
            .fill(t.up)
            .child(text(f.name.trim_end_matches(".png").to_owned()).font(theme::row()).color(ink).nowrap())
            .child(icon_button(&format!("anywhere-off-{n}"), &icons::X, "Take it off", l).on_press(move |s: &mut App| s.detach_in(KEY, n)))
    });
    let blind = app
        .anywhere
        .blind()
        .then(|| super::button("anywhere-allow", "Allow a picture of your window", false, l).on_press(App::allow_seeing));
    let add = icon_button("anywhere-add", &icons::PLUS, "Add a picture", l).on_press(App::anywhere_add);
    row().w_full().h(32.0).gap(8.0).center_y().children(files).children(blind).child(add)
}

fn field(app: &App, l: &Look) -> Option<El> {
    app.drafts.get(KEY).map(|d| {
        super::dictate::heard(text_input(d, theme::body()), app, KEY, l)
            .key(FIELD)
            .spellcheck(app.spells)
            .label("What should get done?")
            .placeholder("What should get done?".to_owned(), l.t.mut_)
            .color(l.t.ink)
            .w_full()
            .wrap()
            .on_edit_opt(|s: &mut App| s.drafts.get_mut(KEY))
            .on_input_paste(|s: &mut App, c: &rune::ClipboardContent, _: &mut rune::Tx| s.pasted_in(KEY, c))
            .on_input_key(|s: &mut App, e: &rune::KeyEvent, _: &mut rune::Tx| match &e.key {
                _ if e.is_command('z') && !e.mods.shift => s.untake(KEY),
                Key::Enter if e.mods.alt && s.pad_on() => {
                    s.anywhere_keep();
                    true
                }
                Key::Enter if !e.mods.shift => {
                    s.anywhere_send();
                    true
                }
                _ => false,
            })
    })
}

fn under(app: &App, l: &Look) -> El {
    let t = &l.t;
    let say = |w: String| text(w).font(theme::small()).color(t.mut_).nowrap();
    let (agent, _) = app.named(&app.pick.agent, &app.pick.model);
    let project = if app.pick.project.is_empty() { "No project".to_owned() } else { app.pick.project.clone() };
    let now = match () {
        () if app.anywhere.goes() && app.anywhere.keeps() => "Keeping it",
        () if app.anywhere.rings() => "Calling",
        () if app.anywhere.goes() => "Starting",
        () => "",
    };
    let pick = row()
        .key("anywhere-project")
        .role("button")
        .label("Project")
        .focusable(true)
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(t.hov)
        .min_w(0.0)
        .shrink_by(1.0)
        .child(ic(&icons::FOLDER, 14.0, t.mut_))
        .child(say(project).min_w(0.0).shrink_by(1.0).truncate())
        .on_press(App::anywhere_project);
    let empty = app.anywhere_words().is_empty();
    let send = el()
        .key("anywhere-send")
        .role("button")
        .label("Start the task")
        .focusable(true)
        .size(32.0, 32.0)
        .shrink_by(0.0)
        .radius(16.0)
        .center()
        .fill(if empty { t.line } else { t.main })
        .child(ic(&icons::UP, 16.0, if empty { t.mut_ } else { t.on_main }))
        .on_press(App::anywhere_send);
    let keep = app.pad_on().then(|| {
        row()
            .key("anywhere-keep")
            .role("button")
            .label("Keep on Pad")
            .focusable(true)
            .h(32.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .shrink_by(0.0)
            .radius(theme::round(8.0))
            .hover_fill(t.hov)
            .child(text("Keep on Pad").font(theme::small_b()).color(if empty { t.mut_ } else { t.ink }).nowrap())
            .child(super::key_hint("\u{2325}\u{21a9}", l))
            .on_press(App::anywhere_keep)
    });
    let mark = crate::logos::of(&app.pick.agent, t).map(|(i, c)| ic(i, 14.0, c));
    row()
        .w_full()
        .h(32.0)
        .gap(12.0)
        .center_y()
        .child(pick)
        .child(say(app.where_new()).shrink_by(0.0))
        .child(row().gap(8.0).center_y().shrink_by(0.0).children(mark).child(say(agent)))
        .child(el().grow(1.0))
        .child(say(now.to_owned()).shrink_by(0.0))
        .children(keep)
        .children(call(app, "anywhere-call", l))
        .child(send)
}
