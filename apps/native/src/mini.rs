//! Something an answer made to be used, not read: a small app its agent wrote, or a video, in a card over the task. The
//! page can't reach the network, wisp or your files: it can keep its state, and offer words for you to send.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::For;
use crate::state::App;
use crate::web::Web;

/// The most bytes of HTML a block may carry, of state it may keep, and of words it may offer.
const HTML: usize = 200_000;
const STATE: usize = 32_000;
const WORDS: usize = 20_000;

const CLOSED: &str =
    "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:";

const BASE: &str = "*,*::before,*::after{box-sizing:border-box}html,body{margin:0}body{font:14px/1.5 var(--sans);color:var(--ink);background:var(--surface);padding:16px;overflow-wrap:break-word}img,svg,video,canvas{max-width:100%}button,input,select,textarea{font:inherit;color:inherit}";

const BRIDGE: &str = "(()=>{const post=(m)=>window.ipc&&window.ipc.postMessage(JSON.stringify(m));let {state:st,scheme:th}=INIT;window.wisp=Object.freeze({get state(){return st},get theme(){return th},save(s){st=s===undefined?null:JSON.parse(JSON.stringify(s));post({t:'save',state:st})},send(t){post({t:'send',text:String(t)})}});window.alert=window.confirm=window.prompt=()=>{};const fit=()=>document.documentElement.classList.toggle('narrow',innerWidth<520);const tall=()=>post({t:'tall',h:Math.ceil(document.body.getBoundingClientRect().height)});addEventListener('DOMContentLoaded',()=>{fit();tall();new ResizeObserver(tall).observe(document.body)});addEventListener('resize',fit)})()";

pub struct Mini {
    pub task: String,
    pub turn: String,
    /// the block it is, as the turn keeps its state (`app:3`); empty: a video
    pub key: String,
    pub title: String,
    html: String,
    pub web: Option<Web>,
    /// it runs in its place in the answer; else in a card over the task
    pub here: bool,
    /// how tall its page says it is
    pub tall: f32,
    /// words it offers to send
    pub offer: String,
    pub wrong: String,
}

/// A height a page says, held to what the conversation gives it.
fn tall(h: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation)] // held well inside
    let h = h.clamp(0.0, 1000.0) as f32;
    h
}

fn tokens(dark: bool) -> &'static str {
    if dark {
        "--bg:#111111;--bg-2:#0c0c0c;--surface:#111111;--surface-2:#1b1b1b;--ink:#ededed;--ink-2:#d4d4d4;--muted:#9a9a9a;--faint:#707070;--line:#262626;--line-2:#333333;--accent:#ededed;--accent-ink:#111111;--accent-soft:#1e1e1e;--good:#4cc38a;--warn:#f0a33e;--bad:#f2857d;--info:#6ea8fe;--add-bg:#12271d;--del-bg:#2d1716;--shadow-1:none;--shadow-2:none;--radius:10px;--sans:system-ui,sans-serif;--mono:ui-monospace,Menlo,monospace;--display:system-ui,sans-serif;color-scheme:dark"
    } else {
        "--bg:#ffffff;--bg-2:#f7f7f5;--surface:#ffffff;--surface-2:#f3f3f1;--ink:#171717;--ink-2:#333333;--muted:#666666;--faint:#8f8f8f;--line:#e6e6e3;--line-2:#d9d9d6;--accent:#171717;--accent-ink:#ffffff;--accent-soft:#efefec;--good:#157a4a;--warn:#a3610a;--bad:#c0392b;--info:#2563eb;--add-bg:#e7f5ed;--del-bg:#fbeae8;--shadow-1:none;--shadow-2:none;--radius:10px;--sans:system-ui,sans-serif;--mono:ui-monospace,Menlo,monospace;--display:system-ui,sans-serif;color-scheme:light"
    }
}

/// The page around an agent's HTML: wisp's colours, its state, then its own.
fn page(html: &str, state: &Value, dark: bool) -> String {
    framed(html, state, dark, BRIDGE)
}

/// The same with another script before the page's own.
#[must_use]
pub fn framed(html: &str, state: &Value, dark: bool, bridge: &str) -> String {
    let init = json!({ "state": state, "scheme": if dark { "dark" } else { "light" } }).to_string().replace('<', "\\u003c");
    let bridge = bridge.replacen("INIT", &init, 1);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style>:root{{{}}}</style><style>{BASE}</style><script>{bridge}</script></head><body>{html}</body></html>",
        tokens(dark)
    )
}

/// An address as it's put in a page.
fn quoted(url: &str) -> String {
    url.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
}

fn film(url: &str) -> String {
    format!(
        "<!doctype html><meta charset=\"utf-8\"><style>html,body{{margin:0;height:100%;background:#000}}html{{overflow:hidden}}video{{display:block;width:100%;height:100%;object-fit:contain}}</style><video src=\"{}\" controls autoplay playsinline></video>",
        quoted(url)
    )
}

