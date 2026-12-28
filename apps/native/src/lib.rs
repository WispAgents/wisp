//! wisp's native app (ADR-0226): the calm design drawn with Rune, on the desktop and on phones. It is a client like the
//! TUI: every row comes from the sync stream, every change is a command.

pub mod accounts;
mod activity;
pub mod acts;
pub mod adding;
pub mod afloat;
pub mod anywhere;
pub mod apps;
pub mod autos;
pub mod ax;
pub mod bar;
pub mod begun;
pub mod beside;
pub mod bits;
pub mod box_piece;
pub mod box_shape;
pub mod boxes;
pub mod call;
pub mod change;
pub mod clock;
pub mod compose;
pub mod cover;
pub mod crew;
pub mod crossing;
pub mod cutoff;
pub mod desk;
pub mod devices;
pub mod doc;
pub mod door;
#[cfg(not(target_arch = "wasm32"))]
pub mod duplex;
pub mod edits;
pub mod ends;
pub mod far;
pub mod feed;
pub mod files;
pub mod films;
pub mod find;
pub mod flip;
pub mod follow;
pub mod fork;
pub mod formula;
#[cfg(target_arch = "wasm32")]
mod frame;
pub mod ghost;
pub mod goes;
pub mod going;
pub mod halves;
pub mod here;
pub mod icons;
pub mod keeps;
pub mod keys;
pub mod launch;
pub mod leaves;
pub mod lens;
pub mod link;
pub mod listen;
pub mod logos;
pub mod member;
pub mod menus;
pub mod mic;
pub mod mini;
pub mod more;
pub mod native;
pub mod near;
pub mod net;
pub mod newer;
pub mod notice;
pub mod nth;
pub mod olds;
pub mod oncall;
pub mod order;
pub mod outage;
pub mod own;
pub mod pad;
pub mod pairs;
pub mod panel;
#[cfg(target_arch = "wasm32")]
mod pasted;
pub mod pick;
pub mod pics;
pub mod piece;
pub mod pins;
pub mod plain;
pub mod pocket;
pub mod portrait;
pub mod preview;
pub mod projects;
pub mod push;
pub mod reach;
mod remake;
mod remarks;
pub mod review;
mod rewind;
pub mod route;
pub mod saved;
pub mod scene;
pub mod sealed;
pub mod seek;
pub mod sender;
pub mod settings;
pub mod setup;
pub mod share;
pub mod ship;
pub mod shown;
pub mod soon;
pub mod spare;
pub mod speaker;
pub mod spirit;
pub mod spot;
pub mod state;
pub mod stuff;
pub mod suggest;
pub mod sys;
pub mod team;
pub mod term;
pub mod theme;
pub mod tiles;
pub mod toasts;
pub mod trace;
pub mod tree;
pub mod tunnel;
pub mod turn;
pub mod ui;
pub mod uses;
pub mod vault;
pub mod versus;
pub mod voice;
pub mod voices;
pub mod wants;
pub mod watch;
pub mod way;
pub mod web;
pub mod worn;

use rune::{AppSpec, Key, KeyEvent, Tx};
use rune_kit::Kit;

use state::{App, Page};

/// The kit's own components (markdown) in wisp's colours.
#[must_use]
pub fn kit(t: &theme::Theme) -> Kit {
    let mut k = Kit::neutral(t.dark);
    k.c.page = t.bg;
    k.c.text_base = t.ink;
    k.c.text_muted = t.mut_;
    k.c.border_base = t.line;
    // links follow a theme you trusted
    k.c.text_accent = t.run;
    // code sits on the same quiet surface as everything else that's set apart
    (k.c.layer_01, k.c.border_muted) = (t.up, t.up);
    k
}

