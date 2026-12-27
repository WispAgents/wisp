//! Where you are, as an address: what a browser shows in its bar and goes back through, what a shared link opens, what a
//! phone's notification leads to. The same addresses the page before had, and v1's
//! `#/s/<id>`, which old links and other tools still use.

use wisp_view::model::s;

use crate::settings::{PARTS, Part};
use crate::state::{App, Page};

/// The address of a page, from the first slash.
#[must_use]
pub fn path_of(page: &Page) -> String {
    let id = |kind: &str, id: &str| format!("/{kind}/{}", safe(id));
    match page {
        Page::New | Page::Launch(_) => "/".to_owned(),
        Page::Task(t) => id("task", t),
        Page::Calls => "/calls".to_owned(),
        Page::Crew => "/crew".to_owned(),
        Page::Member(m) => id("crew", m),
        Page::Scheduled => "/scheduled".to_owned(),
        Page::Versus(g) => id("versus", g),
        Page::Trace(t, r) => format!("{}/{}", id("run", t), safe(r)),
        Page::Later => "/later".to_owned(),
        Page::Pad => "/pad".to_owned(),
        Page::Settled => "/settled".to_owned(),
        Page::Repo(p) => id("repo", p),
        Page::Saved(p, t) => format!("{}/{}", id("repo", p), safe(t)),
        Page::Stuff => "/stuff".to_owned(),
        Page::App(a) => id("stuff", a),
        Page::Piece(p) => id("plugin", p),
        Page::Settings(p) => format!("/settings/{}", word(*p)),
    }
}

/// A part of Settings in an address: its name, small and joined.
fn word(p: Part) -> String {
    let name = PARTS.iter().flat_map(|g| g.iter()).find(|x| x.0 == p).map_or("general", |x| x.1);
    name.to_lowercase().replace(' ', "-")
}

/// The page an address leads to: a whole one, or from its first slash. None: it names nothing here.
#[must_use]
pub fn page_of(url: &str) -> Option<Page> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r.find(['/', '?', '#']).map_or("", |i| &r[i..]));
    if let Some((_, h)) = rest.split_once("#/s/") {
        let id = h.split(['?', '/', '&', '#']).next().and_then(plain)?;
        return Some(Page::Task(id));
    }
    let path = rest.split(['?', '#']).next().unwrap_or("");
    let mut w = path.trim_matches('/').split('/');
    let (kind, one, two) = (w.next().unwrap_or(""), w.next().map(plain), w.next().map(plain));
    if w.next().is_some() {
        return None;
    }
    Some(match (kind, one, two) {
        ("", None, _) => Page::New,
        ("task" | "s", Some(Some(id)), None) => Page::Task(id),
        ("calls", None, _) => Page::Calls,
        ("crew", None, _) => Page::Crew,
        ("crew", Some(Some(id)), None) => Page::Member(id),
        ("scheduled" | "automations", None, _) => Page::Scheduled,
        ("later", None, _) => Page::Later,
        ("pad", None, _) => Page::Pad,
        ("settled", None, _) => Page::Settled,
        ("stuff", None, _) => Page::Stuff,
        ("stuff", Some(Some(id)), None) => Page::App(id),
        ("plugin", Some(Some(id)), None) => Page::Piece(id),
        ("versus", Some(Some(g)), None) => Page::Versus(g),
        ("run", Some(Some(t)), Some(Some(r))) => Page::Trace(t, r),
        ("repo", Some(Some(p)), None) => Page::Repo(p),
        ("repo", Some(Some(p)), Some(Some(t))) => Page::Saved(p, t),
        ("settings", None, _) => Page::Settings(Part::General),
        ("settings", Some(Some(at)), None) => {
            Page::Settings(PARTS.iter().flat_map(|g| g.iter()).find(|x| word(x.0) == at).map_or(Part::General, |x| x.0))
        }
        _ => return None,
    })
}

/// The share link an address brings to New task (`/?share=<grid>/s/<id>`). None: it brings none, or something else.
#[must_use]
pub fn share_of(url: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    let link = q.split('#').next()?.split('&').find_map(|p| p.strip_prefix("share=")).and_then(plain)?;
    (crate::share::link_in(&link) == Some(link.as_str())).then_some(link)
}

