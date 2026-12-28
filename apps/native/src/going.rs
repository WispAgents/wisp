//! What was pressed and isn't answered yet: its control is dimmed and takes no second press, and what waits in a queue is
//! already as you left it.

use std::time::Duration;

use serde_json::Value;
use wisp_view::model::s;

use crate::state::App;
use crate::sys::Instant;

/// The answer can be here before the change it made: this long, what was pressed stays as it is.
const SETTLES: Duration = Duration::from_millis(400);
/// The same for what's read again once it's answered.
const READS: Duration = Duration::from_secs(3);
/// Quicker than this, an answer says enough.
const BLINK: Duration = Duration::from_millis(90);
/// What a wait is called where the control can't say it.
const MOMENT: &str = "One moment";

#[derive(Debug)]
pub struct Going {
    n: u64,
    cmd: String,
    args: Value,
    /// what its answer is for, where the command doesn't say
    what: String,
    at: Instant,
    done: Option<Instant>,
    /// its control can't show it, so words do: whether they're said by now
    told: Option<bool>,
    settles: Duration,
}

impl Going {
    fn on(&self) -> bool {
        self.done.is_none_or(|d| d.elapsed() < self.settles)
    }
}

fn ms(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(0) + 10
}

impl App {
    /// None: it's on its way already. The last press of a kind counts, so on, off and on again is on.
    fn set_out(&mut self, cmd: &str, args: &Value, what: &str, tells: bool, settles: Duration) -> Option<u64> {
        if self.going.iter().rfind(|x| x.cmd == cmd).is_some_and(|x| x.args == *args && x.what == what && x.done.is_none()) {
            return None;
        }
        self.going.retain(Going::on);
        self.pressed += 1;
        let (cmd, args, what) = (cmd.to_owned(), args.clone(), what.to_owned());
        self.going.push(Going { n: self.pressed, cmd, args, what, at: Instant::now(), done: None, told: tells.then_some(false), settles });
        if tells {
            self.link.wake_ms(ms(BLINK));
        }
        Some(self.pressed)
    }

    /// It's answered: a refused one can be pressed again at once.
    fn over(&mut self, n: u64, fine: bool) {
        if let Some(x) = self.going.iter_mut().find(|x| x.n == n) {
            x.done = Some(Instant::now());
            self.link.wake_ms(ms(x.settles));
        }
        if !fine {
            self.going.retain(|x| x.n != n);
        }
        if !self.going.iter().any(|x| x.done.is_none() && x.told == Some(true)) {
            self.toasts.retain(|t| t.text != MOMENT);
        }
    }

    /// What takes longer than a blink is said. Whether something is, now.
    pub(crate) fn one_moment(&mut self) -> bool {
        self.stopped();
        let mut late = false;
        for x in &mut self.going {
            if x.told == Some(false) && x.done.is_none() && x.at.elapsed() >= BLINK {
                x.told = Some(true);
                late = true;
            }
        }
        if late {
            self.say(MOMENT.to_owned());
        }
        late
    }

    /// Runs what was pressed, once, and says this when it's done (nothing: what it changed says it). Its control is drawn
    /// by [`Self::is_going`].
    pub fn press(&mut self, id: &str, cmd: &str, args: Value, said: &str) {
        let Some(n) = self.set_out(cmd, &args, "", false, SETTLES) else { return };
        let said = said.to_owned();
        self.then(id, cmd, args, move |a, r| {
            a.over(n, r.is_ok());
            match r {
                Ok(_) if said.is_empty() => {}
                Ok(_) => a.say(said),
                Err(e) => a.refused(e),
            }
        });
    }

    /// The same for something picked in a menu, or whose control can't show it: a wait is said in words.
    pub fn then_told(&mut self, id: &str, cmd: &str, args: Value, f: impl FnOnce(&mut Self, Result<Value, String>) + Send + 'static) {
        self.then_told_for("", id, cmd, args, f);
    }

    /// The same where one command serves a few things: `what` tells them apart.
    pub fn then_told_for(
        &mut self,
        what: &str,
        id: &str,
        cmd: &str,
        args: Value,
        f: impl FnOnce(&mut Self, Result<Value, String>) + Send + 'static,
    ) {
        let Some(n) = self.set_out(cmd, &args, what, true, READS) else { return };
        self.then(id, cmd, args, move |a, r| {
            a.over(n, r.is_ok());
            f(a, r);
        });
    }

    #[must_use]
    pub fn is_going(&self, cmd: &str, args: &Value) -> bool {
        self.going.iter().any(|x| x.cmd == cmd && x.args == *args && x.on())
    }

    /// How a switch stands: as it was last pressed, else as it is.
    #[must_use]
    pub fn stands_at(&self, cmd: &str, args: impl Fn(bool) -> Value, on: bool) -> bool {
        let to = |x: &Going| [true, false].into_iter().find(|v| x.args == args(*v));
        self.going.iter().rev().filter(|x| x.cmd == cmd && x.on()).find_map(to).unwrap_or(on)
    }

    /// What waits its turn on an open task, with what you've just done to it.
    #[must_use]
    pub fn queue_of(&self, id: &str) -> Vec<(String, String, String)> {
        let list = self.open_of(id).map_or_default(wisp_view::model::Transcript::queue);
        self.going.iter().filter(|x| x.on() && s(&x.args, "id") == id).fold(list, |l, x| after(l, &x.cmd, &x.args))
    }
}