/// How an answer reads: the page's own body size, headings a step above it.
#[must_use]
pub fn reading(t: &theme::Theme) -> rune_kit::markdown::MarkdownStyle {
    let h = |size: f32, lh: f32| rune::TextStyle::new(size, 600.0).lh(lh).tracking(-0.2);
    let mut k = kit(t);
    // a diagram and its boxes: in the dark each a step lighter than what it's on
    (k.c.bg_base, k.c.layer_02) = (if t.dark { t.up } else { t.bg }, t.hov);
    rune_kit::markdown::MarkdownStyle::from_kit(&k)
        .body_font(theme::body())
        .heading_font(1, h(20.0, 27.0))
        .heading_font(2, h(18.0, 25.0))
        .heading_font(3, h(16.0, 24.0))
        .heading_font(4, h(15.0, 23.0))
        .code_block_font(theme::CODE)
}

/// The list under what you're typing takes the arrows, Tab and Enter.
fn on_offer(s: &mut App, at: usize, e: &KeyEvent, tx: &mut Tx) -> bool {
    match &e.key {
        Key::Escape => s.suggest = None,
        Key::Down => s.move_suggest(1),
        Key::Up => s.move_suggest(-1),
        Key::Enter | Key::Tab if !e.mods.shift => s.pick_suggest(at, tx),
        _ => return false,
    }
    true
}

/// The keys of the two ways to find: over all your tasks (⌘K), and in the open one (⌘F).
fn look_key(s: &mut App, e: &KeyEvent, tx: &mut Tx) -> Option<bool> {
    if e.is_command('k') {
        if s.find.is_some() {
            s.find = None;
        } else {
            s.open_find(tx);
        }
        return Some(true);
    }
    if s.find.is_some() {
        match &e.key {
            Key::Escape => s.find = None,
            Key::Down => s.move_find(1, tx),
            Key::Up => s.move_find(-1, tx),
            Key::Enter => {
                let at = s.find.as_ref().map_or(0, |f| f.at);
                if e.mods.alt && s.find_beside(at) {
                    return Some(true);
                }
                s.pick_find(at, tx);
            }
            _ => return Some(false),
        }
        return Some(true);
    }
    if e.is_command('f') && e.mods.shift && matches!(s.page, Page::Task(_)) {
        if s.card != Some(ui::Card::Files) {
            s.find_file(tx);
        }
        return Some(true);
    }
    if e.is_command('f') && matches!(s.page, Page::Task(_)) && s.panel.file.is_none() && s.card.is_none() {
        s.open_seek(tx);
        return Some(true);
    }
    if tx.focused() == Some("seek-in") {
        match &e.key {
            Key::Escape => {
                s.end_seek();
                tx.focus("prompt", false);
            }
            Key::Enter => s.seek_on(!e.mods.shift, tx),
            Key::Up => s.seek_on(true, tx),
            Key::Down => s.seek_on(false, tx),
            _ => return Some(false),
        }
        return Some(true);
    }
    None
}

/// Single keys, only while nothing is being typed. Caught before the prompt box, which otherwise takes any letter.
/// Whether Enter is the open sheet's: what had the keyboard under it doesn't, its own other controls do.
fn enter_sends(s: &App, at: Option<&str>) -> bool {
    let asks = s.sheet.as_ref().is_some_and(|x| x.fields.is_empty());
    if s.sheet.as_ref().is_some_and(|x| x.theirs.is_some()) {
        return at == Some("sheet-go");
    }
    at.is_none_or(|k| k == "sheet-go" || asks && k != "sheet-no" && k != "sheet-also")
}

fn to_shell(s: &mut App, tx: &mut Tx) {
    let Page::Task(id) = s.page.clone() else { return };
    match s.panel.tab {
        Some(panel::Tab::Shell) if s.split().is_some() => tx.focus("prompt", false),
        Some(panel::Tab::Shell) => s.show(None),
        _ => s.task_do(&id, "shell", tx),
    }
}