/// Any id or folder as one word of an address.
fn safe(x: &str) -> String {
    crate::pics::encoded(x).replace('/', "%2F")
}

/// An address's word as it was before it was made safe for one. None: empty, or not words.
fn plain(x: &str) -> Option<String> {
    let mut out = Vec::with_capacity(x.len());
    let mut b = x.bytes();
    while let Some(c) = b.next() {
        if c == b'%' {
            let h = |c: u8| char::from(c).to_digit(16);
            let (hi, lo) = (h(b.next()?)?, h(b.next()?)?);
            out.push(u8::try_from(hi * 16 + lo).ok()?);
        } else {
            out.push(c);
        }
    }
    String::from_utf8(out).ok().filter(|x| !x.is_empty() && !x.contains(char::is_control))
}

impl App {
    /// Another app opened this one with a link: a computer's code lets this phone in, a task's link opens it, a shared
    /// one waits in New task. A link from elsewhere only ever shows a page; it can't do anything.
    pub fn opened_by(&mut self, url: &str) {
        if crate::pocket::is() && self.pocket_read(url) {
            self.pocket.open = !self.pocket.list.is_empty();
            return;
        }
        let ours = url.strip_prefix("wisp://").map(|r| format!("/{}", r.trim_start_matches('/')));
        let Some(page) = page_of(ours.as_deref().unwrap_or(url)) else {
            return self.say("That link doesn't lead anywhere in wisp".to_owned());
        };
        self.pocket.open = false;
        self.drawer = false;
        self.back_to = None;
        self.go(page);
        self.bring(url);
    }

    /// The share link in an address goes in New task's box, once there's a wisp to open it with.
    pub fn bring(&mut self, url: &str) {
        let Some(link) = share_of(url) else { return };
        self.shared = Some(serde_json::json!({ "text": link }));
        if self.loaded || crate::pocket::is() {
            self.take_shared();
        }
    }

    /// The address the browser went to by itself, or this page was opened at.
    pub fn come_from(&mut self, url: &str) {
        let Some(page) = page_of(url) else { return };
        // our own step back over what was closed: you're where you were
        if std::mem::take(&mut self.stepped) {
            return;
        }
        // on a phone Back shuts what's over the page first; `told_address` puts back what it used up
        if std::mem::take(&mut self.step_over) && self.covered() {
            self.swiped = true;
            return;
        }
        // an old link is told again the way they're written now
        self.addressed = Some(path_of(&page)).filter(|p| url.split(['?', '#']).next().is_some_and(|u| u.ends_with(p))).unwrap_or_default();
        if self.addressed == "/" && url.contains('#') {
            self.addressed.clear();
        }
        // a task first seen by its address: the page you were on last time stays out of its way
        self.back_to = None;
        self.go(page);
        self.drawer = false;
    }

