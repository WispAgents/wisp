//! What the app says over the page: a few at once, each with its own Undo, the newest nearest the prompt box.

use crate::sys::Instant;

use crate::state::{App, TOAST, Undo};

/// More than this and the oldest goes.
const AT_ONCE: usize = 3;

#[derive(Clone)]
pub struct Toast {
    pub n: u64,
    pub text: String,
    pub undo: Option<Undo>,
    pub until: Instant,
}

impl App {
    pub fn say(&mut self, text: String) {
        // a refusal by its code: what it means, in words
        let text = if text == crate::launch::HOLD { "Its plan is past the limit you set, so nothing was sent".to_owned() } else { text };
        let text = if text == crate::link::GONE { format!("Can't reach {}", self.home_said()) } else { text };
        self.toast(&text, None);
    }

    /// Says it, with an Undo that does this.
    pub fn undoable(&mut self, text: &str, back: impl Fn(&mut Self) + 'static) {
        self.toast(text, Some(Undo::Do(std::rc::Rc::new(back))));
    }

    pub(crate) fn toast(&mut self, text: &str, undo: Option<Undo>) {
        // a wisp's refusals begin in lower case
        let mut c = text.chars();
        let text = c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect());
        // only what can be taken back is worth keeping in sight: of the rest, the last said
        if undo.is_none() {
            self.toasts.retain(|t| t.undo.is_some());
        }
        self.toast_n += 1;
        self.toasts.push(Toast { n: self.toast_n, text, undo, until: Instant::now() + TOAST });
        let over = self.toasts.len().saturating_sub(AT_ONCE);
        self.toasts.drain(..over);
        self.link.wake_in(TOAST.as_secs());
    }

    /// The ones whose time is up go. Whether any did.
    pub(crate) fn old_toasts(&mut self) -> bool {
        let (had, now) = (self.toasts.len(), Instant::now());
        self.toasts.retain(|t| t.until > now);
        let took = self.took.as_mut().is_some_and(|t| t.gone(now));
        self.toasts.len() < had || took
    }

    /// Takes back the newest that can be.
    pub fn undo(&mut self) {
        if let Some(n) = self.toasts.iter().rev().find(|t| t.undo.is_some()).map(|t| t.n) {
            self.undo_one(n);
        }
    }

    pub fn undo_one(&mut self, n: u64) {
        let Some(i) = self.toasts.iter().position(|t| t.n == n) else { return };
        match self.toasts.remove(i).undo {
            Some(Undo::Task(id, was)) => self.undo_leaving(id, was),
            Some(Undo::Do(f)) => f(self),
            None => {}
        }
    }
}
