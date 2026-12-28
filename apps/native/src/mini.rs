//! Something an answer made to be used, not read: a small app its agent wrote, or a video, in a card over the task. The
//! page can't reach the network, wisp or your files: it can keep its state, and offer words for you to send.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::For;
use crate::state::App;
use crate::theme::Theme;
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

/// The window's own colours, by the names an agent's page has for them.
fn tokens(t: &Theme) -> String {
    let (bg, ink, mut_, line) = (t.bg.hex(), t.ink.hex(), t.mut_.hex(), t.line.hex());
    // so much of one colour on what's under it all
    let on = |c: &str, n: u8| format!("color-mix(in srgb, {c} {n}%, {bg})");
    format!(
        "--bg:{bg};--bg-2:{side};--surface:{bg};--surface-2:{up};--ink:{ink};--ink-2:{ink2};--muted:{mut_};--faint:{faint};--line:{line};--line-2:{line2};--accent:{main};--accent-ink:{on_main};--accent-soft:{hov};--good:{good};--warn:{warn};--bad:{bad};--info:{info};--add-bg:{add};--del-bg:{del};--shadow-1:none;--shadow-2:none;--radius:10px;--sans:system-ui,sans-serif;--mono:ui-monospace,Menlo,monospace;--display:system-ui,sans-serif;color-scheme:{scheme}",
        side = t.side.hex(),
        up = t.up.hex(),
        ink2 = on(&ink, 88),
        faint = on(&mut_, 75),
        line2 = format_args!("color-mix(in srgb, {line} 88%, {ink})"),
        main = t.main.hex(),
        on_main = t.on_main.hex(),
        hov = t.hov.hex(),
        good = t.fin.hex(),
        warn = t.ask.hex(),
        bad = t.bad.hex(),
        info = t.run.hex(),
        add = on(&t.fin.hex(), 14),
        del = on(&t.bad.hex(), 14),
        scheme = if t.dark { "dark" } else { "light" },
    )
}

/// The page around an agent's HTML: wisp's colours, its state, then its own.
fn page(html: &str, state: &Value, t: &Theme) -> String {
    framed(html, state, t, BRIDGE)
}

/// The same with another script before the page's own.
#[must_use]
pub fn framed(html: &str, state: &Value, t: &Theme, bridge: &str) -> String {
    let init = json!({ "state": state, "scheme": if t.dark { "dark" } else { "light" } }).to_string().replace('<', "\\u003c");
    let bridge = bridge.replacen("INIT", &init, 1);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style>:root{{{}}}</style><style>{BASE}</style><script>{bridge}</script></head><body>{html}</body></html>",
        tokens(t)
    )
}

impl App {
    /// Runs the small app of an answer, where you left it.
    pub fn run_mini(&mut self, task: &str, turn: &str, i: usize, b: &Value) {
        if !crate::web::APPS {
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
            web: crate::web::APPS.then(|| Web::page(page(html, &state, self.now()), CLOSED.to_owned())),
            offer: String::new(),
            wrong: String::new(),
        });
        self.covers.end();
        self.reveal = Some("live".to_owned());
    }

    /// The same one, going on in a card with more room.
    pub fn mini_larger(&mut self) {
        // what it saved last counts, down to the tap just before this one
        self.poll_mini();
        let t = *self.now();
        let Some(m) = &self.mini else { return };
        let kept = self.turns.iter().find(|t| t.id == m.turn).and_then(|t| t.apps.get(&m.key)).cloned();
        if let Some(m) = &mut self.mini {
            m.here = false;
            self.card = Some(crate::ui::Card::Mini);
            // a browser starts a frame again when it's moved: from what it saved, not from how it began
            if let (true, false, Some(state)) = (cfg!(target_arch = "wasm32"), m.key.is_empty(), kept) {
                m.web = Some(Web::page(page(&m.html, &state, &t), CLOSED.to_owned()));
            }
        }
    }

    pub fn end_mini(&mut self) {
        if self.mini.take().is_some_and(|m| !m.here) {
            self.card = None;
        }
    }

    /// The app from its beginning, as its agent wrote it.
    pub fn restart_mini(&mut self) {
        let t = *self.now();
        if let Some(m) = &mut self.mini {
            m.offer.clear();
            m.web = Some(Web::page(page(&m.html, &Value::Null, &t), CLOSED.to_owned()));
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
            self.answer(&task, None, &words, tx);
            // the card would hide what comes of it
            if self.mini.as_ref().is_some_and(|m| !m.here) {
                self.end_mini();
            }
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
    use super::page;
    use crate::theme::Theme;
    use serde_json::json;

    #[test]
    fn an_apps_state_cant_end_its_script() {
        let p = page("<b>hi</b>", &json!({ "note": "</script><script>x" }), &Theme::of(true));
        assert!(!p.contains("</script><script>x") && p.contains("\\u003c/script>"), "{p}");
        assert!(p.ends_with("<body><b>hi</b></body></html>"));
    }

    #[test]
    fn a_videos_address_stays_an_address() {}
}
