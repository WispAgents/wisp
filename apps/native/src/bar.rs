//! The app among the computer's other apps: one copy at a time, the menu bar on a Mac, and what closing its window means.

use std::fs::File;
use std::path::Path;
use std::sync::OnceLock;

use rune::{MenuItem, Shortcut, Tx};

use crate::state::{App, Page};

/// How the system knows it: the same as the app before it, so what you allowed that one (notifications, the microphone)
/// and where you keep it stay.
pub const ID: &str = "dev.wisp.app";

/// A window of one task is a run of its own, beside the app's.
fn part_of_another() -> bool {
    std::env::var_os(crate::here::ONE).is_some()
}

/// Whether this run is the app. When a copy is open already, that one comes to the front and this one is to end.
#[must_use]
pub fn is_first() -> bool {
    let set = |k: &str| std::env::var_os(k).is_some();
    // one a developer points at a wisp of theirs runs beside the installed one
    if part_of_another() || set("WISP_URL") {
        return true;
    }
    let port = crate::own::asked_port().filter(|p| *p != 4477);
    if cfg!(target_os = "macos")
        && let Some(app) = std::env::current_exe().ok().as_deref().and_then(bundle)
    {
        // Finder, the Dock and `open` reach the copy that's open by themselves. `wisp` in a terminal starts the program
        // inside, which macOS takes for another app
        return claim(port) || !shown(app);
    }
    rune::single_instance(&port.map_or_else(|| ID.to_owned(), |p| format!("{ID}.p{p}")))
}

/// The bundle a program is in.
pub(crate) fn bundle(exe: &Path) -> Option<&Path> {
    exe.ancestors().find(|a| a.extension().is_some_and(|e| e == "app"))
}

/// Set for the app `shown` starts, should macOS know of no open copy: it's the last one to try.
const SENT: &str = "WISP_NATIVE_SENT";

/// Held until this process ends, however it ends.
fn claim(port: Option<u16>) -> bool {
    static HELD: OnceLock<File> = OnceLock::new();
    let name = port.map_or_else(|| "open".to_owned(), |p| format!("open-{p}"));
    let Some(p) = crate::here::kept_in().map(|f| f.with_file_name(name)) else { return true };
    let _ = p.parent().map(std::fs::create_dir_all);
    let Ok(f) = File::options().create(true).truncate(false).write(true).open(p) else { return true };
    match f.try_lock() {
        Ok(()) => HELD.set(f).is_ok(),
        // a disk that knows no locks holds nobody back
        Err(e) => !matches!(e, std::fs::TryLockError::WouldBlock),
    }
}

fn shown(app: &Path) -> bool {
    if std::env::var_os(SENT).is_some() {
        return true;
    }
    let mut c = std::process::Command::new("/usr/bin/open");
    c.args(["--env", &format!("{SENT}=1")]).arg(app).status().is_ok_and(|x| x.success())
}

fn item(title: &str, keys: &str, does: fn(&mut App, &mut Tx)) -> MenuItem<App> {
    let m = MenuItem::new(title, does);
    // the page's own key comes first: with a box open over it, it may mean something else there
    match keys.parse::<Shortcut>() {
        Ok(k) => m.key_equivalent(k).keys_first(),
        Err(_) => m,
    }
}

/// The installers' own check (`qa/desktop-v2.mjs`) closes and quits the app as its user does, by a word in this file.
/// With `WISP_NATIVE_QA_HIDDEN` its window can't be seen, so it can run on a computer someone is using.
const ASKS: &str = "WISP_NATIVE_QA_ASKS";

/// What it asked for last.
pub type Asked = std::sync::Arc<std::sync::Mutex<Option<String>>>;

