//! wisp's native app (ADR-0226): the calm design drawn with Rune, on the desktop and on phones. It is a client like the
//! TUI: every row comes from the sync stream, every change is a command.

pub mod beside;
pub mod clock;
pub mod compose;
pub mod crew;
pub mod desk;
pub mod edits;
pub mod far;
pub mod find;
pub mod here;
pub mod icons;
pub mod link;
pub mod logos;
pub mod menus;
pub mod notice;
pub mod panel;
pub mod pics;
pub mod preview;
pub mod projects;
pub mod settings;
pub mod spirit;
pub mod state;
pub mod suggest;
pub mod term;
pub mod theme;
pub mod ui;
pub mod web;

use rune::{AppSpec, Key, KeyEvent, Tx};
use rune_kit::Kit;

use state::{App, Page};

/// The kit's own components (markdown, the spinner) in wisp's colours.
pub fn kit(dark: bool) -> Kit {
    let t = theme::Theme::of(dark);
    let mut k = Kit::neutral(dark);
    k.c.page = t.bg;
    k.c.text_base = t.ink;
    k.c.text_muted = t.mut_;
    k.c.border_base = t.line;
    k
}

/// How an answer reads: the page's own body size, headings a step above it.
pub fn reading(dark: bool) -> rune_kit::markdown::MarkdownStyle {
    let h = |size: f32, lh: f32| rune::TextStyle::new(size, 600.0).lh(lh).tracking(-0.2);
    rune_kit::markdown::MarkdownStyle::from_kit(&kit(dark))
        .body_font(theme::BODY)
        .heading_font(1, h(20.0, 27.0))
        .heading_font(2, h(18.0, 25.0))
        .heading_font(3, h(16.0, 24.0))
        .heading_font(4, h(15.0, 23.0))
        .code_block_font(theme::CODE)
}

/// Single keys, only while nothing is being typed. Caught before the prompt box, which otherwise takes any letter.
fn on_key(s: &mut App, e: &KeyEvent, tx: &mut Tx) -> bool {
    // the same key takes you to the shell and back
    if e.mods.ctrl && matches!(&e.key, Key::Text(t) if t == "`") {
        if let Page::Task(id) = s.page.clone() {
            if s.panel.tab == Some(panel::Tab::Shell) { s.show(None) } else { s.task_do(&id, "shell", tx) }
        }
        return true;
    }
    // a program has the keyboard: only the window's own ⌘ keys stay here
    if tx.focused() == Some("screen") && !matches!(e.key, Key::Command(_)) {
        return false;
    }
    let typing = tx.text_focused();
    let open = match &s.page {
        Page::Task(id) => Some(id.clone()),
        _ => None,
    };
    if e.is_command('k') {
        if s.find.is_some() {
            s.find = None;
        } else {
            s.open_find(tx);
        }
        return true;
    }
    if s.find.is_some() {
        match &e.key {
            Key::Escape => s.find = None,
            Key::Down => s.move_find(1),
            Key::Up => s.move_find(-1),
            Key::Enter => {
                let at = s.find.as_ref().map_or(0, |f| f.at);
                s.pick_find(at, tx);
            }
            _ => return false,
        }
        return true;
    }
    if s.ask.is_some() {
        match &e.key {
            Key::Escape => s.ask = None,
            Key::Enter if !typing => s.asked_yes(),
            _ => return false,
        }
        return true;
    }
    // the list under what you're typing takes the arrows, Tab and Enter
    if let Some(x) = &s.suggest {
        let at = x.at;
        match &e.key {
            Key::Escape => s.suggest = None,
            Key::Down => s.move_suggest(1),
            Key::Up => s.move_suggest(-1),
            Key::Enter | Key::Tab if !e.mods.shift => s.pick_suggest(at, tx),
            _ => return false,
        }
        return true;
    }
    if e.is_command('1') {
        s.go(Page::Home);
        return true;
    }
    if e.is_command('b') {
        s.toggle_side();
        return true;
    }
    if e.is_command('n') {
        s.go(Page::New);
        tx.focus("prompt", false);
        return true;
    }
    match &e.key {
        Key::Escape if s.sheet.is_some() => s.sheet = None,
        Key::Escape if s.zoom.is_some() => s.zoom = None,
        Key::Escape if s.pop.is_some() => s.close_pop(),
        Key::Escape if s.back.is_some() => s.back = None,
        Key::Escape if s.designing() => s.end_design(),
        Key::Escape if s.form.is_some() => s.form = None,
        Key::Escape if s.panel.tab.is_some() => s.show(None),
        Key::Escape if s.drawer => s.drawer = false,
        Key::Escape if s.page != Page::Home => s.go(Page::Home),
        Key::Text(t) if !e.mods.cmd && !typing => match (t.as_str(), open) {
            ("n", _) => {
                s.go(Page::New);
                tx.focus("prompt", false);
            }
            ("h", _) => s.go(Page::Home),
            ("e", Some(id)) => s.settle(&id),
            ("l", Some(id)) => s.back = if s.back.is_some() { None } else { Some(id) },
            ("[", _) => s.toggle_side(),
            ("]", Some(_)) => s.toggle_panel(),
            ("r", Some(id)) => s.ask_rename(&id, tx),
            ("m", Some(id)) => s.open_task_menu(&id, "more", tx),
            ("d", Some(id)) => s.task_do(&id, "changes", tx),
            ("v", Some(id)) => s.task_do(&id, "preview", tx),
            ("j", _) => s.step(1),
            ("k", _) => s.step(-1),
            ("/", _) => tx.focus("prompt", false),
            ("?", _) => s.ask = Some(menus::Ask::Keys),
            _ => return false,
        },
        _ => return false,
    }
    true
}

pub fn app() -> rune::App<App> {
    rune::App::new(spec()).titlebar(rune::Titlebar::new(ui::BAR)).on_key_capture(on_key).on_ime(|s, i, tx| {
        // dead keys and the input method, for the shell: a text field takes its own
        let rune::Ime::Commit(t) = i else { return false };
        let Some(key) = s.shell.as_ref().map(|t| t.key).filter(|_| tx.focused() == Some("screen")) else { return false };
        s.type_in(key, t);
        true
    })
}

fn spec() -> AppSpec<App> {
    AppSpec {
        min_size: Some((360.0, 480.0)),
        families: ("system-ui", "ui-monospace"),
        setup: Some(|s, waker| {
            s.link.waker(&waker);
            s.waker = Some(waker.clone());
            let clicked = s.clicked.clone();
            rune_notify::on_click(move |c| {
                if let (Some((_, id)), Ok(mut list)) = (c.info.iter().find(|x| x.0 == "task"), clicked.lock()) {
                    list.push(id.clone());
                }
                waker();
            });
            s.look_here();
        }),
        poll: Some(|s, _, tx| {
            if let Some(words) = s.clip.take() {
                tx.copy(words);
            }
            let drew = s.poll();
            s.post();
            drew
        }),
        ..AppSpec::new("wisp", (1280.0, 820.0), App::start, ui::view)
    }
}
