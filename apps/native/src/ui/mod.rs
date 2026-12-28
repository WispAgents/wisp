//! The screens. Each takes the state and returns what to draw; every number is the mock's.

pub mod activity;
mod adding;
pub mod agents;
mod answers;
pub mod anywhere;
pub mod ask;
mod auto;
mod autopick;
pub mod autos;
mod bits;
pub mod blocks;
pub mod boxes;
pub mod call;
mod calls;
pub mod change;
pub mod check;
mod cloud;
mod computers;
mod connect;
mod context;
pub mod cover;
pub mod crew;
mod cutoff;
pub mod desk;
mod device;
mod diagram;
mod dictate;
pub(crate) mod doc;
pub mod ends;
pub mod file;
pub mod films;
pub mod find;
mod flip;
mod goal;
pub mod here;
pub(crate) mod hint;
pub mod home;
mod in_box;
mod leaves;
mod lens;
mod lift;
pub mod listen;
pub mod lists;
mod looks;
mod machine;
mod member;
mod memory;
mod messages;
pub mod notes;
pub mod olds;
mod pad;
mod pad_board;
mod pad_tools;
pub mod panel;
pub mod parts;
pub mod picker;
pub mod pics;
mod piece;
mod plugins;
mod pocket;
pub mod preview;
pub mod prompt;
mod remarks;
pub mod review;
mod rewind;
pub mod rich;
mod rounds;
pub mod runs;
mod sandboxes;
mod saved;
mod secrets;
pub mod seek;
pub mod sender;
mod settings;
mod setup;
mod share;
pub mod sheet;
pub mod shell;
mod shown;
pub mod side;
mod sides;
pub mod slide;
mod spend;
pub mod stuff;
mod talks;
pub mod task;
pub mod team;
pub mod tiles;
pub mod tips;
mod trace;
mod tree;
pub mod trees;
pub mod used;
pub mod uses;
pub mod vault;
pub mod versus;
pub mod voices;
pub mod watch;
mod ways;
pub mod work;

use rune::{Cx, Easing, El, Icon, LoopSpec, Spring, TextStyle, col, el, icon, row, text};
use serde_json::Value;
use wisp_view::model::{s, updated};

use crate::icons;
use crate::scene::On;
use crate::state::{App, Page, now_ms};
use crate::theme::{self, Ground, Theme};

/// Below this width it's a phone: one page at a time, the list in a drawer, finger-sized rows.
pub const PHONE: f32 = 760.0;
/// The reading column.
pub const COLUMN: f32 = 696.0;

/// What a screen needs besides the state.
#[derive(Clone, Copy)]
pub struct Look {
    pub t: Theme,
    pub phone: bool,
    /// pressed with a finger, as a phone and a tablet are: what you press is big enough, and nothing waits for a pointer
    pub finger: bool,
    /// what the look adds to a row's height
    pub rows: f32,
    pub width: f32,
    /// how wide what you read is
    pub col: f32,
    /// how much of it the sidebar takes: nothing when it's away, or on a phone
    pub side: f32,
    /// what the window's own buttons take of the bar, at its start and its end
    pub lead: f32,
    pub trail: f32,
    pub height: f32,
    pub top: f32,
    /// a tablet's own clock and battery, over the page's bar
    pub clock: f32,
    pub bottom: f32,
    /// the tallest a page, a picture or a video may be where it isn't the conversation that says: on a call it has the room
    /// that's left
    pub most: Option<f32>,
}

impl Look {
    /// How much height the page has: under the clock, over the keyboard.
    #[must_use]
    pub fn free(&self) -> f32 {
        self.height - self.top - if self.phone { self.bottom } else { 0.0 }
    }

    /// Typing on a phone: there's room for the box and little else, so what isn't about those words waits.
    #[must_use]
    pub fn cramped(&self) -> bool {
        self.finger && self.free() < if self.phone { 420.0 } else { 260.0 }
    }

    /// How tall something you press is: what the design says under a pointer, enough for a finger on a phone or a tablet.
    #[must_use]
    pub fn tall(&self, h: f32) -> f32 {
        if self.finger { h.max(44.0) } else { h }
    }

    /// How tall a row of the list is, under a finger or a pointer, as the look has it: never too small to press.
    #[must_use]
    pub fn line(&self, finger: f32, pointer: f32) -> f32 {
        if self.finger { (finger + self.rows).max(44.0) } else { pointer + self.rows }
    }

    /// How much there is to see of what comes out under a pointer: a finger never points, so all of it.
    #[must_use]
    pub fn kept(&self) -> f32 {
        if self.finger { 1.0 } else { 0.0 }
    }

    /// The same with the phone on its side: only the box and the words in it fit.
    #[must_use]
    pub fn tight(&self) -> bool {
        self.finger && self.free() < 190.0
    }

    /// What the system draws over the page's bar: a phone's or a tablet's clock and battery.
    #[must_use]
    pub fn over(&self) -> f32 {
        if self.phone { self.top } else { self.clock }
    }

