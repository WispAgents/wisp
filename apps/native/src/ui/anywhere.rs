//! The box over your other apps (ADR-0271): what goes with it, your words, and what it runs on.

use rune::{El, Key, col, el, row, text, text_input};

use super::{Look, ic, icon_button};
use crate::anywhere::{FIELD, KEY};
use crate::icons;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, cx: &mut rune::Cx<App>) -> El {
    let k = app.drawn_at();
    cx.zoom(k);
    let (w, h) = cx.window_size();
    let (w, h) = (w / k, h / k);
    let t = app.worn[usize::from(app.dark.unwrap_or_else(|| cx.system_dark()))];
    let l = &Look {
        t,
        phone: false,
        finger: crate::sys::finger(),
        rows: app.shape.rows,
        width: w,
        col: w - 32.0,
        side: 0.0,
        lead: 0.0,
        trail: 0.0,
        height: h,
        top: 0.0,
        clock: 0.0,
        bottom: 0.0,
    };
    col()
        .key("anywhere")
        .role("group")
        .label("New task")
        .w_full()
        .h_full()
        .px(16.0)
        .py(16.0)
        .gap(12.0)
        .radius(16.0)
        .fill(t.bg)
        .border(1.0, t.line)
        .window_drag()
        .child(with_it(app, l))
        .child(col().w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).children(field(app, l)))
        .child(under(app, l))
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
    let add = icon_button("anywhere-add", &icons::PLUS, "Add a picture", l).on_press(App::anywhere_add);
    row().w_full().h(32.0).gap(8.0).center_y().children(files).child(add)
}

fn field(app: &App, l: &Look) -> Option<El> {
    app.drafts.get(KEY).map(|d| {
        text_input(d, theme::body())
            .key(FIELD)
            .spellcheck(app.spells)
            .label("What should get done?")
            .placeholder("What should get done?".to_owned(), l.t.mut_)
            .color(l.t.ink)
            .w_full()
            .wrap()
            .on_edit_opt(|s: &mut App| s.drafts.get_mut(KEY))
            .on_input_paste(|s: &mut App, c: &rune::ClipboardContent, _: &mut rune::Tx| s.pasted_in(KEY, c))
            .on_input_key(|s: &mut App, e: &rune::KeyEvent, tx: &mut rune::Tx| match &e.key {
                Key::Enter if !e.mods.shift => {
                    s.anywhere_send(tx);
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
        () if app.anywhere.goes() => "Starting",
        () if app.anywhere.talks() => "Listening. Let go to start",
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
        .child(ic(&icons::FOLDER, 14.0, t.mut_))
        .child(say(project))
        .on_press(App::anywhere_project);
    let send = icon_button("anywhere-send", &icons::UP, "Start the task", l).on_press(App::anywhere_send);
    row()
        .w_full()
        .h(32.0)
        .gap(12.0)
        .center_y()
        .child(pick)
        .child(say(app.where_new()))
        .child(say(agent))
        .child(el().grow(1.0))
        .child(say(now.to_owned()))
        .child(send)
}
