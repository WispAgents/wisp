//! A phone's own computers on the screen: the first time, signing in, the list, and the alert that says a computer
//! can't be reached.

use std::time::Duration;

use rune::{El, col, row, text};
use serde_json::Value;
use wisp_sync::client::State as Conn;
use wisp_view::model::s;

use super::{Look, button, ic, icon_button, words, wrong};
use crate::desk::{Kind, Sheet, field};
use crate::here::Stage;
use crate::icons;
use crate::pocket::{CLOUD, Flow};
use crate::state::App;
use crate::theme;
use crate::tunnel::{Way, Why};

/// How long a dropped line goes unsaid: most come back at once.
const QUIET: Duration = Duration::from_secs(2);
/// How long Retry says it's trying.
const TRIED: Duration = Duration::from_millis(1500);

/// Nothing to show yet: the first time, or a computer that doesn't answer.
pub fn view(app: &App, l: &Look) -> El {
    let c = col().key("pocket").w_full().max_w(460.0).px(24.0);
    let c = match app.pocket.current() {
        None => c.children(first(app, l)),
        Some(now) => c.children(waits(app, now, l)),
    };
    col().w_full().h_full().pt(l.top).pb(l.bottom).center().child(c)
}

fn wide(b: El) -> El {
    b.w_full().h(44.0)
}

/// The ways in: an iPhone offers Apple first, as Apple asks of an app with other sign-ins.
fn ways(l: &Look) -> El {
    let mut c = col().w_full().gap(8.0);
    let apple = (cfg!(target_os = "ios") || cfg!(debug_assertions)).then_some(("apple", "Continue with Apple"));
    for (i, (via, says)) in apple.into_iter().chain([("github", "Continue with GitHub"), ("google", "Continue with Google")]).enumerate() {
        c = c.child(wide(button(via, says, i == 0, l)).on_press(move |s: &mut App| s.pocket_in(CLOUD, via)));
    }
    c
}

fn first(app: &App, l: &Look) -> Vec<El> {
    let head = |line: &str, sub: &str| {
        vec![super::hand(64.0).mb(16.0), words("line", line, theme::title(), l.t.ink), words("sub", sub, theme::body(), l.t.mut_).mt(6.0)]
    };
    if let Some(on) = going(app, l) {
        let mut v = head("Signing in", "Your computers come next.");
        v.push(on.mt(24.0));
        return v;
    }
    let mut v = head("Your agents, on this phone", "They run on your computers. Sign in to see every computer on your account.");
    if let Flow::Failed(why) = &app.pocket.flow {
        v.push(wrong("why", why.clone(), l).role("alert").mt(20.0));
    }
    v.push(ways(l).mt(24.0));
    v.push(code(l).mt(8.0));
    v.push(other_ways(l));
    v
}

/// The ways fewer people take, as quiet lines.
fn other_ways(l: &Look) -> El {
    col().w_full().child(over_ssh(l)).child(own_grid(l))
}

fn over_ssh(l: &Look) -> El {
    row()
        .key("over-ssh")
        .role("button")
        .label("Connect to a computer over SSH")
        .focusable(true)
        .h(44.0)
        .center_y()
        .child(text("Connect to a computer over SSH").font(theme::row()).color(l.t.mut_))
        .on_press(App::tunnel_add)
}

/// Your own grid's address, for one that isn't wisp Cloud.
fn own_grid(l: &Look) -> El {
    row()
        .key("own-grid")
        .role("button")
        .label("Use your own wisp Grid")
        .focusable(true)
        .h(44.0)
        .center_y()
        .child(text("Use your own wisp Grid").font(theme::row()).color(l.t.mut_))
        .on_press(|s: &mut App, tx: &mut rune::Tx| {
            let sheet = Sheet::new("Your wisp Grid", "Continue", |s, v| {
                s.done_sheet();
                match crate::pocket::grid(v["grid"].as_str().unwrap_or("")) {
                    Ok(g) => s.pocket_in(&g, ""),
                    Err(why) => s.pocket.flow = Flow::Failed(why.to_owned()),
                }
            })
            .with(field("grid", "Its address", Kind::Address).must());
            s.open_sheet(sheet, tx);
        })
}