    /// What a page's bar leaves free at its start when the sidebar is away: the window's buttons, the one that brings it
    /// back and Search.
    #[must_use]
    pub fn inset(&self) -> f32 {
        if self.phone || self.side > 0.0 { 0.0 } else { self.lead + 40.0 + self.next_button() }
    }

    /// From one button of the window's bar to the next.
    #[must_use]
    pub fn next_button(&self) -> f32 {
        if self.finger { 44.0 } else { 34.0 }
    }

    /// For a bar with something before it, which left that room already.
    #[must_use]
    pub fn led(&self) -> Self {
        Self { side: self.side.max(1.0), ..*self }
    }
}

/// The window's own top bar, which the page draws.
pub const BAR: f32 = 52.0;

pub use auto::ASKING;

/// A box over the page with something of its own in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    /// a small app or a video of an answer
    Mini,
    /// the code a phone scans
    Phone,
    /// the kinds of place a sandbox runs
    Dest,
    /// the other agents there are
    Registry,
    /// a grid's sign-in, waiting for its page
    Grid,
    /// the files of the task's folder
    Files,
    /// what a judge did
    Check,
    /// a doc of My Stuff, whole
    Reader,
    /// one of an answer, whole
    Doc,
    /// an app to be made
    Make,
    /// a task's links
    Share,
    /// what a task's first request held
    Started,
    /// what a task took
    /// a member's face
    Face,
    /// a project to add
    Adding,
    /// what a setup file would change
    Setup,
    /// what settled tasks leave behind
    Leaving,
    /// 1Password's items
    Vault,
    /// a factory's rounds
    Rounds,
    /// what a name in a file is
    Hint,
}

/// The page you are on.
fn page(app: &App, l: &Look) -> El {
    match &app.page {
        _ if !app.loaded && crate::pocket::is() => pocket::view(app, l),
        p if !app.loaded && !matches!(p, Page::Settings(_)) => here::view(app, l),
        _ if app.on_call().is_some_and(|c| c.full) => app.on_call().map_or_else(el, |c| call::view(app, c, l)),
        Page::New => home::view(app, l),
        Page::Task(id) if app.tiles_on() && app.task(id).is_some() => tiles::view(app, id, l),
        Page::Task(id) => task::view(app, id, l),
        Page::Launch(id) => boxes::page(app, id, l),
        Page::Calls => calls::view(app, l),
        Page::Crew => crew::view(app, l),
        Page::Member(id) => crew::member(app, id, l),
        Page::Scheduled => autos::view(app, l),
        Page::Settings(p) => settings::view(app, *p, l),
        Page::Versus(g) => versus::view(app, g, l),
        Page::Trace(t, r) => trace::view(app, t, r, l),
        Page::Later => lists::later(app, l),
        Page::Pad => pad::view(app, l),
        Page::Settled => lists::settled(app, l),
        Page::Repo(p) => saved::repo(app, p, l),
        Page::Saved(p, id) => saved::report(app, p, id, l),
        Page::Stuff => stuff::view(app, l),
        Page::App(id) => stuff::app(app, id, l),
        Page::Piece(id) => change::page(app, id, l),
    }
}