#[allow(clippy::too_many_lines)] // one key after another
pub(crate) fn on_key(s: &mut App, e: &KeyEvent, tx: &mut Tx) -> bool {
    // the same key takes you to the shell and back
    if e.mods.ctrl && matches!(&e.key, Key::Text(t) if t == "`") {
        to_shell(s, tx);
        return true;
    }
    // from a shell too, or you'd never leave it without the mouse
    if e.mods.cmd && e.mods.alt && s.tile_key(e) {
        return true;
    }
    // a program has the keyboard: only the window's own ⌘ keys stay here
    if term::is_screen(tx.focused()) && !matches!(e.key, Key::Command(_)) {
        return false;
    }
    let typing = tx.text_focused();
    if e.key == Key::Escape && let_go(s, tx) {
        return true;
    }
    if let Some(done) = look_key(s, e, tx) {
        return done;
    }
    if s.ask.is_some() {
        match &e.key {
            Key::Escape => s.ask = None,
            Key::Enter if !typing => s.asked_yes(),
            _ => return false,
        }
        return true;
    }
    // it's for the box's words, not for the goal's
    if let Some(x) = s.suggest.as_ref().filter(|_| tx.focused() != Some("goal-in")) {
        let at = x.at;
        return on_offer(s, at, e, tx);
    }
    if s.card == Some(ui::Card::Files) && s.sheet.is_none() {
        return s.finder_key(e, tx);
    }
    // a box over the page has the keyboard: a letter isn't a shortcut under it
    if s.sheet.is_some() || s.login.is_some() || s.keys_of.is_some() || s.card.is_some() {
        match &e.key {
            Key::Escape if s.pop.is_some() => s.close_pop(),
            Key::Escape if s.noting.is_some() => s.drop_note(),
            Key::Escape if s.sheet.is_some() => s.shut_sheet(),
            Key::Escape if s.login.is_some() => s.end_login(),
            Key::Escape if s.card == Some(ui::Card::Grid) => s.end_grid(),
            Key::Escape if s.card == Some(ui::Card::Vault) => {
                s.secret_back();
            }
            Key::Down if s.card == Some(ui::Card::Vault) => s.move_secret(1),
            Key::Up if s.card == Some(ui::Card::Vault) => s.move_secret(-1),
            Key::Enter if s.card == Some(ui::Card::Vault) => s.choose_secret(s.picking.as_ref().map_or(0, |p| p.at)),
            Key::Escape => (s.keys_of, s.card, s.leaving, s.setup.plan) = (None, None, None, None),
            Key::Down if s.card == Some(ui::Card::Adding) => s.move_adding(1),
            Key::Up if s.card == Some(ui::Card::Adding) => s.move_adding(-1),
            Key::Enter | Key::Tab if s.card == Some(ui::Card::Adding) => s.enter_adding(e.key == Key::Tab),
            Key::Enter if s.sheet.is_some() && (e.mods.cmd || !typing && enter_sends(s, tx.focused())) => s.send_sheet(),
            Key::Enter if s.sheet.as_ref().is_some_and(|x| x.theirs.is_some()) && tx.focused() != Some("sheet-no") => {}
            _ => return false,
        }
        return true;
    }
    // Settings asked for a new key
    if let Some(id) = s.taking.clone() {
        match &e.key {
            Key::Escape => s.taking = None,
            Key::Text(t) if !e.mods.cmd && !e.mods.ctrl && !t.trim().is_empty() => s.bind(&id, t),
            _ => return false,
        }
        return true;
    }
    if e.key == Key::Tab && e.mods.shift && !e.mods.ctrl && tx.focused() == Some("prompt") {
        s.next_mode();
        return true;
    }
    if e.mods.ctrl && e.key == Key::Tab {
        s.flip_key(e);
        return true;
    }
    if let Some(by) = [('=', 1), ('+', 1), ('-', -1), ('0', 0)].iter().find(|k| e.is_command(k.0)).map(|k| k.1) {
        s.size_key(by);
        return true;
    }
    // the browser would go to that tab: it's this page's even with fewer tasks
    if let Some(n) = ('1'..='9').position(|c| !e.mods.alt && e.is_command(c)) {
        s.go_nth(n);
        return true;
    }
    if e.is_command('b') {
        s.toggle_side();
        return true;
    }
    if e.is_command(',') {
        s.go(Page::Settings(settings::Part::General));
        return true;
    }
    if e.is_command('p') && e.mods.shift && s.pad_on() {
        s.go(Page::Pad);
        return true;
    }
    // where Control is Command, a program in a shell keeps its own
    if e.is_command('c') && e.mods.shift && s.calls() && !(e.mods.ctrl && term::is_screen(tx.focused())) {
        s.open_calls();
        return true;
    }
    if e.is_command('p') {
        s.open_projects(tx);
        return true;
    }
    if e.is_command('n') || e.is_command('l') {
        s.new_task(tx);
        return true;
    }
    shown_key(s, e).unwrap_or_else(|| loose_key(s, e, typing, tx))
}