    /// Keeps the browser's address on the page you see, a step back for each.
    pub fn told_address(&mut self, tx: &mut rune::Tx) {
        if cfg!(not(target_arch = "wasm32")) {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        self.told_title();
        let at = path_of(&self.page);
        // under a finger what opens over the page is a step of its own, so Back has something to go back from
        let cover = crate::sys::finger() && self.covered() && !self.swiped;
        match self.steps(&at, cover) {
            Told::Same => {}
            // the first page has the browser's own entry already
            Told::Instead => tell(tx, &at, true),
            Told::Next => tell(tx, &at, false),
            Told::Back => {
                #[cfg(target_arch = "wasm32")]
                rune::web::history_back();
            }
        }
    }

    /// What a tab of it is called: the page it's on, so two of them can be told apart.
    #[must_use]
    pub fn tab_title(&self) -> String {
        let of = |id: &str| self.task(id).map_or_default(|t| s(t, "title").trim().to_owned());
        let name = match &self.page {
            Page::New => String::new(),
            Page::Task(t) | Page::Trace(t, _) => of(t),
            Page::Launch(_) => "Sandbox".to_owned(),
            Page::Calls => "Calls".to_owned(),
            Page::Crew => "Crew".to_owned(),
            Page::Member(m) => self.member(m).map_or_default(|m| s(m, "name").to_owned()),
            Page::Scheduled => "Automations".to_owned(),
            Page::Versus(_) => "Side by side".to_owned(),
            Page::Later => "For later".to_owned(),
            Page::Pad => "Pad".to_owned(),
            Page::Settled => "Settled".to_owned(),
            Page::Repo(_) | Page::Saved(..) => "History".to_owned(),
            Page::Stuff | Page::App(_) => "My Stuff".to_owned(),
            Page::Piece(id) => self.pieces_in("shell.side").find(|u| s(u, "id") == id).map_or("wisp", |u| s(u, "title")).to_owned(),
            Page::Settings(_) => "Settings".to_owned(),
        };
        if name.is_empty() { "wisp".to_owned() } else { format!("{name} \u{b7} wisp") }
    }

    #[cfg(target_arch = "wasm32")]
    fn told_title(&self) {
        let now = self.tab_title();
        if let Some(d) = web_sys::window().and_then(|w| w.document()).filter(|d| d.title() != now) {
            d.set_title(&now);
        }
    }

    /// What the browser's history is told, for this address and with something over the page or not.
    fn steps(&mut self, at: &str, cover: bool) -> Told {
        // our own step back is on its way: a page told before it lands would be the one it takes away
        if self.stepped {
            return Told::Same;
        }
        let (moved, first) = (at != self.addressed, self.addressed.is_empty());
        at.clone_into(&mut self.addressed);
        match (moved, cover, self.step_over) {
            // another page out of the list or the search: it takes the step that was theirs
            (true, false, true) => {
                self.step_over = false;
                Told::Instead
            }
            (true, ..) => {
                self.step_over = false;
                if first { Told::Instead } else { Told::Next }
            }
            (false, true, false) => {
                self.step_over = true;
                Told::Next
            }
            // closed by itself: its step goes too
            (false, false, true) => {
                (self.step_over, self.stepped) = (false, true);
                Told::Back
            }
            _ => Told::Same,
        }
    }
}

/// At once: `Tx` tells the browser at the end of the turn, after a step back asked for in between.
#[cfg(target_arch = "wasm32")]
fn tell(_: &mut rune::Tx, at: &str, instead: bool) {
    drop(if instead { rune::web::replace_url(at) } else { rune::web::push_url(at) });
}

#[cfg(not(target_arch = "wasm32"))]
fn tell(tx: &mut rune::Tx, at: &str, instead: bool) {
    drop(if instead { tx.replace_url(at) } else { tx.push_url(at) });
}

#[derive(Debug, PartialEq, Eq)]
enum Told {
    Same,
    Instead,
    Next,
    Back,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_over_a_page_is_a_step_of_its_own_on_a_phone() {
        let mut a = App::at("http://127.0.0.1:9");
        a.addressed.clear();
        assert_eq!(a.steps("/", false), Told::Instead);
        assert_eq!(a.steps("/crew", false), Told::Next);
        a.page = Page::Crew;
        // the list comes out, and Back puts it away with the page still there
        a.drawer = true;
        assert_eq!((a.steps("/crew", true), a.steps("/crew", true)), (Told::Next, Told::Same));
        a.come_from("https://x.example/crew");
        assert!(a.swiped && a.page == Page::Crew);
        (a.swiped, a.drawer) = (false, false);
        assert_eq!(a.steps("/crew", false), Told::Same);
        // closed by itself: its step goes, and what the browser says about that changes nothing
        assert_eq!((a.steps("/crew", true), a.steps("/crew", false)), (Told::Next, Told::Back));
        a.come_from("https://x.example/crew");
        assert!(!a.swiped && a.page == Page::Crew);
        // a page picked from it takes its step
        assert_eq!((a.steps("/crew", true), a.steps("/stuff", false)), (Told::Next, Told::Instead));
        a.come_from("https://x.example/crew");
        assert_eq!(a.page, Page::Crew);
    }