/// Watches for that file, when there is one to watch for.
pub fn heed(asked: &Asked, waker: &rune::Waker) {
    let Some(f) = std::env::var_os(ASKS).map(std::path::PathBuf::from) else { return };
    let (asked, waker) = (asked.clone(), waker.clone());
    std::thread::spawn(move || {
        loop {
            if let Ok(word) = std::fs::read_to_string(&f) {
                let _ = std::fs::remove_file(&f);
                *asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(word);
                waker();
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

/// Does what it asked. True when it asked for something: a call's own window has to hear of it too.
pub fn obey(s: &mut App, tx: &mut Tx) -> bool {
    static UNSEEN: std::sync::Once = std::sync::Once::new();
    UNSEEN.call_once(|| {
        // before the first frame. Not zero: macOS stops drawing a window nobody could see
        if std::env::var_os("WISP_NATIVE_QA_HIDDEN").is_some() {
            tx.instant();
            tx.set_window_opacity(0.01);
        }
    });
    let word = s.told.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
    match word.as_deref() {
        Some("quit") => tx.quit(),
        Some("close") if s.shut_tab(tx.focused()) => {}
        Some("close") => tx.close_window(),
        // a call's window on the desktop can't be tried without a call, nor a call without someone to speak
        #[cfg(debug_assertions)]
        Some(w) if w.starts_with("call ") => s.pretend_says(&w[5..]),
        // left for another app: a window nobody sees never had the keys to lose
        #[cfg(debug_assertions)]
        Some("leave") => s.in_front(false),
        #[cfg(debug_assertions)]
        Some("return") => s.in_front(true),
        #[cfg(debug_assertions)]
        Some("sink") => s.sink_call_now(),
        #[cfg(debug_assertions)]
        Some("lift") => s.lift_call(),
        // the key, without pressing it over whatever its user is in
        #[cfg(debug_assertions)]
        Some("key down") => {
            s.key_down(tx);
        }
        #[cfg(debug_assertions)]
        Some("tray") => {
            s.tray_pressed(tx);
        }
        #[cfg(debug_assertions)]
        Some("option c") => {
            s.call_key(tx);
        }
        #[cfg(debug_assertions)]
        Some("key up") => {
            s.key_up();
        }
        #[cfg(debug_assertions)]
        Some(w) if w.starts_with("anywhere ") => {
            s.drafts.insert(crate::anywhere::KEY.to_owned(), rune::TextEdit::new(&w[9..]));
            s.anywhere_send();
        }
        #[cfg(debug_assertions)]
        Some("end call") => s.hang_up(),
        // a page in a web view can't be tried without a window: this opens the first one in the answer
        Some("open page") if cfg!(debug_assertions) => {
            let Page::Task(id) = s.page.clone() else { return false };
            let of = |t: &crate::state::Turn| {
                let i = t.blocks.iter().position(|b| wisp_view::model::s(b, "type") == "preview")?;
                Some((format!("{}:{i}", t.id), wisp_view::model::s(&t.blocks[i], "url").to_owned(), crate::cover::size(&t.blocks[i])))
            };
            if let Some((at, url, size)) = s.turns.iter().rev().find_map(of) {
                s.show_live(&id, &at, &url, size);
            }
        }
        _ => {}
    }
    word.is_some()
}

/// What this system expects of an app: on a Mac a menu bar, and a window that closes without ending the app; elsewhere
/// closing is quitting. Linux has no menus of its own, so the app draws them.
#[must_use]
pub fn dress(app: rune::App<App>) -> rune::App<App> {
    let drawn = |s: &mut App, req: rune::PopupMenuRequest, _: &mut Tx| {
        s.menu_in.clear();
        s.menu = Some(req);
    };
    let mut app = app.on_popup_menu(drawn).in_window_popup_menus(cfg!(debug_assertions) && std::env::var_os("WISP_NATIVE_MENUS").is_some());
    if std::env::var_os("WISP_NATIVE_QA_HIDDEN").is_some() {
        app = app.open_inactive().accessory();
    }
    if !cfg!(target_os = "macos") {
        return app;
    }
    #[cfg(target_os = "macos")]
    wisp_mac::widen_menus();
    if !part_of_another() {
        app = app.keep_running();
    }
    app.standard_menus()
        .menu_item(item("Settings\u{2026}", "cmd+,", |s, _| s.go(Page::Settings(crate::settings::Part::General))))
        .menu_item(item("New Task", "cmd+n", App::new_task).menu("File"))
        .menu_item(item("Search\u{2026}", "cmd+k", App::open_find).menu("File"))
        .menu_item(item("Show or Hide the Sidebar", "cmd+b", |s, _| s.toggle_side()).menu("View"))
        .menu_item(MenuItem::separator().menu("View"))
        .menu_item(item("Actual Size", "cmd+0", |s, _| s.size_key(0)).menu("View"))
        .menu_item(item("Zoom In", "cmd+=", |s, _| s.size_key(1)).menu("View"))
        .menu_item(item("Zoom Out", "cmd+-", |s, _| s.size_key(-1)).menu("View"))
        .menu_item(MenuItem::separator().menu("View"))
        .menu_item(item("Enter Full Screen", "ctrl+cmd+f", |_, tx| tx.toggle_full_screen()).menu("View"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_is_found_from_the_program_in_it() {
        assert_eq!(bundle(Path::new("/Applications/wisp.app/Contents/MacOS/wisp")), Some(Path::new("/Applications/wisp.app")));
        assert_eq!(bundle(Path::new("/usr/bin/wisp")), None);
    }

    #[test]
    fn every_menu_key_is_one() {
        for k in ["cmd+,", "cmd+n", "cmd+k", "cmd+b", "cmd+0", "cmd+=", "cmd+-", "ctrl+cmd+f"] {
            assert!(k.parse::<Shortcut>().is_ok(), "{k}");
        }
    }
}