impl App {
    /// Runs the small app of an answer, where you left it.
    pub fn run_mini(&mut self, task: &str, turn: &str, i: usize, b: &Value) {
        if !crate::web::CAN {
            self.visit = Some(self.link.address(&format!("/#/s/{task}")));
            return;
        }
        let html = s(b, "html");
        let title = if s(b, "title").is_empty() { "A small app" } else { s(b, "title") }.to_owned();
        if html.trim().is_empty() || html.len() > HTML {
            let why = if html.len() > HTML { "larger than 200 KB" } else { "empty" };
            return self.say(format!("{title} can't be shown: it's {why}"));
        }
        let key = format!("app:{i}");
        let kept = self.turns_of(task).iter().find(|t| t.id == turn).and_then(|t| t.apps.get(&key)).cloned();
        let state = kept.or_else(|| b.get("state").cloned()).unwrap_or(Value::Null);
        self.mini = Some(Mini {
            task: task.to_owned(),
            turn: turn.to_owned(),
            key,
            title,
            html: html.to_owned(),
            here: true,
            tall: b.get("height").and_then(Value::as_f64).map_or(0.0, tall),
            web: crate::web::CAN.then(|| Web::page(page(html, &state, self.dark_now.get()), CLOSED.to_owned())),
            offer: String::new(),
            wrong: String::new(),
        });
        self.covers.end();
        self.reveal = Some("live".to_owned());
    }

    /// The same one, going on in a card with more room.
    pub fn mini_larger(&mut self) {
        if let Some(m) = &mut self.mini {
            m.here = false;
            self.card = Some(crate::ui::Card::Mini);
        }
    }

    /// Plays a video an answer made.
    pub fn play(&mut self, task: &str, path: &str, title: &str) {
        let url = self.on(task).address(&crate::pics::file_of(task, path));
        if !crate::web::CAN {
            self.visit = Some(url);
            return;
        }
        let from = url.split('/').take(3).collect::<Vec<_>>().join("/");
        let only = format!("default-src 'none'; style-src 'unsafe-inline'; media-src {from}");
        self.mini = Some(Mini {
            task: task.to_owned(),
            turn: String::new(),
            key: String::new(),
            title: title.to_owned(),
            html: String::new(),
            here: false,
            tall: 0.0,
            web: Some(Web::page(film(&url), only)),
            offer: String::new(),
            wrong: String::new(),
        });
        self.card = Some(crate::ui::Card::Mini);
    }

    pub fn end_mini(&mut self) {
        if self.mini.take().is_some_and(|m| !m.here) {
            self.card = None;
        }
    }

    /// The app from its beginning, as its agent wrote it.
    pub fn restart_mini(&mut self) {
        let dark = self.dark_now.get();
        if let Some(m) = &mut self.mini {
            m.offer.clear();
            m.web = Some(Web::page(page(&m.html, &Value::Null, dark), CLOSED.to_owned()));
        }
        self.keep_mini(&Value::Null);
    }

    fn keep_mini(&mut self, state: &Value) {
        let Some(m) = &self.mini else { return };
        if state.to_string().len() > STATE {
            return;
        }
        let (task, turn, key) = (m.task.clone(), m.turn.clone(), m.key.clone());
        let a = json!({ "id": task, "turnId": turn, "block": key, "state": state });
        self.on(&task).cmd("runtime.appState", a, For::Other);
        if let Some(t) = self.turns.iter_mut().find(|t| t.id == turn) {
            t.apps.insert(key, state.clone());
        }
    }

    /// The words it offered: sent, or put in the box to change first.
    pub fn take_offer(&mut self, send: bool, tx: &mut rune::Tx) {
        let Some(m) = &mut self.mini else { return };
        let (task, words) = (m.task.clone(), std::mem::take(&mut m.offer));
        if send {
            self.answer(&task, None, &words);
            return;
        }
        self.end_mini();
        if let Some(d) = self.draft() {
            let had = d.text.trim_end().to_owned();
            *d = rune::TextEdit::new(if had.is_empty() { words } else { format!("{had}\n\n{words}") });
        }
        tx.focus("prompt", false);
    }

    pub fn poll_mini(&mut self) -> bool {
        // closed by the key every card closes with
        if self.mini.as_ref().is_some_and(|m| !m.here) && self.card != Some(crate::ui::Card::Mini) {
            self.mini = None;
            return true;
        }
        let waker = self.waker.clone();
        let Some(m) = &mut self.mini else { return false };
        let Some(w) = &mut m.web else { return false };
        if let Err(e) = w.fill(waker) {
            (m.wrong, m.web) = (e, None);
            return true;
        }
        let said = w.take();
        for x in &said {
            match s(x, "t") {
                // the last of several a frame is the one that counts
                "send" if !s(x, "text").trim().is_empty() => {
                    if let Some(m) = &mut self.mini {
                        m.offer = s(x, "text").chars().take(WORDS).collect();
                    }
                }
                "tall" => {
                    if let (Some(m), Some(h)) = (&mut self.mini, x.get("h").and_then(Value::as_f64)) {
                        m.tall = tall(h);
                    }
                }
                _ => {}
            }
        }
        if let Some(x) = said.iter().rfind(|x| s(x, "t") == "save") {
            self.keep_mini(x.get("state").unwrap_or(&Value::Null));
        }
        !said.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{film, page};
    use serde_json::json;

    #[test]
    fn an_apps_state_cant_end_its_script() {
        let p = page("<b>hi</b>", &json!({ "note": "</script><script>x" }), true);
        assert!(!p.contains("</script><script>x") && p.contains("\\u003c/script>"), "{p}");
        assert!(p.ends_with("<body><b>hi</b></body></html>"));
    }

    #[test]
    fn a_videos_address_stays_an_address() {
        assert!(film("http://a/x?a=1&b=\"><script>").contains("src=\"http://a/x?a=1&amp;b=&quot;>&lt;script>\""));
    }
}