#[allow(clippy::too_many_lines)] // one page after another
pub fn view(app: &App, cx: &mut Cx<App>) -> El {
    app.read_clock();
    app.scenes.begin();
    crate::turn::begin();
    app.look_scenes(cx);
    // a row that left with the focus must not hand it to the prompt box: E, L and N would be typed instead
    cx.no_focus_rescue();
    // a hand over what can be pressed; text and fields bring their own beam
    cx.press_cursor(rune::Cursor::Pointer);
    let (whole, height) = cx.window_size();
    app.room_for((whole, height), cx.system_text_scale());
    let k = app.drawn_at();
    cx.zoom(k);
    // the window is told in points of the larger words, what the phone covers of it isn't
    let covered = cx.safe_area().map(|x| x / k);
    let keyboard = cx.keyboard_inset() / k;
    let phone = whole < PHONE;
    app.narrow.set(phone);
    // a phone on its side has its camera at the start or the end: nothing goes under it but what fills the screen
    let [top, end, bottom, start] = covered;
    let width = whole - start - end;
    let t = app.worn[usize::from(app.dark.unwrap_or_else(|| cx.system_dark()))];
    app.shown_dark(t.dark);
    app.rests_pieces(cx);
    theme::shaped(app.shape.letters(), app.shape.corners / 8.0);
    let side = if phone || app.side_shut() { 0.0 } else { side::wide(app) };
    let own = cx.chrome_insets();
    let (lead, trail) = if phone { (0.0, 0.0) } else { (own.leading.max(4.0) + 6.0, own.trailing) };
    // beside a sidebar the page ends where the keyboard begins; a phone's box stands on it by itself
    let keys = if phone { 0.0 } else { keyboard };
    let look = Look {
        t,
        phone,
        finger: phone || crate::sys::finger(),
        rows: app.shape.rows,
        width,
        col: app.reading(width - side),
        side,
        lead,
        trail,
        height: height - keys,
        top: if phone { top } else { top.max(28.0) },
        clock: if phone { 0.0 } else { top },
        bottom: bottom.max(keyboard),
        most: None,
    };
    // a phone's sidebar is away, so the page says it
    let away = if phone { pocket::away(app, &look) } else { None };
    let bars: Vec<El> = away.into_iter().chain(call::bar(app, &look)).collect();
    let page = if bars.is_empty() {
        page(app, &look)
    } else {
        col()
            .w_full()
            .h_full()
            .child(col().w_full().mt(look.top).children(bars))
            .child(col().w_full().grow(1.0).min_h(0.0).child(page(app, &Look { top: 0.0, ..look })))
    };
    let mut root = match t.ground {
        // what's behind the window, blurred: the page and the sidebar are drawn on it
        Ground::Glass { .. } if app.clear => {
            el().child(el().key("behind").absolute(0.0, 0.0).w_full().h_full().system_material(rune::SystemMaterial::Popover))
        }
        _ => t.sky(el().fill(t.bg)),
    };
    root = root
        .w_full()
        .h_full()
        // a page is there at once: by itself everything new would fade in over what it replaces
        .instant_changes()
        .on_spellcheck(app.spells, |s: &mut App, on, _| {
            s.spells = on;
            s.keep();
        })
        // a file dropped or pasted anywhere goes with the prompt that's open
        .on_drop_hover(|s: &mut App, over: bool, tx: &mut rune::Tx| {
            s.dropping = if over { tx.drag_paths().map_or(1, <[_]>::len) } else { 0 }
        })
        .on_paste_content(|s: &mut App, c: &rune::ClipboardContent, _: &mut rune::Tx| {
            s.pasted(c);
        });
    // a browser and an iPad have no path to give
    #[cfg(any(target_arch = "wasm32", target_os = "ios"))]
    {
        root = root.on_drop_file_handles(|s: &mut App, l: &[rune::FileHandle], _: &mut rune::Tx| {
            s.dropping = 0;
            s.attach_picked(l.to_vec());
        });
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    {
        root = root.on_drop_files(|s: &mut App, paths: &[std::path::PathBuf], _: &mut rune::Tx| {
            s.dropping = 0;
            s.attach_paths(paths);
        });
    }
    let mut base = el().ml(start).w(width).h_full();
    if look.side > 0.0 {
        base = base.child(side::view(app, &look));
    }
    let made_of = match t.ground {
        Ground::Glass { bg, .. } if app.clear => bg,
        _ => rune::Color::TRANSPARENT,
    };
    let under = app.scenes.under(if app.page == Page::New { On::Home } else { On::Page }, t.dark, 0.0);
    base = base
        .child(slide::across(col().key("page").grow(1.0).min_w(0.0).h_full().pb(keys).fill(made_of).children(under).child(page), &look));
    base = base.children(cutoff::view(app, &look));
    if !phone {
        base = base.child(side::fold(&look)).child(side::search(app, &look));
    }
    if phone && app.drawer {
        let over = if app.slide.list_coming() {
            el().key("side-over").absolute(0.0, 0.0).w_full().h_full()
        } else {
            over("side-over").role("dialog").label("Tasks and pages")
        };
        let veil = el()
            .key("veil")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(rune::Color::BLACK.alpha(0.45))
            .on_press(|s: &mut App| s.drawer = false);
        let side = side::view(app, &look).absolute(0.0, 0.0);
        base = base.child(slide::across(over, &look).children(slide::list(app, veil, side, &look)));
    }
    base = base.children(call::window(app, &look));
    base = base.children(crew::beside(app, &look));
    base = base.children(app.pocket.open.then(|| pocket::list(app, &look)));
    // a document covers the page: what's said about its words goes over it
    let said_over = app.reading_doc().is_some();
    if !said_over {
        base = base.children(remarks::bar(app, &look));
    }
    base = base.children(pad_tools::view(app, &look));
    if app.noting.is_some() && !said_over {
        base = base.child(over("note-over").child(scrim(App::drop_note)).children(remarks::writer(app, &look)));
    }
    // code of plugins that runs with nothing to see
    base = base.children(
        app.ran
            .iter()
            .filter(|p| p.place == crate::acts::RUN)
            .map(|p| el().key(format!("ran-{}", p.id)).absolute(0.0, 0.0).child(piece::hidden(p))),
    );
    if let Some(p) = app.pop.filter(|_| app.field_for().is_none()) {
        let top = |key: &str| cx.window_layout(key).map(|r| r[1]);
        let lift = top("pick-agent").zip(top("box")).map(|(a, b)| a - b);
        base = base.child(over("pop-over").child(scrim(App::close_pop)).child(picker::view(app, p, lift, &look)));
    } else if let Some(x) = &app.suggest {
        base = base.child(picker::offered(x, &look));
    } else if let Some(c) = in_box::card(app, &look) {
        base = base.child(c);
    }
    if let Some(id) = app.back.as_ref().filter(|_| !look.finger) {
        let bar = phone || app.page != Page::Task(id.clone()) || !works(app, id);
        base = base.child(scrim(|s: &mut App| s.back = None)).child(back_menu(id, bar, &look));
    }
    if look.side > 0.0 && start > 0.0 {
        root = root.child(el().absolute(0.0, 0.0).w(start).h_full().fill(t.side));
    }
    root = root.child(base);
    // what covers the page covers the whole screen
    let look = Look { width: whole, height, ..look };
    if let Some(id) = app.back.as_ref().filter(|_| look.finger) {
        root = root.children(back_sheet(app, id, &look));
    }
    root = root.children(flip::view(app, &look));
    if app.find.is_some() {
        root = root.child(find::view(app, &look));
    }
    if let Some(a) = &app.ask {
        root = root.child(ask::view(app, a, &look));
    }
    root = root.children(card(app, &look));
    if app.noting.is_some() && said_over {
        root = root.child(over("note-over").child(scrim(App::drop_note)).children(remarks::writer(app, &look)));
    }
    if let Some(k) = &app.keys_of {
        root = root.child(agents::keys(app, k, &look));
    }
    if let Some(w) = &app.login {
        root = root.child(agents::login(app, w, &look));
    }
    if let Some(x) = &app.sheet {
        root = root.child(desk::view(app, x, &look));
    }
    // only where there's a way back: else Android shows what's behind the app as you swipe
    if app.goes_back() {
        root = root.on_back_gesture(|s: &mut App, ev, tx| match ev {
            rune::BackGestureEvent::Committed => s.step_back(tx),
            _ => true,
        });
    }
    app.scenes.end(cx);
    let whole = root
        .children(films::large(app, &look))
        .children(app.zoom.as_ref().map(|k| pics::whole(app, k, &look)))
        .children(lens::offers(app, || cx.caret(app.editor_now()), &look))
        .children(said(app, &look))
        .children(system_menu(app, &look));
    crate::turn::end(cx);
    whole
}

/// A menu on a system that draws none: under a finger a sheet, on Linux and in a browser as the system's own would be.
fn system_menu(app: &App, l: &Look) -> Vec<El> {
    if l.finger {
        return sheet::view(app, l).unwrap_or_default();
    }
    let mut over = Vec::new();
    if let Some(req) = &app.menu {
        rune_kit::Menu::from_popup_menu("menu", req, |s: &mut App, picked, tx: &mut rune::Tx| {
            s.menu = None;
            tx.resolve_popup_menu(picked);
        })
        .build(&crate::kit(&l.t), &mut over);
    }
    over
}

/// What the app says over the page: where files held over the window would go, else what just happened.
fn said(app: &App, l: &Look) -> Option<El> {
    // under the alert that says a computer is away
    let l = &Look { top: l.top + if l.phone { pocket::away_h(app) } else { 0.0 }, ..*l };
    if app.dropping == 0 {
        return (!app.toasts.is_empty()).then(|| toasts(&app.toasts, docked(app, l), app.pop.is_some(), l));
    }
    let what = if app.dropping == 1 { "it" } else { "them" };
    let text = match () {
        () if app.drops_on_call || app.takes_files() => format!("Drop {what} on the call"),
        () if app.page == Page::Stuff => format!("Drop {what} to keep in My Stuff"),
        () => format!("Drop {what} to send with your message"),
    };
    let held = crate::toasts::Toast { n: 0, text, undo: None, until: crate::sys::Instant::now() };
    Some(toasts(&[held], docked(app, l), false, l))
}

/// The card that's open over the page.
fn card(app: &App, look: &Look) -> Option<El> {
    Some(match app.card? {
        Card::Mini => rich::mini(app, look),
        Card::Phone => computers::phone(app, look),
        Card::Dest => computers::providers(app, look),
        Card::Registry => auto::registry(app, look),
        Card::Grid => cloud::waiting(app, look),
        Card::Check => check::view(app, look),
        Card::Hint => hint::view(app, look),
        Card::Rounds => rounds::view(app, look),
        Card::Started => context::view(app, look),
        Card::Reader => stuff::reader(app, look),
        Card::Doc => doc::reader(app, look),
        Card::Face => member::make_over(app, look),
        Card::Share => share::view(app, look),
        Card::Make => stuff::make(app, look),
        Card::Adding => adding::view(app, look),
        Card::Setup => setup::plan(app, look),
        Card::Leaving => leaves::view(app, look),
        Card::Vault => vault::pick(app, look),
        Card::Files => file::finder(app, look),
    })
}

/// What's dragged is one for the whole process: one test at a time.
#[cfg(test)]
pub(crate) fn one_drag() -> std::sync::MutexGuard<'static, ()> {
    static HAND: std::sync::Mutex<()> = std::sync::Mutex::new(());
    HAND.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A right click on it offers what the task can do.
#[must_use]
pub fn with_menu(e: El, id: &str) -> El {
    let id = id.to_owned();
    e.on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.open_task_menu(&id, at, tx))
}