/// The other way in: a computer that shows a code.
fn code(l: &Look) -> El {
    col().key("by-code").w_full().child(wide(button("scan", "Scan a code", false, l)).on_press(App::pocket_scan)).child(
        words("code-how", "wisp on your computer shows one: Settings, Computers, Add your phone.", theme::small(), l.t.mut_)
            .mt(8.0)
            .mb(8.0),
    )
}

/// A sign-in on its way: what it waits for, and the way out.
fn going(app: &App, l: &Look) -> Option<El> {
    let line = |says: &str| {
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .role("status")
            .child(text(says.to_owned()).font(theme::body()).color(l.t.ink).wrap().grow(1.0).min_w(0.0))
    };
    let c = match &app.pocket.flow {
        Flow::Idle | Flow::Failed(_) => return None,
        Flow::Asking => col().w_full().child(line("Asking for a code")),
        Flow::Listing => return Some(col().w_full().child(line("Finding your computers"))),
        Flow::Browser { code, url } => {
            let url = url.clone();
            col()
                .w_full()
                .child(line("Finish in the browser, then come back"))
                .child(words("compare", "It shows this code:", theme::row(), l.t.mut_).mt(20.0))
                .child(text(code.clone()).key("the-code").font(theme::title()).color(l.t.ink).selectable(true).mt(4.0))
                .child(wide(button("open-page", "Open the page again", true, l)).mt(20.0).on_press(move |s: &mut App| s.pocket_page(&url)))
        }
    };
    Some(c.child(wide(button("cancel-in", "Cancel", false, l)).mt(8.0).on_press(App::pocket_cancel)))
}

/// The computer you were on doesn't answer, or not yet.
fn waits(app: &App, now: &Value, l: &Look) -> Vec<El> {
    let name = s(now, "name");
    if let Some(w) = app.pocket.way.as_ref().filter(|w| w.id == s(now, "id")) {
        return tunnel(app, now, w, l);
    }
    let Stage::Gone(_) = &app.here.stage else {
        let mut v = vec![super::hand(64.0).mb(16.0), words("line", format!("Connecting to {name}"), theme::title(), l.t.ink)];
        if crate::pocket::in_cloud(now) {
            v.push(words("sub", "If it was asleep, it takes up to a minute to wake.", theme::body(), l.t.mut_).mt(6.0));
        }
        return v;
    };
    let mut v = vec![
        super::hand(64.0).mb(16.0),
        words("line", format!("Can't reach {name}"), theme::title(), l.t.ink),
        words("sub", "It may be asleep or off, or wisp isn't running there.", theme::body(), l.t.mut_).mt(6.0),
        wide(button("again", "Try again", true, l)).mt(24.0).on_press(App::pocket_again),
    ];
    v.extend(others(app, now, l));
    v
}

/// A key's print has nowhere to wrap: two lines, as wide as each other.
fn halves(print: &str) -> String {
    let at = print.len().div_ceil(2);
    match (print.get(..at), print.get(at..)) {
        (Some(a), Some(b)) => format!("{a}\n{b}"),
        _ => print.to_owned(),
    }
}