/// A queue once this is done to it.
fn after(mut l: Vec<(String, String, String)>, cmd: &str, args: &Value) -> Vec<(String, String, String)> {
    let of = |k: &str| args[k].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
    let item = s(args, "itemId");
    match cmd {
        "runtime.queue.cancel" => l.retain(|x| x.0 != item),
        "runtime.queue.order" => {
            let order = of("order");
            l.sort_by_key(|x| order.iter().position(|o| *o == x.0).unwrap_or(usize::MAX));
        }
        "runtime.queue.text" => {
            if let Some(x) = l.iter_mut().find(|x| x.0 == item) {
                s(args, "text").clone_into(&mut x.1);
            }
        }
        "runtime.queue.merge" => {
            let ids = of("ids");
            let words: Vec<String> = l.iter().filter(|x| ids.contains(&x.0.as_str())).map(|x| x.1.clone()).collect();
            if words.len() > 1 {
                l.retain(|x| !ids[1..].contains(&x.0.as_str()));
                if let Some(x) = l.iter_mut().find(|x| x.0 == ids[0]) {
                    x.1 = words.join("\n\n");
                }
            }
        }
        _ => {}
    }
    l
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test")]
    use serde_json::json;

    use super::after;
    use crate::link::{Link, News};
    use crate::state::App;

    #[test]
    fn a_queue_is_as_you_left_it_before_the_wisp_says_so() {
        let q = || ["a", "b", "c"].map(|x| (x.to_owned(), format!("do {x}"), String::new())).to_vec();
        let is = |cmd: &str, args| after(q(), cmd, &args).into_iter().map(|x| format!("{}:{}", x.0, x.1)).collect::<Vec<_>>();
        assert_eq!(is("runtime.queue.cancel", json!({ "itemId": "b" })), ["a:do a", "c:do c"]);
        assert_eq!(is("runtime.queue.order", json!({ "order": ["c", "a", "b"] })), ["c:do c", "a:do a", "b:do b"]);
        assert_eq!(is("runtime.queue.text", json!({ "itemId": "a", "text": "x" })), ["a:x", "b:do b", "c:do c"]);
        assert_eq!(is("runtime.queue.merge", json!({ "ids": ["a", "b"] })), ["a:do a\n\ndo b", "c:do c"]);
    }

    #[test]
    fn a_press_runs_once_and_a_refused_one_can_be_pressed_again() {
        let (link, mut asked) = Link::caught();
        let mut a = App::with(link);
        let args = json!({ "id": "t" });
        a.press("t", "goal.pause", args.clone(), "");
        a.press("t", "goal.pause", args.clone(), "");
        let mut sent: Vec<_> = asked().into_iter().filter(|x| x.0 == "goal.pause").collect();
        assert_eq!(sent.len(), 1);
        assert!(a.is_going("goal.pause", &args));
        a.hear(vec![News::Answer(sent.remove(0).2, Err("no goal".to_owned()))]);
        assert!(!a.is_going("goal.pause", &args));
        assert_eq!(a.toasts.last().unwrap().text, "No goal");
    }

    #[test]
    fn a_wait_is_said_and_goes_with_its_answer() {
        let (link, mut asked) = Link::caught();
        let mut a = App::with(link);
        a.act("stuff.save", json!({ "key": "k" }), "Kept", &[]);
        a.act("stuff.save", json!({ "key": "k" }), "Kept", &[]);
        let mut sent: Vec<_> = asked().into_iter().filter(|x| x.0 == "stuff.save").collect();
        assert_eq!(sent.len(), 1, "pressed twice, kept once");
        assert!(!a.one_moment(), "a quick answer needs no words");
        std::thread::sleep(super::BLINK);
        assert!(a.one_moment());
        assert_eq!(a.toasts.last().unwrap().text, "One moment");
        a.hear(vec![News::Answer(sent.remove(0).2, Ok(json!({})))]);
        assert_eq!(a.toasts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["Kept"]);
    }

    #[test]
    fn one_command_for_two_things_is_asked_for_each() {
        let (link, mut asked) = Link::caught();
        let mut a = App::with(link);
        for what in ["ana", "ana", "bo"] {
            a.then_told_for(what, "", "crew.kit", json!({ "cwd": "/w" }), |_, _| {});
        }
        assert_eq!(asked().iter().filter(|x| x.0 == "crew.kit").count(), 2);
    }

    #[test]
    fn a_switch_moves_as_it_s_pressed_and_back_when_it_s_refused() {
        let (link, mut asked) = Link::caught();
        let mut a = App::with(link);
        let to = |on: bool| json!({ "on": on });
        let set = |a: &mut App, on| a.act("telemetry.set", to(on), "", &[]);
        set(&mut a, true);
        assert!(a.stands_at("telemetry.set", to, false));
        set(&mut a, false);
        set(&mut a, true);
        assert!(a.stands_at("telemetry.set", to, false), "the last press counts");
        let sent: Vec<_> = asked().into_iter().filter(|x| x.0 == "telemetry.set").collect();
        assert_eq!(sent.len(), 3);
        for x in sent {
            a.hear(vec![News::Answer(x.2, Err("no".to_owned()))]);
        }
        assert!(!a.stands_at("telemetry.set", to, false));
    }
}