/// A film or a picture that's open has these keys.
fn shown_key(s: &mut App, e: &KeyEvent) -> Option<bool> {
    if s.watching.is_some() && matches!(&e.key, Key::Text(t) if t == " ") {
        return Some(s.play_watched());
    }
    if (s.zoom.is_some() || s.watching.is_some()) && matches!(e.key, Key::Left | Key::Right) {
        s.next_pic(if e.key == Key::Left { -1 } else { 1 });
        return Some(true);
    }
    // the same without Command: there's nothing to write in here
    if let (Some(_), Key::Text(t)) = (&s.zoom, &e.key) {
        let by = match t.as_str() {
            "+" | "=" => 1,
            "-" => -1,
            "0" => 0,
            _ => return None,
        };
        s.step_pic(by);
        return Some(true);
    }
    None
}

/// Escape, over what floats above the page.
fn let_go(s: &mut App, tx: &mut Tx) -> bool {
    // the sheet of a phone or a tablet; elsewhere the menu hears it itself
    if s.menu.is_some() && sys::finger() {
        s.menu_does(None, tx);
        return true;
    }
    // letting go of Control would go there
    s.flip.take().is_some()
}

/// A key with nothing of its own open to take it.
fn loose_key(s: &mut App, e: &KeyEvent, typing: bool, tx: &mut Tx) -> bool {
    if e.is_command('z') && !e.mods.shift && !typing && s.page == Page::Pad && s.pad_undo() {
        return true;
    }
    if e.is_command('z') && !e.mods.shift && !typing && s.took_from(s.draft_key()) && s.untake_here() {
        return true;
    }
    // a field undoes its own words
    if e.is_command('z') && !e.mods.shift && !typing && s.toasts.iter().any(|t| t.undo.is_some()) {
        s.undo();
        return true;
    }
    match &e.key {
        // the goal's line puts itself away
        Key::Escape if s.pop.is_none() && !s.drawer && tx.focused() == Some("goal-in") => false,
        Key::Escape => {
            // a list closed: you were writing
            if s.pop.is_some() {
                tx.focus("prompt", false);
            }
            escape(s)
        }
        Key::Up | Key::Down if e.mods.alt && !typing && s.on_heading(tx.focused()).is_some() => {
            if let Some(p) = s.on_heading(tx.focused()) {
                s.shift_project(&p, e.key == Key::Down);
            }
            true
        }
        Key::Up | Key::Down if e.mods.alt && !typing && matches!(s.page, Page::Task(_)) => {
            if let Page::Task(id) = s.page.clone() {
                s.shift(&id, e.key == Key::Down);
            }
            true
        }
        Key::Backspace | Key::Delete if !typing && matches!(s.page, Page::Task(_)) => {
            if let Page::Task(id) = s.page.clone() {
                // you were writing, and a menu took the keyboard: it's a letter you mean
                if s.drafts.get(&id).is_some_and(|d| !d.text.is_empty()) {
                    tx.focus("prompt", false);
                } else {
                    s.task_do(&id, "delete", tx);
                }
            }
            true
        }
        Key::Text(t) if !e.mods.cmd && !typing => s.loose_letter(t, tx),
        _ => false,
    }
}