/// Keeps who listens, the keys and Back inside what's open.
fn holds(e: El) -> El {
    e.modal_trap().on_back_gesture(|s: &mut App, ev, tx| match ev {
        rune::BackGestureEvent::Committed => s.step_back(tx),
        _ => true,
    })
}

/// What holds something open over the page: the page behind is out of reach while it's there, for who listens to it too.
fn over(key: &'static str) -> El {
    holds(el().key(key)).absolute(0.0, 0.0).w_full().h_full()
}

/// Catches the press that closes what's open over the page.
pub fn scrim(close: impl Fn(&mut App) + 'static) -> El {
    el().key("scrim")
        .label("Close")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .cursor(rune::Cursor::Default)
        .on_press(move |s: &mut App| close(s))
}

/// A small list over the page.
#[must_use]
pub fn menu(key: &str, w: f32, l: &Look) -> El {
    col()
        .key(key)
        .role("menu")
        .w(w)
        .padding(6.0)
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade)
}

/// When a task saved for later comes back.
fn works(app: &App, id: &str) -> bool {
    app.task(id).is_some_and(|t| s(t, "state") == "running")
}

fn back_menu(id: &str, bar: bool, l: &Look) -> El {
    let mut m = menu("back-menu", 210.0, l).child(text("Bring it back").font(theme::small_b()).color(l.t.mut_).px(12.0).py(6.0));
    for (i, (b, name)) in crate::clock::BACKS.iter().enumerate() {
        let (id, b) = (id.to_owned(), *b);
        m = m.child(prompt::option(&format!("back-{i}"), name, None, false, l).on_press(move |s: &mut App| s.park(&id, b)));
    }
    let own = id.to_owned();
    m = m.child(prompt::option("back-at", "Another time…", None, false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
        s.back = None;
        s.park_at(&own, tx);
    }));
    if bar {
        return m.anchored(format!("later-{id}"), rune::Side::Top, rune::Align::Start, 6.0);
    }
    // while it works its foot has no such button
    m.anchored("more", rune::Side::Bottom, rune::Align::End, 6.0)
}