    #[test]
    fn a_dialog_opened_while_a_menu_steps_back_waits_for_it() {
        let mut a = App::at("http://127.0.0.1:9");
        a.page = Page::Crew;
        a.addressed = "/crew".into();
        // a menu, closed by its row, whose dialog comes before the browser has gone back
        assert_eq!((a.steps("/crew", true), a.steps("/crew", false)), (Told::Next, Told::Back));
        assert_eq!(a.steps("/crew", true), Told::Same);
        a.come_from("https://x.example/crew");
        assert_eq!(a.steps("/crew", true), Told::Next);
        // closed: one step for the one it took, and you're on the same page
        assert_eq!(a.steps("/crew", false), Told::Back);
        a.come_from("https://x.example/crew");
        assert_eq!(a.page, Page::Crew);
    }

    #[test]
    fn every_page_is_reached_again_by_its_address() {
        let id = || "01a2-é/b".to_owned();
        let mut all = vec![
            Page::New,
            Page::Task(id()),
            Page::Calls,
            Page::Crew,
            Page::Member(id()),
            Page::Scheduled,
            Page::Versus(id()),
            Page::Trace(id(), id()),
            Page::Later,
            Page::Pad,
            Page::Settled,
            Page::Repo("/Users/me/my app".to_owned()),
            Page::Saved("/Users/me/my app".to_owned(), id()),
            Page::Stuff,
            Page::App(id()),
            Page::Piece(id()),
        ];
        all.extend(PARTS.iter().flat_map(|g| g.iter()).map(|p| Page::Settings(p.0)));
        for p in all {
            let at = path_of(&p);
            assert_eq!(page_of(&at), Some(p.clone()), "{at}");
            assert_eq!(page_of(&format!("https://x.example{at}?side=none")), Some(p), "{at}");
        }
    }

    #[test]
    fn old_links_open_the_task_and_strange_ones_open_nothing() {
        assert_eq!(page_of("http://127.0.0.1:4477/#/s/abc"), Some(Page::Task("abc".to_owned())));
        assert_eq!(page_of("https://x.example"), Some(Page::New));
        assert_eq!(page_of("https://x.example/?theme=dark"), Some(Page::New));
        for bad in ["/task/", "/task/%zz", "/task/a/b/c", "/nope", "/view/x"] {
            assert_eq!(page_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_shared_task_s_link_waits_in_new_task() {
        let (one, two) = ("https://grid.trywisp.dev/s/AbCd-fGh_jKlMn12", "https://grid.trywisp.dev/s/ZbCd-fGh_jKlMn12");
        let at = |l: &str| format!("wisp:///?share={}", l.replace(':', "%3A").replace('/', "%2F"));
        assert_eq!(share_of(&at(one)).as_deref(), Some(one));
        assert_eq!(share_of(&format!("{}&x=1#y", at(one).replace("wisp://", "http://127.0.0.1:4477"))).as_deref(), Some(one));
        for no in ["wisp:///", "wisp:///?share=", "wisp:///?share=rm%20-rf", "wisp:///?share=https%3A%2F%2Fx.example%2Fhi"] {
            assert_eq!(share_of(no), None, "{no}");
        }
        let mut a = App::at("http://127.0.0.1:9");
        a.page = Page::Crew;
        // the link that started the app waits for its wisp
        a.opened_by(&at(one));
        assert!(a.page == Page::New && a.sent.is_none());
        a.loaded = true;
        a.take_shared();
        assert_eq!((a.drafts[""].text.as_str(), a.sent.as_ref().map(|x| x.url.as_str())), (one, Some(one)));
        // another one takes its place, and your words stay
        a.write(&format!("{one} mine"));
        a.page = Page::Crew;
        a.opened_by(&at(two));
        assert_eq!((&a.page, a.drafts[""].text.as_str()), (&Page::New, format!("mine\n{two}").as_str()));
        assert_eq!(a.sent.as_ref().map(|x| x.url.as_str()), Some(two));
    }

    #[test]
    fn a_tab_is_called_what_it_shows() {
        let mut a = App::at("http://127.0.0.1:9");
        assert_eq!(a.tab_title(), "wisp");
        a.tasks.rows.insert("t1".to_owned(), serde_json::json!({ "title": "Fix the login" }));
        a.page = Page::Task("t1".to_owned());
        assert_eq!(a.tab_title(), "Fix the login \u{b7} wisp");
        a.page = Page::Task("gone".to_owned());
        assert_eq!(a.tab_title(), "wisp");
    }
}
