//! Noticing a call in another app (ADR-0299), to offer to listen to it: which app uses the microphone, and nothing of what
//! it hears. It's looked at only while the offer is on, and nothing about it leaves this computer.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

use rune::{El, SharedWindowSpec, Tx, WindowOptions, col, el, row, text};
use serde_json::Value;
use wisp_pad_api::{self as api, Hears};

use crate::icons;
use crate::listen::Phase;
use crate::state::App;
use crate::theme;
use crate::ui::{Look, button, ic};

/// How often it's looked at. A Mac is only asked; elsewhere a program has to run for it.
const EVERY: Duration = Duration::from_secs(if cfg!(target_os = "macos") { 3 } else { 8 });
/// An app that uses it for this many looks is on a call, not trying its microphone; one that let go for that many isn't.
const LOOKS: u32 = 2;
/// How large the offer is.
const SIZE: (f32, f32) = (360.0, 152.0);
/// macOS: on every desktop, and beside an app that fills the screen.
const EVERYWHERE: usize = 1 | 1 << 6 | 1 << 8;

/// What people are on a call in: a Mac's bundle id, the program elsewhere, and its name. A browser is one too, for what
/// has a page.
const APPS: [(&str, &str, &str); 23] = [
    ("us.zoom.", "zoom", "Zoom"),
    ("com.microsoft.teams", "ms-teams", "Teams"),
    ("com.microsoft.teams", "teams", "Teams"),
    ("com.microsoft.teams", "msteams", "Teams"),
    ("com.tinyspeck.slackmacgap", "slack", "Slack"),
    ("com.hnc.Discord", "discord", "Discord"),
    ("com.apple.FaceTime", "", "FaceTime"),
    ("com.apple.avconferenced", "", "FaceTime"),
    ("Cisco-Systems.Spark", "ciscocollabhost", "Webex"),
    ("com.webex.", "webex", "Webex"),
    ("net.whatsapp.WhatsApp", "whatsapp", "WhatsApp"),
    ("ru.keepcoder.Telegram", "telegram", "Telegram"),
    ("org.whispersystems.signal", "signal", "Signal"),
    ("com.skype.", "skype", "Skype"),
    ("com.google.Chrome", "chrome", "Chrome"),
    ("com.google.Chrome", "google-chrome", "Chrome"),
    ("org.chromium.", "chromium", "Chromium"),
    ("company.thebrowser.", "arc", "Arc"),
    ("com.microsoft.edgemac", "msedge", "Edge"),
    ("com.brave.Browser", "brave", "Brave"),
    ("org.mozilla.", "firefox", "Firefox"),
    ("com.vivaldi.", "vivaldi", "Vivaldi"),
    ("com.apple.WebKit", "", "Safari"),
];

/// The first of these an app is known for, by its bundle id or by its program.
fn known(all: &[String]) -> Option<&'static str> {
    all.iter().find_map(|x| {
        if cfg!(target_os = "macos") {
            return APPS.iter().find(|a| x.starts_with(a.0)).map(|a| a.2);
        }
        let own = x.to_lowercase();
        let own = own.strip_suffix(".exe").unwrap_or(&own);
        APPS.iter().find(|a| !a.1.is_empty() && own == a.1).map(|a| a.2)
    })
}

#[cfg(target_os = "macos")]
fn who() -> Vec<String> {
    wisp_mac::hears::who()
}

/// Windows writes down who uses the microphone, and when they stopped: 0, they haven't.
#[cfg(any(target_os = "windows", test))]
fn from_registry(said: &str) -> Vec<String> {
    let (mut on, mut out) = ("", Vec::new());
    for line in said.lines() {
        if line.starts_with("HKEY") {
            // a program's whole path is its key, `#` for `\`; an app of the store has its own name
            on = line.trim().rsplit(['\\', '#']).next().unwrap_or_default();
        } else if line.contains("LastUsedTimeStop") && line.split_whitespace().last() == Some("0x0") {
            out.push(on.split('_').next().unwrap_or(on).rsplit('.').next().filter(|_| on.contains('_')).unwrap_or(on).to_owned());
        }
    }
    out
}

/// What records, as `PulseAudio` and `PipeWire` tell it.
#[cfg(any(all(desk, not(any(target_os = "macos", target_os = "windows"))), test))]
fn from_pactl(said: &str) -> Vec<String> {
    let of = |l: &str| Some(l.trim().strip_prefix("application.process.binary = ")?.trim_matches('"').to_owned());
    said.lines().filter_map(of).collect()
}