/// The same under a finger: a sheet, as every other menu there.
fn back_sheet(app: &App, id: &str, l: &Look) -> Vec<El> {
    let one = |key: String, name: &str| {
        sheet::line(&key, l).label(name).child(text(name.to_owned()).font(theme::row()).color(l.t.ink).truncate())
    };
    let mut m = col().key("back-menu").w_full().px(8.0).py(8.0).shrink().min_h(0.0).scroll(rune::ScrollSpec::default());
    m = m.child(text("Bring it back").font(theme::small_b()).color(l.t.mut_).px(12.0).py(8.0));
    for (i, (b, name)) in crate::clock::BACKS.iter().enumerate() {
        let (id, b) = (id.to_owned(), *b);
        m = m.child(one(format!("back-{i}"), name).on_press(move |s: &mut App| s.park(&id, b)));
    }
    let own = id.to_owned();
    m = m.child(one("back-at".to_owned(), "Another time…").on_press(move |s: &mut App, tx: &mut rune::Tx| {
        s.back = None;
        s.park_at(&own, tx);
    }));
    sheet::around(app, "back-sheet", m, |s, _| s.back = None, l)
}

/// The open task's prompt box is on the screen, with what stands over it: that can be a line or six.
fn docked(app: &App, l: &Look) -> bool {
    let Page::Task(id) = &app.page else { return false };
    app.task(id).is_some_and(|t| !crate::term::in_terminal(t))
        && !(app.panel.tab.is_some() && (l.phone || panel::wide(app, l.width - l.side)))
        && !(l.phone && app.panel.activity)
}

/// Over the box on a phone's open task, the newest nearest to it. Everywhere else at the top, off what you read.
fn toasts(all: &[crate::toasts::Toast], docked: bool, over: bool, l: &Look) -> El {
    let over = over || !l.phone || !docked;
    let mut each: Vec<El> = all.iter().map(|t| toast_view(t, l)).collect();
    if over {
        each.reverse();
    }
    let r = col().key("toasts").gap(8.0).items_center().children(each);
    if !over {
        return r.anchored("dock", rune::Side::Top, rune::Align::Center, 10.0);
    }
    let y = l.top + if l.phone { 6.0 } else { 5.0 };
    let place = row().key("toast-place").absolute(l.side, y).w(l.width - l.side).h(240.0).justify_center().items_start();
    place.child(r).animated_changes()
}

fn toast_view(toast: &crate::toasts::Toast, l: &Look) -> El {
    let n = toast.n;
    let mut r = row()
        .key(format!("toast-{n}"))
        .role("status")
        .center_y()
        .gap(16.0)
        .px(16.0)
        .py(12.0)
        .min_h(40.0)
        .radius(theme::round(8.0))
        .max_w((l.width - l.side - 32.0).min(l.col))
        .fill(l.t.ink)
        .shadow(6.0, 24.0, l.t.shade)
        .child(text(toast.text.clone()).font(theme::row()).color(l.t.bg).wrap().max_lines(4).shrink().min_w(0.0));
    if toast.undo.is_some() {
        r = r.child(text("Undo").key("undo").role("button").font(theme::row_b()).color(l.t.bg).on_press(move |s: &mut App| s.undo_one(n)));
    }
    r.motion(Spring::new(0.25, 0.0))
}

