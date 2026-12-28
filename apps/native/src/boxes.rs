//! Tasks that start in a sandbox of their own: each is a line in the list and a page while its sandbox comes up, then
//! the task itself. Claude's one sign-in for every sandbox, and the variables they all get.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field};
use crate::state::{App, Page, now_ms};

/// Where the starting ones are told of: heard on every page.
pub const TOPIC: &str = "plugin:wisp.sandbox:launches";
const AGAIN: [&str; 1] = ["boxes"];

/// The steps of one coming up, and what each is called.
const STEPS: [(&str, &str); 4] =
    [("make", "Make the sandbox"), ("wake", "Start it up"), ("copy", "Copy your project in"), ("start", "Start the task")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Done,
    Now,
    Next,
    Failed,
}

/// Each step, and where it stands.
#[must_use]
pub fn steps(row: &Value) -> Vec<(String, At)> {
    let state = s(row, "state");
    let now = if state == "started" { STEPS.len() } else { STEPS.iter().position(|x| x.0 == s(row, "step")).unwrap_or(0) };
    let place = row.pointer("/args/destination").and_then(Value::as_str).filter(|d| !d.is_empty() && *d != "grid");
    STEPS
        .iter()
        .enumerate()
        .map(|(i, (id, name))| {
            let at = match i.cmp(&now) {
                std::cmp::Ordering::Less => At::Done,
                std::cmp::Ordering::Equal if state == "failed" => At::Failed,
                std::cmp::Ordering::Equal if state == "signin" => At::Next,
                std::cmp::Ordering::Equal => At::Now,
                std::cmp::Ordering::Greater => At::Next,
            };
            (place.filter(|_| *id == "make").map_or_else(|| (*name).to_owned(), |p| format!("{name} on {p}")), at)
        })
        .collect()
}

/// This computer is a sandbox made for a task, not one of yours.
#[must_use]
pub fn is_box(m: &Value) -> bool {
    s(m, "kind") == "sandbox" || !s(m, "sandbox").is_empty() || s(m, "address").starts_with("sb-")
}

/// Why a variable can't be called that. None: it can.
#[must_use]
pub fn bad_name(name: &str) -> Option<&'static str> {
    const TAKEN: [&str; 6] = ["PATH", "HOME", "USER", "SHELL", "PWD", "TERM"];
    let good = |c: char| c.is_ascii_alphanumeric() || c == '_';
    match name {
        "" => Some("Give it a name"),
        n if n.len() > 64 => Some("64 characters at most"),
        n if n.starts_with(|c: char| c.is_ascii_digit()) => Some("A name starts with a letter or _"),
        n if !n.chars().all(good) => Some("Letters, digits and _, like DATABASE_URL"),
        n if n.starts_with("WISP_") || n.starts_with("LD_") || TAKEN.contains(&n) => Some("That name is taken: pick another"),
        _ => None,
    }
}

impl App {
    /// The ones still coming up, or that couldn't, newest first.
    #[must_use]
    pub fn starting(&self) -> Vec<(&str, &Value)> {
        let mut out: Vec<(&str, &Value)> = self.rows_of("sandbox.launch").filter(|x| s(x.1, "state") != "started").collect();
        out.sort_by_key(|x| std::cmp::Reverse(x.1.get("at").and_then(Value::as_i64)));
        out
    }

    #[must_use]
    pub fn launch_row(&self, id: &str) -> Option<&Value> {
        self.rows_of("sandbox.launch").find(|x| x.0 == id).map(|x| x.1)
    }

    /// Claude's sign-in for sandboxes, as far as it is.
    #[must_use]
    pub fn box_login(&self) -> Option<&Value> {
        self.rows_of("sandbox.signin").find(|x| x.0 == "claude").map(|x| x.1)
    }

    /// A task that starts in a sandbox: its page opens at once.
    pub fn start_box(&mut self, mut a: Value) {
        let id = format!("n{}", now_ms());
        a["id"] = json!(id);
        let title = crate::ui::home::first_line(s(&a, "prompt"));
        // here at once; the wisp's own line replaces it
        self.rows.insert(
            (TOPIC.to_owned(), "sandbox.launch".to_owned(), id.clone()),
            json!({ "id": id, "title": title, "state": "preparing", "step": "make", "at": now_ms(), "args": { "destination": a["destination"] } }),
        );
        self.go(Page::Launch(id.clone()));
        let n = self.past.n;
        let done = crate::link::Then::new(move |me: &mut Self, r: Result<Value, String>| {
            if let Err(e) = r {
                me.rows.remove(&(TOPIC.to_owned(), "sandbox.launch".to_owned(), id.clone()));
                if me.page == Page::Launch(id.clone()) {
                    me.go(Page::New);
                }
                me.sent_back(n, e);
            } else {
                me.past.took(n);
            }
        });
        self.link.cmd("sandbox.start", a, crate::link::For::Then(done));
    }

