//! The page an agent keeps beside its task while it works (`wisp_watch`): its own, or the app it runs. A new state goes
//! into the page as it stands; only a new page is loaded again.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::panel::Tab;
use crate::state::{App, Page};
use crate::web::Web;

/// It can bring its scripts, styles and fonts from the web, and send nothing.
const CLOSED: &str = "default-src 'none'; script-src 'unsafe-inline' https:; style-src 'unsafe-inline' https:; img-src data: blob: https:; font-src data: https:; media-src data: blob:; connect-src 'none'; form-action 'none'";

const BRIDGE: &str = "(()=>{let {state:st,scheme:th}=INIT;const hs={state:new Set(),theme:new Set()};const fire=(k,v)=>hs[k].forEach((f)=>{try{f(v)}catch(e){console.error(e)}});window.wisp=Object.freeze({get state(){return st},get theme(){return th},on(k,f){if(!hs[k]||typeof f!=='function')return()=>{};hs[k].add(f);if(k==='state'&&st!==null)f(st);return()=>hs[k].delete(f)}});window.wispState=(s)=>{st=s;fire('state',st)}})()";

pub struct Watch {
    pub task: String,
    pub web: Option<Web>,
    /// why it can't be shown here
    pub wrong: String,
    rev: i64,
    seq: i64,
    drawn: crate::theme::Theme,
}

/// How often the agent opened it, as the task's row says.
fn opened(t: &Value) -> i64 {
    t.pointer("/watch/opened").and_then(Value::as_i64).unwrap_or(0)
}

/// An app on this computer, and nothing but it.
fn framed(url: &str) -> (String, String) {
    let from = url.split('/').take(3).collect::<Vec<_>>().join("/");
    let at = url.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
    let page = format!(
        "<!doctype html><meta charset=\"utf-8\"><style>html,body{{margin:0;height:100%;overflow:hidden}}iframe{{border:0;width:100%;height:100%;display:block}}</style><iframe src=\"{at}\" sandbox=\"allow-scripts allow-forms allow-same-origin\"></iframe>"
    );
    (page, format!("default-src 'none'; style-src 'unsafe-inline'; frame-src {from}"))
}

impl App {
    /// What the agent of the open task shows, if anything.
    #[must_use]
    pub fn watched(&self) -> Option<&Value> {
        let o = self.open.as_ref()?;
        let v = o.row("watch", &o.task)?;
        Some(v.get("body").filter(|b| b.is_object()).unwrap_or(v))
    }

    fn watch_html(&self) -> Option<&str> {
        let o = self.open.as_ref()?;
        let v = o.row("watch_page", &o.task)?;
        Some(s(v.get("body").filter(|b| b.is_object()).unwrap_or(v), "html")).filter(|h| !h.is_empty())
    }

    /// It comes beside its task once: when the agent opens it, or when you first look at a task that works and has one.
    /// Never over something you're reading there.
    pub fn look_watch(&mut self) {
        let Page::Task(id) = &self.page else { return };
        let Some((now, works)) = self.task(id).map(|t| (opened(t), matches!(s(t, "state"), "running" | "waiting"))) else { return };
        if now == 0 {
            // the panel stays as you go from task to task, but this one shows nothing
            if self.in_sight(Tab::Watch) {
                if self.split().is_some() { self.tidy_panel() } else { self.show(None) }
            }
            return;
        }
        let was = self.watch_seen.insert(id.clone(), now).unwrap_or(if works { 0 } else { now });
        if now > was && !self.designing() && matches!(self.panel.tab, None | Some(Tab::Preview | Tab::Notes | Tab::App)) {
            self.show(Some(Tab::Watch));
        }
    }

    /// Keeps the page what it should be. True: something to draw.
    pub fn poll_watch(&mut self) -> bool {
        let wanted = self.in_sight(Tab::Watch) && matches!(self.page, Page::Task(_));
        let Some((w, id)) = self.watched().filter(|_| wanted).cloned().zip(self.open.as_ref().map(|o| o.task.clone())) else {
            return self.watch.take().is_some();
        };
        let n = |k: &str| w.get(k).and_then(Value::as_i64).unwrap_or(0);
        let (rev, seq, drawn, url) = (n("rev"), n("seq"), *self.now(), s(&w, "url"));
        let state = w.get("state").cloned().unwrap_or(Value::Null);
        let same = self.watch.as_ref().is_some_and(|x| x.task == id && x.rev == rev && (x.drawn == drawn || !url.is_empty()));
        if !same {
            let mut new = Watch { task: id.clone(), web: None, wrong: String::new(), rev, seq, drawn };
            if !crate::web::APPS {
                "It can't be shown inside the app here.".clone_into(&mut new.wrong);
            } else if url.is_empty() {
                // the page itself may come a moment after its row
                let Some(html) = self.watch_html() else { return false };
                new.web = Some(Web::page(crate::mini::framed(html, &state, &drawn, BRIDGE), CLOSED.to_owned()));
            } else if crate::web::CAN && self.is_here(&id) {
                let (page, only) = framed(url);
                new.web = Some(Web::page(page, only));
            } else {
                self.find_watched(&id, rev, url);
            }
            self.watch = Some(new);
            return true;
        }
        let waker = self.waker.clone();
        let mut out = None;
        let Some(x) = &mut self.watch else { return false };
        if let Some(web) = &mut x.web {
            match web.fill(waker) {
                Err(e) => {
                    (x.wrong, x.web) = (e, None);
                    return true;
                }
                Ok(_) if x.seq != seq => {
                    x.seq = seq;
                    web.call(&format!("window.wispState&&window.wispState({})", json!(state).to_string().replace('<', "\\u003c")));
                }
                Ok(_) => {}
            }
            if web.is_site() {
                out = web.take().iter().find(|m| s(m, "t") == "out").map(|m| s(m, "url").to_owned());
            }
        }
        if out.is_some() {
            self.visit = out;
        }
        false
    }

    /// An app that isn't on this computer: by its way from here, as itself (ADR-0244).
    fn find_watched(&mut self, id: &str, rev: i64, url: &str) {
        let Some((port, path)) = crate::door::own_page(url) else { return };
        let of = id.to_owned();
        self.way_to(id, port, &path, move |me, r| {
            let Some(x) = me.watch.as_mut().filter(|x| x.task == of && x.rev == rev) else { return };
            match r {
                Ok(w) => x.web = Some(Web::site(&w.url, 0)),
                Err(e) => x.wrong = e,
            }
            me.link.wake_ms(0);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::framed;

    #[test]
    fn an_app_is_kept_to_its_own_address() {
        let (page, only) = framed("http://localhost:5173/a?b=1&c=\"<x");
        assert!(page.contains("src=\"http://localhost:5173/a?b=1&amp;c=&quot;&lt;x\""), "{page}");
        assert!(only.ends_with("frame-src http://localhost:5173"));
    }
}