#[must_use]
pub fn ic(i: &'static Icon, size: f32, c: rune::Color) -> El {
    icon(i, size).color(c)
}

/// A square button that is only an icon; `label` is what a screen reader says.
#[must_use]
pub fn icon_button(key: &str, i: &'static Icon, label: &str, l: &Look) -> El {
    let side = if l.finger { 44.0 } else { 32.0 };
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .size(side, side)
        .center()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(ic(i, 16.0, l.t.mut_))
}

/// A worded button: quiet, or filled for the one thing to do.
#[must_use]
pub fn button(key: &str, label: &str, main: bool, l: &Look) -> El {
    let fg = if main { l.t.on_main } else { l.t.ink };
    pressable(key, label, main, l).child(text(label.to_owned()).font(theme::row_b()).color(fg))
}

/// One of several answers to pick: its words can be a sentence, so it grows with them and never leaves the page.
#[must_use]
pub fn choice(key: &str, label: &str, main: bool, l: &Look) -> El {
    let fg = if main { l.t.on_main } else { l.t.ink };
    let tall = if l.finger { 44.0 } else { 32.0 };
    shape(key, label, main, l)
        .min_h(tall)
        .max_w_full()
        .py(if l.finger { 12.0 } else { 4.0 })
        .child(text(label.to_owned()).font(theme::row_b()).color(fg).wrap_anywhere().shrink().min_w(0.0))
}

/// A button's shape, for one that holds more than its word.
#[must_use]
pub fn pressable(key: &str, label: &str, main: bool, l: &Look) -> El {
    shape(key, label, main, l).h(if l.finger { 44.0 } else { 32.0 })
}

fn shape(key: &str, label: &str, main: bool, l: &Look) -> El {
    let bg = if main { l.t.main } else { l.t.up };
    let b = row().key(key).role("button").label(label).focusable(true).px(12.0).gap(8.0).center().radius(theme::round(8.0)).fill(bg);
    if main { b } else { b.hover_fill(l.t.hov) }
}

#[must_use]
pub fn key_hint(k: &str, l: &Look) -> El {
    // for the eyes: read aloud, a letter after each name says nothing
    text(k.to_owned()).font(theme::small()).color(l.t.mut_).a11y_hidden()
}

/// What a task's mark says, for who can't see it: the same choices as `dot`.
#[must_use]
pub fn stands(t: &Value) -> &'static str {
    match s(t, "state") {
        "running" | "starting" | "queued" => "working",
        "waiting" | "asking" => "needs you",
        "error" if home::halted_by_you(t) => "stopped",
        "error" => "failed",
        _ if wisp_view::sections::waiting(t) => "waiting",
        "review" if s(t, "status") == "failed" => "failed",
        "review" if home::stuck(t) => "needs you",
        "review" if wisp_view::sections::truthy(t, "stopped") => "stopped",
        "review" => "finished",
        _ => "settled",
    }
}

/// The lines it added and took away, as they're written beside it.
#[must_use]
pub fn lines_said(t: &Value) -> Option<String> {
    let n = |k: &str| t.pointer(k).and_then(Value::as_i64).unwrap_or(0);
    let some = |mark: &str, n: i64| (n > 0).then(|| format!("{mark}{n}"));
    let all: Vec<String> = [some("+", n("/changed/plus")), some("\u{2212}", n("/changed/minus"))].into_iter().flatten().collect();
    (!all.is_empty()).then(|| all.join(" "))
}

/// A task's line read aloud: its name, how it stands, when.
#[must_use]
pub fn aloud(t: &Value, title: &str) -> String {
    format!("{title}, {}, {}", stands(t), ago(updated(t)))
}

/// The one mark a task has, a shape of its own for each as well as a colour: a full dot asks, a half-full one works, a tick
/// finished, a cross failed, a square you stopped, a hollow ring waits by itself.
#[must_use]
pub fn dot(t: &Value, l: &Look) -> El {
    // as wide as an icon, so names line up under each other whatever stands before them
    el().size(16.0, 16.0).center().shrink_by(0.0).child(state(t, l))
}

/// The same, in a list with the call you're on: its agent is done after every answer, and still on the phone with you.
pub fn dot_of(app: &App, id: &str, t: &Value, l: &Look) -> El {
    let mark = match app.call_with(id) {
        Some(c) if c.held => call::waits(c, l),
        Some(_) => at_work(12.0, l),
        None => return dot(t, l),
    };
    el().size(16.0, 16.0).center().shrink_by(0.0).child(mark)
}

fn state(t: &Value, l: &Look) -> El {
    match s(t, "state") {
        "running" | "starting" | "queued" => at_work(12.0, l),
        "waiting" | "asking" => mark(l.t.ask),
        "error" if home::halted_by_you(t) => halted(l),
        "error" => sign(&icons::X, l.t.bad),
        _ if wisp_view::sections::waiting(t) => el().size(12.0, 12.0).center().child(el().size(9.0, 9.0).radius(4.5).border(1.6, l.t.mut_)),
        "review" if s(t, "status") == "failed" => sign(&icons::X, l.t.bad),
        "review" if home::stuck(t) => mark(l.t.ask),
        // you stopped it: nothing finished, and nothing asks
        "review" if wisp_view::sections::truthy(t, "stopped") => halted(l),
        "review" => sign(&icons::CHECK, l.t.fin),
        _ => mark(l.t.line),
    }
}