    /// The page of one that started becomes its task, once its computer told of it. True: it did.
    pub fn look_launch(&mut self) -> bool {
        let Page::Launch(id) = &self.page else { return false };
        let Some(row) = self.launch_row(id) else {
            // gone from the wisp: cancelled elsewhere, or long done
            return false;
        };
        // its setup failed: that's read first
        if s(row, "state") != "started" || row.pointer("/setup/ok") == Some(&Value::Bool(false)) {
            return false;
        }
        let task = s(row, "task").to_owned();
        if self.task(&task).is_none() {
            return false;
        }
        self.go(Page::Task(task));
        true
    }

    pub fn drop_launch(&mut self, id: &str) {
        let key = (TOPIC.to_owned(), "sandbox.launch".to_owned(), id.to_owned());
        let was = self.rows.remove(&key);
        self.then("", "sandbox.dismiss", json!({ "id": id }), move |a, r| {
            if let Err(e) = r {
                a.rows.extend(was.map(|v| (key, v)));
                a.say(e);
            }
            a.reread(&AGAIN.map(str::to_owned));
        });
        if self.page == Page::Launch(id.to_owned()) {
            self.go(Page::New);
        }
    }

    pub fn retry_launch(&mut self, id: &str) {
        let k = (TOPIC.to_owned(), "sandbox.launch".to_owned(), id.to_owned());
        if let Some(v) = self.rows.get_mut(&k) {
            (v["state"], v["step"], v["error"]) = (json!("preparing"), json!("make"), Value::Null);
        }
        self.act("sandbox.retry", json!({ "id": id }), "", &[]);
    }

    /// Claude's sign-in page, for every sandbox.
    pub fn box_sign_in(&mut self) {
        let k = (TOPIC.to_owned(), "sandbox.signin".to_owned(), "claude".to_owned());
        self.rows.insert(k.clone(), json!({ "id": "claude", "state": "waiting" }));
        let done = crate::link::Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Ok(v) => {
                let link = s(&v, "link").to_owned();
                me.rows.insert(k, v);
                me.visit = Some(link).filter(|u| !u.is_empty());
            }
            Err(e) => {
                me.rows.insert(k, json!({ "id": "claude", "state": "failed", "error": e }));
            }
        });
        self.link.cmd("sandbox.claude.begin", json!({}), crate::link::For::Then(done));
    }

    pub fn box_code(&mut self) {
        let code = self.typing.remove("box-code").map_or_default(|e| e.text.trim().to_owned());
        if code.is_empty() {
            return;
        }
        let k = (TOPIC.to_owned(), "sandbox.signin".to_owned(), "claude".to_owned());
        self.rows.insert(k.clone(), json!({ "id": "claude", "state": "saving" }));
        let done = crate::link::Then::new(move |me: &mut Self, r: Result<Value, String>| {
            let v = r.unwrap_or_else(|e| json!({ "state": "failed", "error": e }));
            me.rows.insert(k, v);
            me.reread(&AGAIN.map(str::to_owned));
        });
        self.link.cmd("sandbox.claude.code", json!({ "code": code }), crate::link::For::Then(done));
    }

    pub fn box_sign_out(&mut self) {
        self.rows.remove(&(TOPIC.to_owned(), "sandbox.signin".to_owned(), "claude".to_owned()));
        self.act("sandbox.logout", json!({ "agent": "claude" }), "Signed out in every sandbox", &AGAIN);
    }

    /// A variable every sandbox gets. Its value goes in and never comes back.
    pub fn box_var(&mut self, tx: &mut rune::Tx) {
        let sheet = Sheet::new("A variable for every sandbox", "Add", |s, v| {
            let name = self::s(&v, "key").trim().to_owned();
            if let Some(why) = bad_name(&name) {
                if let Some(x) = &mut s.sheet {
                    why.clone_into(&mut x.bad);
                }
                return;
            }
            s.act("sandbox.env", json!({ "key": name, "value": v["value"] }), &format!("{name} is in every new sandbox"), &AGAIN);
        })
        .note("It's kept sealed on your grid. Its value never comes back here.")
        .with(field("key", "Name", Kind::Line).hint("DATABASE_URL").must())
        .with(field("value", "Value", Kind::Secret).must());
        self.open_sheet(sheet, tx);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{At, bad_name, steps};

    #[test]
    fn a_step_is_done_now_or_to_come() {
        let of = |v: serde_json::Value| steps(&v).into_iter().map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(of(json!({ "state": "preparing", "step": "wake" })), [At::Done, At::Now, At::Next, At::Next]);
        assert_eq!(of(json!({ "state": "failed", "step": "copy" })), [At::Done, At::Done, At::Failed, At::Next]);
        assert_eq!(of(json!({ "state": "signin", "step": "" })), [At::Next; 4]);
        assert_eq!(of(json!({ "state": "started", "step": "start" })), [At::Done; 4]);
        assert_eq!(steps(&json!({ "state": "preparing", "args": { "destination": "docker" } }))[0].0, "Make the sandbox on docker");
    }

    #[test]
    fn a_variable_has_a_name_a_shell_takes() {
        assert_eq!(bad_name("DATABASE_URL"), None);
        for n in ["", "1A", "A-B", "WISP_HOME", "PATH"] {
            assert!(bad_name(n).is_some(), "{n}");
        }
    }
}