/// One over SSH on its way, or what it needs before it opens.
fn tunnel(app: &App, now: &Value, w: &Way, l: &Look) -> Vec<El> {
    let name = s(now, "name");
    let head = |line: String, sub: &str| {
        vec![
            super::hand(64.0).mb(16.0),
            words("line", line, theme::title(), l.t.ink),
            words("sub", sub.to_owned(), theme::body(), l.t.mut_).mt(6.0),
        ]
    };
    let c = now.clone();
    let mut v = match &w.why {
        None => return head(format!("Connecting to {name}"), w.step),
        Some(why @ (Why::Password | Why::Wrong)) => {
            let mut v = if *why == Why::Wrong {
                head("That password didn't work".to_owned(), &format!("Try the one you sign in to {name} with."))
            } else {
                head(
                    format!("{name} doesn't know this phone yet"),
                    "Give your password there once. After that this phone's own key opens it.",
                )
            };
            v.push(
                wide(button("word", "Enter your password", true, l))
                    .mt(24.0)
                    .on_press(move |a: &mut App, tx: &mut rune::Tx| a.tunnel_password(&c, tx)),
            );
            v.push(wide(button("copy-key", "Copy this phone's key", false, l)).mt(8.0).on_press(App::tunnel_key));
            v.push(wide(button("again", "Try again", false, l)).mt(8.0).on_press(App::pocket_again));
            v
        }
        Some(Why::Key(print)) => {
            let mut v = head(
                format!("{name} has a new key"),
                "It was set up again, or something else is answering in its place. Trust it only if you know why it changed.",
            );
            v.push(text(halves(print)).key("print").font(theme::CODE).color(l.t.mut_).wrap().selectable(true).mt(12.0));
            let print = print.clone();
            v.push(wide(button("trust", "Trust the new key", true, l)).mt(24.0).on_press(move |a: &mut App| a.tunnel_trust(&c, &print)));
            v
        }
        Some(Why::Else(why)) => {
            let mut v = head(format!("Can't reach {name}"), why);
            v.push(wide(button("again", "Try again", true, l)).mt(24.0).on_press(App::pocket_again));
            v
        }
    };
    v.extend(others(app, now, l));
    v
}

fn others(app: &App, now: &Value, l: &Look) -> Vec<El> {
    let mut v = Vec::new();
    if app.pocket.list.len() > 1 {
        v.push(words("others", "Your other computers", theme::small_b(), l.t.mut_).mt(24.0).mb(4.0));
        let others = app.pocket.list.iter().filter(|c| s(c, "id") != s(now, "id"));
        v.push(col().w_full().children(others.map(|c| computer(app, c, l))));
    }
    v.push(wide(button("to-computers", "Computers and accounts", false, l)).mt(16.0).on_press(|s: &mut App| s.show_pocket(true)));
    v
}

/// One computer: its name, how it stands, and a tap opens it.
fn computer(app: &App, c: &Value, l: &Look) -> El {
    let id = s(c, "id").to_owned();
    let here = app.pocket.current().is_some_and(|x| s(x, "id") == id);
    let says = if here && app.loaded && app.conn == Conn::Live {
        "You're on it"
    } else if here {
        "Can't be reached right now"
    } else {
        match app.pocket.up.get(&id) {
            Some(true) => "On",
            Some(false) => "Off, or wisp isn't running there",
            None => "",
        }
    };
    let i = if s(c, "computer").is_empty() && !crate::tunnel::is(c) { &icons::CLOUD } else { &icons::PC };
    row()
        .key(format!("pc-{id}"))
        .role("button")
        .label(format!("{}, {says}", s(c, "name")))
        .focusable(true)
        .w_full()
        .min_h(56.0)
        .gap(12.0)
        .center_y()
        .child(ic(i, 20.0, l.t.mut_))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(s(c, "name").to_owned()).font(theme::body()).color(l.t.ink).truncate())
                .children((!says.is_empty()).then(|| text(says).font(theme::small()).color(l.t.mut_).truncate())),
        )
        .children(here.then(|| ic(&icons::CHECK, 16.0, l.t.ink)))
        .on_press(move |s: &mut App| s.pocket_open(&id))
}