#[cfg(all(desk, not(target_os = "macos")))]
fn told(program: &str, args: &[&str]) -> String {
    let mut c = std::process::Command::new(program);
    c.args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    // no console window beside the app
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c.output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn who() -> Vec<String> {
    const AT: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    from_registry(&told("reg", &["query", AT, "/s", "/v", "LastUsedTimeStop"]))
}

#[cfg(all(desk, not(any(target_os = "macos", target_os = "windows"))))]
fn who() -> Vec<String> {
    from_pactl(&told("pactl", &["list", "source-outputs"]))
}

#[cfg(not(desk))]
fn who() -> Vec<String> {
    Vec::new()
}

/// What was seen, look by look, as the call it comes to.
#[derive(Debug, Default)]
struct Seen {
    now: Option<&'static str>,
    other: u32,
}

impl Seen {
    /// Whether this look changed which call it is.
    fn look(&mut self, on: Option<&'static str>) -> bool {
        if on == self.now {
            self.other = 0;
            return false;
        }
        self.other += 1;
        if self.other < LOOKS {
            return false;
        }
        (self.now, self.other) = (on, 0);
        true
    }
}

static LOOKS_NOW: AtomicBool = AtomicBool::new(false);

fn watch() {
    let mut seen = Seen::default();
    while LOOKS_NOW.load(Relaxed) {
        if seen.look(known(&who()))
            && let Some(app) = crate::afloat::handle()
        {
            let on = seen.now;
            app.update_if(move |a: &mut App, tx| a.oncall_is(on, tx));
        }
        std::thread::sleep(EVERY);
    }
}

/// The call another app is on, and the window that offers to listen to it.
#[derive(Default)]
pub struct OnCall {
    pub app: Option<&'static str>,
    window: Option<rune::WindowHandle>,
}

impl App {
    /// Looks for calls while that's switched on, and only then.
    pub fn oncall_due(&mut self) {
        let on = cfg!(desk) && self.listen_on() && self.conf(api::SETTING_OFFER) != &Value::Bool(false);
        if LOOKS_NOW.swap(on, Relaxed) == on || !cfg!(desk) {
            return;
        }
        if on {
            crate::net::apart(watch);
        } else {
            self.oncall.app = None;
            self.offer_shut();
        }
    }

    /// Another app began a call, or ended it.
    pub fn oncall_is(&mut self, app: Option<&'static str>, tx: &mut Tx) -> bool {
        self.oncall.app = app;
        self.offer_shut();
        match app {
            None => {
                // it was for that call: it's over with it
                if self.listen.as_ref().is_some_and(|l| l.call.is_some() && l.phase != Phase::Ending) {
                    self.listen_stop();
                }
            }
            Some(_) if self.listen.is_none() && self.loaded && crate::afloat::can() => {
                self.oncall.window = Some(tx.open_shared_window(self.offering()));
            }
            Some(_) => {}
        }
        true
    }

    fn offer_shut(&mut self) {
        if let Some(w) = self.oncall.window.take() {
            w.close();
        }
    }

    fn offering(&self) -> SharedWindowSpec<Self> {
        let k = self.drawn_at();
        let options = WindowOptions::default()
            .borderless(true)
            .transparent(true)
            .always_on_top(true)
            .min_size((SIZE.0 * k, SIZE.1 * k))
            .macos(|m| m.nonactivating_panel(true).shadow(true).corner_radius(12.0 * k).collection_behavior(EVERYWHERE))
            .windows(|w| w.no_activate(true).tool_window(true).undecorated_shadow(true))
            .linux(|l| l.skip_taskbar(true));
        SharedWindowSpec::new("on-call", "Listen to this call", (SIZE.0 * k, SIZE.1 * k), offer)
            .options(options)
            .open_inactive()
            .on_close(|s, _| s.oncall.window = None)
            .on_open_failed(|s, _, _| s.oncall.window = None)
            .on_created(|w| {
                let corner =
                    rune::OverlayPlacement::Edge { edge: rune::ScreenEdge::Top, margin: 40.0, align: rune::Align::End, inset: 16.0 };
                w.place(rune::DisplayTarget::UnderPointer, corner);
            })
    }
}

/// The window: which call, what listening is, and your answer. It never answers itself.
pub fn offer(app: &App, cx: &mut rune::Cx<App>) -> El {
    cx.press_cursor(rune::Cursor::Pointer);
    let k = app.drawn_at();
    cx.zoom(k);
    let (w, h) = cx.window_size();
    let t = app.worn[usize::from(app.dark.unwrap_or_else(|| cx.system_dark()))];
    let Some(on) = app.oncall.app else { return el() };
    let l = &Look {
        t,
        phone: false,
        finger: false,
        rows: app.shape.rows,
        width: w / k,
        col: w / k - 32.0,
        most: None,
        side: 0.0,
        lead: 0.0,
        trail: 0.0,
        height: h / k,
        top: 0.0,
        clock: 0.0,
        bottom: 0.0,
    };
    let says = col()
        .key("offer-words")
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(format!("You're on a call in {on}")).font(theme::row_b()).color(t.ink).truncate().w_full())
        .child(
            text("wisp can keep a note of it on the Pad. The sound isn't kept. Tell the others first.")
                .font(theme::small())
                .color(t.mut_)
                .wrap_anywhere()
                .w_full(),
        );
    let acts = row()
        .key("offer-acts")
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(button("offer-no", "Not now", false, l).on_press(App::offer_shut))
        .child(button("offer-yes", "Listen", true, l).on_press(|s: &mut App| {
            s.offer_shut();
            s.listen_start(Hears::Meeting, None);
        }));
    col()
        .key("on-call")
        .role("dialog")
        .label(format!("You're on a call in {on}"))
        .w_full()
        .h_full()
        .px(16.0)
        .py(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(t.bg)
        .border(1.0, t.line)
        .child(row().w_full().gap(12.0).items_start().child(ic(&icons::CALL, 18.0, t.mut_)).child(says))
        .child(el().grow(1.0))
        .child(acts)
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};

    use super::*;
    use crate::link::Link;

    #[test]
    fn a_call_is_one_that_lasts() {
        let mut s = Seen::default();
        let looks = [Some("Zoom"), None, Some("Zoom"), Some("Zoom"), None, Some("Zoom"), None, None];
        let said: Vec<_> = looks.into_iter().map(|x| (s.look(x), s.now)).collect();
        let zoom = Some("Zoom");
        let (same, none) = ((false, zoom), (false, None));
        assert_eq!(said, [none, none, none, (true, zoom), same, same, same, (true, None)]);
    }

    #[test]
    fn every_system_says_who_hears() {
        let win = "HKEY_CURRENT_USER\\S\\microphone\\NonPackaged\\C:#Program Files#Google#Chrome#Application#chrome.exe\r\n    LastUsedTimeStop    REG_QWORD    0x0\r\n\r\nHKEY_CURRENT_USER\\S\\microphone\\NonPackaged\\C:#x#zoom.exe\r\n    LastUsedTimeStop    REG_QWORD    0x1da\r\n\r\nHKEY_CURRENT_USER\\S\\microphone\\MSTeams_8wekyb3d8bbwe\r\n    LastUsedTimeStop    REG_QWORD    0x0\r\n";
        assert_eq!(from_registry(win), ["chrome.exe", "MSTeams"]);
        let linux =
            "Source Output #12\n\tProperties:\n\t\tapplication.name = \"Chromium input\"\n\t\tapplication.process.binary = \"chrome\"\n";
        assert_eq!(from_pactl(linux), ["chrome"]);
        let mine = if cfg!(target_os = "macos") { "com.google.Chrome.helper" } else { "chrome.exe" };
        assert_eq!(known(&["dev.wisp.app".to_owned(), mine.to_owned()]), Some("Chrome"));
        assert_eq!(known(&["com.apple.VoiceMemos".to_owned()]), None);
    }

    /// All of it is in its window, however large the app is drawn.
    #[test]
    fn the_offer_fits() {
        let mut a = App::with(Link::offline());
        a.oncall.app = Some("Chromium");
        let mut rt = Runtime::new(a, offer, SIZE, Env::new(true, 2.0));
        rt.frame(1.0 / 60.0);
        // the middle of each: half a button and the edge are under it
        let at = |k: &str| rt.find(k).unwrap();
        assert!(
            at("offer-words").1 < at("offer-yes").1 && at("offer-yes").1 <= SIZE.1 - 32.0,
            "{:?} {:?}",
            at("offer-words"),
            at("offer-yes")
        );
        assert!(at("offer-yes").0 < SIZE.0 - 16.0 && at("offer-no").0 > 16.0);
    }
}