/// What Escape puts away: the smallest thing open, then the page itself.
fn escape(s: &mut App) -> bool {
    match () {
        () if s.watching.is_some() => s.end_watching(),
        () if s.zoom.is_some() => s.zoom = None,
        () if s.page == Page::Pad && s.pad_escape() => {}
        () if s.pop.is_some() => s.close_pop(),
        () if s.change.open.is_some() => {
            s.pieces.clear();
            s.change.open = None;
            s.home_pieces();
        }
        () if !s.lens.offers.is_empty() => s.no_offers(),
        () if s.listening().is_some() => s.undictate(),
        () if s.on_call().is_some_and(|c| c.full && c.jobs && !c.helpers.is_empty()) => s.list_jobs(),
        () if s.on_call().is_some_and(|c| c.full) => s.fold_call(),
        () if s.back.is_some() => s.back = None,
        () if s.nav.card.is_some() => (s.nav.card, s.nav.want) = (None, None),
        () if s.seek.is_some() => s.end_seek(),
        () if s.past.hold.is_some() => s.past.hold = None,
        () if s.designing() => s.end_design(),
        () if s.panel.writing.is_some() => {
            s.panel.writing = None;
            s.relay();
        }
        () if s.panel.commit.is_some() => s.panel.commit = None,
        () if s.panel.tab == Some(panel::Tab::File) && s.split().is_none() => s.show(Some(panel::Tab::Review)),
        () if s.panel.wide => s.panel.wide = false,
        () if s.panel.tab.is_some() => s.show(None),
        () if s.tiled() && s.tiles.full => s.tiles.full = false,
        () if s.panel.activity && s.narrow.get() => s.panel.activity = false,
        () if s.drawer => s.drawer = false,
        () if s.cut_card().is_some() => s.not_now(),
        () if matches!(s.page, Page::Settings(_)) && !s.setting_q.text.is_empty() => s.setting_q = rune::TextEdit::new(""),
        () if s.leave_versus() => {}
        () if s.page != Page::New && !s.solo => s.go(Page::New),
        () => return false,
    }
    true
}

pub fn app() -> rune::App<App> {
    // on Linux the first task with a sign its font lacks would wait for all of the system's to be read
    rune::text::prewarm_system_fonts();
    let app = bar::dress(rune::App::new(spec()))
        .titlebar(rune::Titlebar::new(ui::BAR))
        .on_key_capture(on_key)
        .on_modifiers(|s: &mut App, m, tx| {
            flip::mods(s, m, tx);
            s.hold(m);
        })
        // a link to a task, or the code a computer shows, opened from another app
        .on_open_url(|s, url, _| s.opened_by(url))
        // Back and Forward in a browser
        .on_url_change(|s, url, _| s.come_from(url))
        // however it ends: the menu, the Dock, the window's close where that quits, the computer shutting down
        .on_quit(|s, _| {
            s.let_go();
            s.keep_now();
        })
        .on_focus(|s, on, _| s.in_front(on))
        // a phone may end an app that's behind without a word: what's half written is kept as it goes there
        .on_visibility(|s, seen, _| {
            s.pocket.behind = !seen;
            native::behind(!seen);
            if seen {
                // being away isn't news to someone who was away themselves: it has its moment to come back first
                s.pocket.since = s.pocket.since.map(|_| crate::sys::Instant::now());
                s.link.try_now();
                s.link.wake_in(3);
                s.look_newer();
                s.pocket_look();
            }
            if !seen {
                s.keep_now();
            }
        })
        .on_ime(|s, i, tx| {
            // dead keys and the input method, for the shell: a text field takes its own
            let rune::Ime::Commit(t) = i else { return false };
            let on = tx.focused().filter(|k| term::is_screen(Some(k)));
            let Some(key) = on.and_then(|k| s.shell_in(k)).map(|t| t.key) else { return false };
            s.type_in(key, t);
            true
        });
    afloat::install(app.handle());
    let behind = app.handle();
    native::while_behind(move || {
        behind.update_if(|s, _| {
            let news = s.poll();
            s.post();
            news
        });
    });
    app
}