/// At work: a circle half full. Every one in sight turns over together and rests in between (ADR-0240, `turn.rs`).
#[must_use]
pub fn at_work(size: f32, l: &Look) -> El {
    // as wide as the hollow one that waits by itself
    let (d, half) = (size * 0.75, size * 0.375);
    let right = el().absolute(half, 0.0).size(half, d).fill(l.t.run);
    let disc = el()
        .size(d, d)
        .radius(half)
        .clip_rounded(half)
        .child(right)
        .child(el().absolute(0.0, 0.0).size(d, d).radius(half).border(1.6, l.t.run))
        .live_rotation(&crate::turn::angle());
    el().size(size, size).center().a11y_hidden().child(disc)
}

/// How long the light takes over a line, and how soft its edges are.
const SWEEP: (f64, f32) = (2.2, 40.0);

/// What's being done right now, with a light passing over the words. One a view: the line that says it.
///
/// A copy in ink slides back inside a window that slides on, both as wide as the words, so it never leaves them.
#[must_use]
pub fn shine(words: &str, font: TextStyle, l: &Look) -> El {
    let slide = |from: f32| LoopSpec::slide(SWEEP.0, [from, 0.0], [-from, 0.0]).easing(Easing::LINEAR).fps(30.0);
    let line = |c: rune::Color| text(words.to_owned()).font(font).color(c).truncate();
    let lit = el().key("lit").absolute(0.0, 0.0).w_full().h_full().looping(slide(1.0)).child(line(l.t.ink).absolute(0.0, 0.0).w_full());
    let window = el()
        .key("light")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .clip_fade(SWEEP.1, 0.0, SWEEP.1, 0.0)
        .looping(slide(-1.0))
        .pixel_snap(false)
        .a11y_hidden()
        .child(lit);
    row().key("shine").shrink().min_w(0.0).clip_rounded(0.0).child(line(l.t.mut_).key("words").shrink().min_w(0.0)).child(window)
}

/// wisp's handwritten w, `w` points wide.
#[must_use]
pub fn hand(w: f32) -> El {
    el().size(w, (w * 380.0 / 664.0).round()).center().a11y_hidden().child(rune::icon(icons::mark(), w))
}

/// A state drawn as a small sign.
fn sign(i: &'static Icon, c: rune::Color) -> El {
    el().size(12.0, 12.0).center().child(ic(i, 14.0, c))
}

fn halted(l: &Look) -> El {
    el().size(12.0, 12.0).center().child(el().size(8.0, 8.0).radius(1.5).fill(l.t.mut_))
}

#[must_use]
pub fn mark(c: rune::Color) -> El {
    el().size(12.0, 12.0).center().child(el().size(8.0, 8.0).radius(4.0).fill(c))
}

/// The same, as wide as an icon: what stands before a task's name.
pub fn asks(l: &Look) -> El {
    el().size(16.0, 16.0).center().shrink_by(0.0).child(mark(l.t.ask))
}

/// A page's name, a line on what's there, and what to add: the line stands as far under the name on every page.
fn titled(name: String, sub: impl Into<String>, end: El, l: &Look) -> El {
    let said = col()
        .grow(1.0)
        .min_w(0.0)
        .child(words("line", name, theme::title(), l.t.ink))
        .child(words("sub", sub.into(), theme::body(), l.t.mut_).mt(4.0));
    row().w_full().gap(16.0).items_start().child(said).child(end)
}

/// A box to type in that grows with its words up to `most`, then scrolls: a field alone would draw past its edge.
pub fn tall(key: &str, most: f32, field: El) -> El {
    col().key(key.to_owned()).w_full().max_h(most).shrink_by(0.0).scroll(rune::ScrollSpec::default()).child(field)
}

/// How long ago, as short as it gets: now, 4m, 3h, 2d.
#[must_use]
pub fn ago(at: i64) -> String {
    let m = (now_ms() - at).max(0) / 60_000;
    match m {
        0 => "now".to_owned(),
        1..60 => format!("{m}m"),
        60..1440 => format!("{}h", m / 60),
        _ => format!("{}d", m / 1440),
    }
}

#[must_use]
pub fn when(t: &Value, l: &Look) -> El {
    text(ago(updated(t))).font(theme::small().features("'tnum' 1")).color(l.t.mut_)
}

#[must_use]
pub fn plus_minus(t: &Value, l: &Look) -> Option<El> {
    let n = |k: &str| t.pointer(k).and_then(Value::as_i64).unwrap_or(0);
    let (a, d) = (n("/changed/plus"), n("/changed/minus"));
    (a + d > 0).then(|| counts(a, d, l))
}