/// One this phone was told about itself, so it can be let go here.
fn own(app: &App, c: &Value, l: &Look) -> El {
    let (id, name) = (s(c, "id").to_owned(), s(c, "name").to_owned());
    row().w_full().center_y().child(computer(app, c, l).grow(1.0).min_w(0.0)).child(
        icon_button(&format!("forget-{id}"), &icons::X, &format!("Forget {name}"), l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
            let m = rune::PopupMenu::new()
                .item(rune::PopupItem::new("forget", "Forget on this phone"))
                .item(rune::PopupItem::new("no", "Keep it"));
            let (at, id) = (format!("forget-{id}"), id.clone());
            tx.popup_menu(m, at.as_str(), move |a: &mut App, picked, _| {
                if picked == Some("forget") {
                    a.tunnel_forget(&id);
                }
            });
        }),
    )
}

/// Every computer of this phone, over the page.
pub fn list(app: &App, l: &Look) -> El {
    let bar = row()
        .w_full()
        .h(52.0)
        .center_y()
        .child(text("Computers").font(theme::title()).color(l.t.ink).grow(1.0))
        .child(icon_button("shut-pocket", &icons::X, "Close", l).on_press(|s: &mut App| s.show_pocket(false)));
    let mut c = col().w_full().max_w(560.0).px(20.0).pb(24.0 + l.bottom);
    for a in &app.pocket.accounts {
        let key = s(a, "key").to_owned();
        let on = format!("{} on {}", s(a, "handle"), crate::here::short(s(a, "grid")));
        c = c
            .child(text(on).font(theme::small_b()).color(l.t.mut_).truncate().mt(20.0).mb(4.0))
            .children(app.pocket.list.iter().filter(|x| s(x, "account") == key).map(|x| computer(app, x, l)))
            .child(
                row().child(
                    button(&format!("out-{key}"), "Sign out", false, l)
                        .mt(8.0)
                        .on_press(move |_: &mut App, tx: &mut rune::Tx| App::ask_pocket_out(&key, tx)),
                ),
            );
    }
    let loose: Vec<El> = app.pocket.list.iter().filter(|x| s(x, "account").is_empty()).map(|x| own(app, x, l)).collect();
    if !loose.is_empty() {
        c = c.child(text("Over SSH").font(theme::small_b()).color(l.t.mut_).mt(20.0).mb(4.0)).children(loose);
    }
    c = c.child(words("more", "Add an account", theme::row_b(), l.t.ink).mt(32.0).mb(12.0));
    if let Flow::Failed(why) = &app.pocket.flow {
        c = c.child(wrong("why", why.clone(), l).role("alert").mb(12.0));
    }
    c = c.child(going(app, l).unwrap_or_else(|| ways(l).child(code(l)).child(other_ways(l))));
    super::holds(col().key("pocket-list"))
        .role("dialog")
        .label("Computers")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(l.t.bg)
        .pt(l.top)
        .child(row().w_full().center().child(row().w_full().max_w(560.0).px(20.0).child(bar)))
        .child(
            col()
                .key("pocket-all")
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(rune::ScrollSpec::default())
                .child(row().w_full().center().child(c)),
        )
}

/// Whether it's time to say the line is down. What was loaded stays to be read; this goes by itself.
fn gone(app: &App) -> bool {
    app.loaded
        && match app.conn {
            Conn::Live => false,
            Conn::Incompatible => true,
            _ => app.pocket.since.is_some_and(|t| t.elapsed() >= QUIET),
        }
}

/// What can't be reached, and what's being done about it.
fn says(app: &App) -> (String, String) {
    let name = app.home_name();
    if app.conn == Conn::Incompatible {
        ("Update wisp".to_owned(), "This app and its wisp are too far apart. Update both.".to_owned())
    } else if app.is_local() {
        ("Can't reach wisp".to_owned(), "Trying again".to_owned())
    } else if app.on_cloud().is_some() {
        (format!("Can't reach {name}"), "Trying again".to_owned())
    } else {
        ("Can't reach your computer".to_owned(), format!("Trying {}", called(&name)))
    }
}

/// A computer behind a grid by its own name: `studio--ana.grid.trywisp.dev` is `studio`.
fn called(name: &str) -> &str {
    name.split_once("--").filter(|(own, grid)| !own.is_empty() && grid.contains('.')).map_or(name, |x| x.0)
}