fn spec() -> AppSpec<App> {
    AppSpec {
        min_size: Some((360.0, 480.0)),
        families: ("system-ui", "ui-monospace"),
        setup: Some(|s, waker| {
            let waker = native::seen_or_not(waker);
            s.link.waker(&waker);
            s.waker = Some(waker.clone());
            // in a browser what draws diagrams comes on its own, once there's one to draw
            let drawn = waker.clone();
            rune_kit::mermaid::set_web_waker(move || drawn());
            crate::native::wake_by(s.waker.clone());
            #[cfg(target_arch = "wasm32")]
            pasted::listen(waker.clone());
            let waker2 = waker.clone();
            #[cfg(not(phone))]
            let clicked = s.clicked.clone();
            // a phone's own side hears its notes pressed (`native.rs`)
            #[cfg(not(phone))]
            rune_notify::on_click(move |c| {
                if let (Some((_, id)), Ok(mut list)) = (c.info.iter().find(|x| x.0 == "task"), clicked.lock()) {
                    list.push(id.clone());
                }
                waker();
            });
            bar::heed(&s.told, &waker2);
            s.look_here();
            s.pocket_look();
        }),
        poll: Some(|s, _, tx| {
            if let Some(url) = s.visit.take() {
                let _ = tx.open_url(&url);
            }
            if let Some(words) = s.copies.take() {
                tx.copy(words);
            }
            // a list over the prompt box went: you go on writing
            if s.pop.is_some() {
                s.popped = true;
            } else if std::mem::take(&mut s.popped) && s.focus.is_none() && s.card.is_none() && s.sheet.is_none() && s.writes_here() {
                s.focus = Some("prompt");
            }
            // keys go to the one you're in, not to what had them in another
            if s.tiles.reveal.is_some() && tx.focused_path().is_some_and(|p| ui::tiles::elsewhere(p, s.in_tile().unwrap_or_default())) {
                tx.blur();
            }
            if let Some(key) = s.focus.take() {
                tx.focus_when_shown(key, false);
            }
            if let Some((key, y)) = s.glide.take() {
                tx.scroll_to_instant(key, 0.0, y);
            }
            // the sidebar is back, at its top: where you are is shown again
            if std::mem::replace(&mut s.was_narrow, s.narrow.get()) && !s.narrow.get() && matches!(s.page, Page::Task(_)) {
                s.reveal = s.reveal.take().or_else(|| Some(format!("tasks/{}", s.draft_key())));
            }
            // a task you just started isn't in the list yet: it's shown once it is
            if let Some(key) =
                s.reveal.take_if(|k| k.strip_prefix("tasks/").is_none_or(|id| id.starts_with("p:") || s.tasks.rows.contains_key(id)))
            {
                tx.scroll_into_view(key);
            }
            if let Some(id) = s.tiles.reveal.take() {
                tx.scroll_into_view(ui::tiles::key(&id));
            }
            if let Some(id) = s.tiles.typing.take() {
                tx.focus_when_shown(term::Place::Tile(id).screen(), false);
            }
            s.form_came(tx);
            if let Some(words) = s.clip.take() {
                tx.copy(words);
            }
            if let Some((name, words)) = s.to_save.take() {
                App::save_words(name, words, tx);
            }
            if std::mem::take(&mut s.wants_file) {
                s.took_file(tx);
            }
            s.copy_due(tx);
            s.app_here();
            let cleared = s.clear;
            s.clear_window(tx);
            let cleared = cleared != s.clear;
            s.told_address(tx);
            s.go_for_newer(tx);
            let asked = bar::obey(s, tx);
            let pressed = s.letter_due(tx);
            let moved = s.film_beat();
            let typing = tx.text_focused();
            let moved = std::mem::replace(&mut s.typing_now, typing) != typing || moved;
            let drew = s.poll() || pressed || moved;
            let swiped = std::mem::take(&mut s.swiped);
            if swiped {
                s.swiped_back(tx);
            }
            // after the answers are in
            let found = s.seek_late(tx);
            s.post();
            s.anywhere_beat() || s.float_call(tx) || asked || drew || found || swiped || cleared
        }),
        ..AppSpec::new("wisp", (1280.0, 820.0), App::start, ui::view)
    }
}