/// Lines added and taken away; none of one is left out.
pub fn counts(a: impl std::fmt::Display, d: impl std::fmt::Display, l: &Look) -> El {
    let some = |mark: &str, n: String| (n != "0").then(|| format!("{mark}{n}"));
    let (a, d) = (a.to_string(), d.to_string());
    row()
        .gap(6.0)
        .shrink_by(0.0)
        .children(some("+", a).map(|x| text(x).font(theme::CODE).color(l.t.fin).nowrap()))
        .children(some("\u{2212}", d).map(|x| text(x).font(theme::CODE).color(l.t.bad).nowrap()))
}

/// A page's scrolling middle, its text in one reading column.
#[must_use]
pub fn column(key: &str, inner: El, l: &Look) -> El {
    let pad = if l.phone { 16.0 } else { 24.0 };
    // what goes on below fades out before the box under it
    col().key(key).grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).clip_fade(0.0, 0.0, 0.0, 22.0).child(
        row()
            .w_full()
            .justify_center()
            .child(inner.w_full().max_w(COLUMN + pad * 2.0).px(pad).pt(if l.phone { 8.0 } else { 24.0 }).pb(40.0)),
    )
}

/// The bar over a page: on phones the way to the list, then the title and its actions.
#[must_use]
pub fn header(title: Option<&str>, under: Option<String>, actions: Vec<El>, l: &Look) -> El {
    let under = under.map(|u| (u.chars().count(), text(u).font(theme::small()).color(l.t.mut_).truncate())).into_iter().collect();
    header_by(title, None, under, actions, l)
}

/// The same, with who did it after the title, and more than words beside it: each part with how many letters it has, the
/// first ones first when there isn't room for all.
pub fn header_by(title: Option<&str>, who: Option<El>, under: Vec<(usize, El)>, actions: Vec<El>, l: &Look) -> El {
    if l.tight() {
        return el().key("header").w_full().h(l.over());
    }
    let mut r = row()
        .key("header")
        .window_drag()
        .w_full()
        .center_y()
        .gap(8.0)
        .pl(if l.phone { 8.0 } else { l.inset().max(24.0) })
        .pr(if l.phone { 8.0 } else { 24.0 + l.trail })
        .pt(l.over())
        .min_h(BAR + l.over());
    if l.phone {
        r = r.child(icon_button("nav", &icons::MENU, "Tasks", l).on_press(|s: &mut App| s.drawer = true));
    }
    r = r.child(text(title.unwrap_or_default().to_owned()).font(theme::head()).color(l.t.ink).shrink().truncate()).children(who);
    // the title is the last to give way
    // a letter or two of it says nothing
    #[allow(clippy::cast_precision_loss)] // letters in a line
    let long = |n: usize, w: f32| n as f32 * w;
    let mut left = l.width - l.side - if l.finger { 360.0 } else { 260.0 } - long(title.unwrap_or_default().chars().count(), 8.4);
    let mut beside = row().gap(12.0).pl(4.0).center_y().shrink_by(400.0).min_w(0.0);
    for (i, (n, part)) in under.into_iter().enumerate() {
        if l.phone || left <= long(n, 6.6).min(90.0) {
            break;
        }
        left -= long(n, 6.6) + 32.0;
        // the first is the last to give way
        beside = beside.child(part.shrink_by(if i == 0 { 1.0 } else { 100.0 }).min_w(0.0));
    }
    r = r.child(beside);
    r = r.child(el().grow(1.0));
    r.children(actions)
}

/// The same, for an answer's words: they can be selected, to copy or to comment on.
pub fn reads(key: &'static str, body: impl Into<String>, style: TextStyle, c: rune::Color) -> El {
    words(key, body, style, c).selectable(true)
}

/// What went wrong, where it did: the mark has the colour, the words read like any others. All of a page's trouble is
/// said this way; what holds a whole page up is a card (`pocket::away`).
pub fn wrong(key: &'static str, why: impl Into<String>, l: &Look) -> El {
    marked(key, words("say", why, theme::row(), l.t.ink), l.t.bad)
}

/// The same for what a program said, which can go on: its first `most` lines.
pub fn wrong_in(key: &'static str, why: impl Into<String>, most: usize, l: &Look) -> El {
    marked(key, words("say", why, theme::row(), l.t.ink).max_lines(most), l.t.bad)
}

/// Worth knowing, and nothing broke.
pub fn warned(key: &'static str, why: impl Into<String>, l: &Look) -> El {
    marked(key, words("say", why, theme::row(), l.t.ink), l.t.ask).role("status")
}

fn marked(key: &'static str, say: El, c: rune::Color) -> El {
    // as tall as a line of the words, so it stands beside the first of them
    let mark = row().h(20.0).center_y().shrink_by(0.0).child(ic(&icons::ALERT, 16.0, c));
    row().key(key).role("alert").w_full().gap(8.0).items_start().child(mark).child(say.selectable(true).grow(1.0).min_w(0.0))
}

pub fn words(key: &'static str, body: impl Into<String>, style: TextStyle, c: rune::Color) -> El {
    text(body.into()).key(key).font(style).color(c).wrap_anywhere().w_full()
}