/// How much of the page the alert takes, its margin with it: what's drawn over the page starts under it.
pub fn away_h(app: &App) -> f32 {
    if !gone(app) {
        0.0
    } else if stacked(app) {
        108.0
    } else if app.conn == Conn::Incompatible {
        // its words take two lines
        80.0
    } else {
        68.0
    }
}

/// Two things to press don't fit beside the words on a phone.
fn stacked(app: &App) -> bool {
    app.pocket.list.len() > 1 && app.conn != Conn::Incompatible
}

/// The alert over a phone's page.
pub fn away(app: &App, l: &Look) -> Option<El> {
    gone(app).then(|| row().key("away-place").w_full().px(12.0).pt(8.0).child(alert("away", app, stacked(app), l)))
}

/// The same in the sidebar, which is narrow: what to press has a line of its own.
pub fn lost(app: &App, l: &Look) -> Option<El> {
    gone(app).then(|| alert("lost", app, true, l).mb(4.0))
}

fn alert(key: &'static str, app: &App, stacked: bool, l: &Look) -> El {
    let (title, under) = says(app);
    let apart = app.conn == Conn::Incompatible;
    let under = text(under).font(theme::small()).color(l.t.mut_);
    let under = if apart { under.wrap() } else { under.truncate() };
    let act = |id: &str, label: &str, c: rune::Color| {
        row()
            .key(format!("{key}-{id}"))
            .role("button")
            .label(label.to_owned())
            .focusable(true)
            .h(l.tall(32.0))
            .px(8.0)
            .center()
            .radius(theme::round(8.0))
            .hover_fill(l.t.ask.alpha(0.12))
            .child(text(label.to_owned()).font(theme::row_b()).color(c).nowrap())
    };
    // a try can fail before the finger is up: the press is answered for a moment either way
    let trying = app.pocket.tried.is_some_and(|t| t.elapsed() < TRIED);
    let mut acts = Vec::new();
    if !apart {
        if app.pocket.list.len() > 1 {
            acts.push(act("switch", "Switch", l.t.ink).on_press(|s: &mut App| s.show_pocket(true)));
        }
        let (label, c) = if trying { ("Trying", l.t.mut_) } else { ("Retry", l.t.ink) };
        acts.push(act("retry", label, c).on_press(App::try_line));
    }
    let title = text(title).font(theme::row_b()).color(l.t.ink).wrap();
    let mut said = col().grow(1.0).min_w(0.0).child(title).child(under);
    let mut r = row().key(key).role("status").w_full().px(12.0).py(8.0).gap(12.0).radius(theme::round(12.0)).fill(l.t.warm());
    if stacked && !acts.is_empty() {
        // the last word ends where the card's words would
        said = said.child(row().ml(-8.0).children(acts));
        acts = Vec::new();
    } else {
        r = r.center_y();
    }
    r.child(ic(&icons::PC_OFF, 20.0, l.t.ask)).child(said).children(acts)
}

impl App {
    /// Tries the line now, not when its turn comes.
    fn try_line(&mut self) {
        self.pocket.tried = Some(crate::sys::Instant::now());
        self.link.try_now();
        self.pocket_look();
        self.link.wake_ms(u64::try_from(TRIED.as_millis()).unwrap_or_default() + 50);
    }

    pub fn show_pocket(&mut self, on: bool) {
        self.pocket.open = on;
        self.drawer = false;
        if on {
            self.pocket_look();
        }
    }

    fn ask_pocket_out(key: &str, tx: &mut rune::Tx) {
        let key = key.to_owned();
        let m = rune::PopupMenu::new()
            .item(rune::PopupItem::new("out", "Sign out on this phone"))
            .item(rune::PopupItem::new("no", "Stay signed in"));
        let at = format!("out-{key}");
        tx.popup_menu(m, at.as_str(), move |s: &mut Self, picked, _| {
            if picked == Some("out") {
                s.pocket_out(&key);
            }
        });
    }
}
