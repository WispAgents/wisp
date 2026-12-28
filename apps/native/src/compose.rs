//! What goes with a prompt besides its words: files, a goal, helpers, a time, an issue, and the computer it runs on.

use rune::{TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::{Transcript, s};

use crate::clock::{self, Back};
use crate::link::{Bytes, For, Link, Then};
use crate::pins::with_notes;
use crate::review::with_comments;
use crate::state::{App, Page, now_ms};

/// Where a new task runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Here,
    /// another computer, by its id here
    Far(String),
    /// a sandbox made for it, on one of your own accounts by name; empty: the usual place
    Sandbox(String),
}

/// The parts of a prompt that aren't words. Emptied when it's sent.
#[derive(Debug, Clone, Default)]
pub struct Extra {
    pub goal: Option<TextEdit>,
    /// who checks it, as the wisp names them: a crew member's id, or `agent/model/effort`
    pub judges: Vec<String>,
    /// how many of them have to agree
    pub vote: String,
    /// the list of who checks was on screen: none of them means none, not the usual ones
    pub judged: bool,
    /// who it may hand work to, once you changed it
    pub team: Option<Vec<crate::team::Helper>>,
    /// other agents on the same job, to pick the better
    pub also: Vec<(String, String)>,
    /// or a second run of it, with this changed
    pub way: crate::launch::Way,
    /// other folders it may work in
    pub dirs: Vec<String>,
    /// a worktree of its own or not, as picked for this project over what the project says
    pub tree: Option<(String, bool)>,
    /// send it then, not now
    pub when: Option<Back>,
    /// a formula or a task file it starts from
    pub file: Option<crate::formula::FromFile>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub n: u64,
    pub name: String,
    /// None while it's on its way up
    pub sent: Option<Value>,
}

/// A file's type from its name: agents read images as images.
pub fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or_default().to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "zip" => "application/zip",
        "txt" | "md" | "log" | "csv" | "rs" | "ts" | "tsx" | "js" | "py" | "toml" | "yml" | "yaml" | "html" | "css" | "sh" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Who checks a goal, each as the wisp names them.
#[must_use]
pub fn judges_in(g: &Value) -> Vec<String> {
    let named = |j: &Value| {
        if let Some(j) = j.as_str() {
            return j.to_owned();
        }
        if !s(j, "crew").is_empty() {
            return s(j, "crew").to_owned();
        }
        [s(j, "agent"), s(j, "model"), s(j, "effort")].join("/").trim_end_matches('/').to_owned()
    };
    g.get("judges").and_then(Value::as_array).into_iter().flatten().map(named).filter(|j| !j.is_empty()).collect()
}

impl App {
    /// The link a new prompt goes through: the picked computer's, or this wisp's own.
    pub fn there(&self) -> &Link {
        match &self.place {
            Place::Far(id) => self.far.get(id).map_or(&self.link, |f| &f.link),
            _ => &self.link,
        }
    }

    /// Whether a message sent while it works waits its turn, rather than steering it.
    pub fn queues(&self, id: &str) -> bool {
        self.queued.get(id).copied().unwrap_or_else(|| self.conf_is("runtime.followUp", "queue"))
    }

    /// Whether a new task here works in a project's folder or a worktree of it: a sandbox has a copy of its own.
    fn place_has_trees(&self) -> bool {
        let id = &self.pick.project;
        let has = |l: &[wisp_view::sections::Project]| l.iter().any(|p| p.id == *id && !p.path.is_empty());
        !matches!(self.place, Place::Sandbox(_)) && (has(&self.projects().list) || self.to_set_up().is_some())
    }

    /// Whether that's yours to pick: agents side by side each need a worktree, and a file you started from may have said.
    pub fn picks_tree(&self) -> bool {
        let x = &self.extra;
        self.place_has_trees() && x.also.is_empty() && !x.way.differs() && x.file.as_ref().is_none_or(|f| !f.adds.contains_key("worktree"))
    }

    /// Whether a new task in this project gets a worktree: as you picked, else as the project says, else as Settings does.
    pub fn own_tree(&self, project: &str) -> bool {
        if !self.extra.also.is_empty() || self.extra.way.differs() {
            return true;
        }
        let picked = self.extra.tree.as_ref().filter(|t| t.0 == project).map(|t| t.1);
        picked.or_else(|| self.project_tree(project)).unwrap_or_else(|| !self.conf_is("worktrees.worktree", "off"))
    }

    fn project_tree(&self, project: &str) -> Option<bool> {
        let of = |l: &[wisp_view::sections::Project]| l.iter().find(|p| p.id == project).map(|p| p.own_tree);
        of(&self.projects().list).or_else(|| of(&self.tasks.projects.list)).flatten()
    }

    /// Kept for the next tasks too, except where the project says otherwise: there it's for this one.
    pub fn pick_tree(&mut self, own: bool) {
        let project = self.pick.project.clone();
        if self.own_tree(&project) == own {
            return;
        }
        if self.project_tree(&project).is_some() {
            self.extra.tree = Some((project, own));
        } else {
            self.set("worktrees.worktree", &json!(if own { "on" } else { "off" }));
        }
    }

    /// Whether the prompt box starts a new task, rather than carrying one on.
    pub fn starts(&self) -> bool {
        !matches!(self.page, Page::Task(_))
    }

    pub fn attach_paths(&mut self, paths: &[std::path::PathBuf]) {
        if self.takes_files() {
            let files: Vec<_> = paths.iter().filter(|p| p.is_file()).cloned().map(rune::FileHandle::from_path).collect();
            if files.len() < paths.len() {
                self.say("A folder can't go on the call: say where it is, or drop its files".to_owned());
            }
            return self.give_picked(files);
        }
        if self.page == crate::state::Page::Stuff {
            return self.keep_files(paths);
        }
        if let crate::state::Page::Member(id) = &self.page
            && let Some(kit) = crate::member::kit_of(paths)
        {
            let id = id.clone();
            return self.join_kit(&id, kit);
        }
        for p in paths.iter().filter(|p| p.is_file()) {
            let name = p.file_name().map_or_else(|| "file".to_owned(), |n| n.to_string_lossy().into_owned());
            if self.starts() && crate::pick::is_recipe(&name) {
                self.formula_from(p);
                continue;
            }
            // someone's crew member is for the crew, not for an agent to read
            if name.ends_with(".crew.json")
                && let Ok(words) = std::fs::read_to_string(p)
            {
                self.look_in(&words, "");
                continue;
            }
            self.attach(name, Bytes::File(p.clone()));
        }
    }

    /// Files the wisp has already, beside what you write.
    pub fn have(&mut self, files: &[Value]) {
        let key = self.draft_key().to_owned();
        self.have_in(&key, files);
    }

    /// The same, in the box that `key` names.
    pub(crate) fn have_in(&mut self, key: &str, files: &[Value]) {
        for f in files {
            self.files_made += 1;
            let one = File { n: self.files_made, name: s(f, "name").to_owned(), sent: Some(f.clone()) };
            self.files.entry(key.to_owned()).or_default().push(one);
        }
    }

    /// Files copied elsewhere, or a picture. False: only words, which the box takes itself.
    pub fn pasted(&mut self, c: &rune::ClipboardContent) -> bool {
        #[cfg(target_arch = "wasm32")]
        if !c.web_files().is_empty() {
            for f in c.web_files() {
                self.attach(f.name().to_owned(), Bytes::Pasted(f.clone()));
            }
            return true;
        }
        if !c.files().is_empty() {
            self.attach_paths(c.files());
        } else if let Some(png) = c.image() {
            self.attach("Pasted picture.png".to_owned(), Bytes::Here(png.png().to_vec()));
        } else {
            return false;
        }
        true
    }

    /// Files or a picture pasted in the box that `key` names.
    pub(crate) fn pasted_in(&mut self, key: &str, c: &rune::ClipboardContent) -> bool {
        for p in c.files().iter().filter(|p| p.is_file()) {
            let name = p.file_name().map_or_else(|| "file".to_owned(), |n| n.to_string_lossy().into_owned());
            self.attach_in(key, name, Bytes::File(p.clone()));
        }
        if c.files().is_empty() {
            let Some(png) = c.image() else { return false };
            self.attach_in(key, "Pasted picture.png".to_owned(), Bytes::Here(png.png().to_vec()));
        }
        true
    }

    /// The computer a new task goes to, by its name.
    pub(crate) fn where_new(&self) -> String {
        match &self.place {
            Place::Far(m) => self.place_name(m),
            _ => self.home_name(),
        }
    }

    pub fn attach(&mut self, name: String, from: Bytes) {
        if self.page == crate::state::Page::Stuff {
            return self.keep_bytes(name, from);
        }
        if self.takes_files() {
            return self.put_on_call(name, from);
        }
        let key = self.draft_key().to_owned();
        self.attach_in(&key, name, from);
    }

    /// The same, in the box that `key` names.
    pub(crate) fn attach_in(&mut self, key: &str, name: String, from: Bytes) {
        let key = key.to_owned();
        self.files_made += 1;
        let n = self.files_made;
        let ty = mime(&name).to_owned();
        self.files.entry(key.clone()).or_default().push(File { n, name: name.clone(), sent: None });
        let link = if self.starts() || key == crate::anywhere::KEY { self.there() } else { self.on(&key) };
        link.upload(name, ty, from, For::Uploaded(key.clone(), n));
    }

    pub fn attached(&mut self, key: &str, n: u64, r: Result<Value, String>) {
        let Some(list) = self.files.get_mut(key) else { return };
        match r {
            Ok(v) => {
                if let Some(f) = list.iter_mut().find(|f| f.n == n) {
                    f.sent = Some(json!({ "id": s(&v, "id"), "name": s(&v, "name"), "mime": s(&v, "mime"), "size": v.get("size") }));
                }
            }
            Err(e) => {
                list.retain(|f| f.n != n);
                self.say(e);
            }
        }
    }

    pub fn detach(&mut self, n: u64) {
        let key = self.draft_key().to_owned();
        self.detach_in(&key, n);
    }

    pub(crate) fn detach_in(&mut self, key: &str, n: u64) {
        if let Some(l) = self.files.get_mut(key) {
            l.retain(|f| f.n != n);
        }
    }

    /// A member named first ("@Docs fix the links"): the job is theirs.
    fn for_member(&self, text: &str) -> Option<(String, String)> {
        let rest = text.strip_prefix('@')?;
        let m = self
            .crew
            .iter()
            .filter(|m| rest.to_lowercase().starts_with(&s(m, "name").to_lowercase()) && !s(m, "name").is_empty())
            .max_by_key(|m| s(m, "name").len())?;
        let job = rest[s(m, "name").len()..].trim_start_matches([',', ':', ' ']).trim();
        (!job.is_empty()).then(|| (s(m, "id").to_owned(), job.to_owned()))
    }

    pub fn send(&mut self, tx: &mut Tx) {
        // what's in the box goes: nothing more is typed in it
        self.voice = None;
        let key = self.draft_key().to_owned();
        let text = self.drafts.get(&key).map_or_else(String::new, |d| d.text.trim().to_owned());
        let goal = self.extra.goal.as_ref().map(|g| g.text.trim().to_owned()).filter(|g| !g.is_empty());
        let files = self.files.get(&key).cloned().unwrap_or_default();
        if files.iter().any(|f| f.sent.is_none()) {
            self.say("Still attaching your files".to_owned());
            return;
        }
        let notes = if self.starts() { Vec::new() } else { self.notes().to_vec() };
        if text.is_empty() && files.is_empty() && notes.is_empty() && !self.commented() && (self.starts() || goal.is_none()) {
            return;
        }
        if files.is_empty() && notes.is_empty() && self.slash(&text, tx) {
            return;
        }
        let text = self.linked.get(&key).map_or_else(|| text.clone(), |n| crate::suggest::encoded(&text, n));
        let mut files: Vec<Value> = files.into_iter().filter_map(|f| f.sent).collect();
        files.extend(notes.iter().filter_map(|p| p.shot.clone()));
        let app = self.address();
        let lead = crate::remake::lead(&self.task(&key).map_or(Value::Null, crate::preview::row_of));
        let said = if self.starts() { Vec::new() } else { self.comments.get(&key).cloned().unwrap_or_default() };
        let text = with_comments(&said, &with_notes(&notes, app.split('/').next().unwrap_or_default(), &lead, &text));
        self.pop = None;
        self.past.hold = None;
        let typed = self.drafts.get(&key).map_or_else(String::new, |d| d.text.clone());
        crate::launch::remember(&mut self.past.prompts, &typed);
        self.past.at = None;
        self.past.made += 1;
        self.past.n = self.past.made;
        self.past.sends(crate::launch::Sent {
            n: self.past.n,
            page: self.page.clone(),
            key: key.clone(),
            text: typed,
            files: self.files.get(&key).cloned().unwrap_or_default(),
            links: self.linked.get(&key).cloned().unwrap_or_default(),
            extra: self.extra.clone(),
            comments: said.clone(),
            to: self.moves.get(&key).cloned(),
            pins: notes.clone(),
        });
        let new = !self.starts()
            && matches!(crate::launch::start_of(&text, now_ms(), false), crate::launch::Start::Draft(_) | crate::launch::Start::After(..));
        let sent = if self.for_wisp(&text).is_some() {
            let mut a = self.as_change(&text);
            if let Some(g) = &goal {
                a["goal"] = self.goal_with(g);
            }
            self.go_new(&text, a, &files)
        } else if new {
            // begun from a task's box: where that task works, with its agent
            let p = self.run_of(&key);
            let mut a = json!({ "agent": p.agent, "model": p.model, "mode": p.mode, "cwd": self.task(&key).map_or("", |t| s(t, "cwd")), "attachments": files });
            if let Some(g) = &goal {
                a["goal"] = self.goal_with(g);
            }
            self.begins_later(&text, &a)
        } else if self.starts() {
            self.send_new(&text, goal, &files)
        } else {
            // picked for another computer: it goes on there
            if self.crosses(&key) { self.cross(&key, &text, goal.as_deref(), &files) } else { self.send_on(&key, &text, goal, &files) }
        };
        if sent {
            if matches!(&self.page, crate::state::Page::Task(id) if *id == key) {
                self.latest(&key, tx);
            }
            self.drafts.insert(key.clone(), TextEdit::new(""));
            self.files.remove(&key);
            self.linked.remove(&key);
            if !said.is_empty() {
                self.comments.remove(&key);
                self.relay();
            }
            self.notes_went(&key);
            self.extra = Extra::default();
            self.keep();
        } else {
            self.past.took(self.past.n);
        }
        self.past.n = 0;
        self.open_begun();
        tx.focus("prompt", false);
    }

    /// These words are on their way: they're shown once the wisp takes longer than a moment.
    pub fn off(&mut self, key: &str, words: &str) {
        let words = crate::suggest::decoded(words).lines().next().unwrap_or_default().to_owned();
        let n = self.past.n;
        let key = self.past.sent.iter().find(|x| x.n == n).map_or_else(|| key.to_owned(), |x| x.key.clone());
        // one send is one line, also when it takes a few steps to get there
        if n > 0 && self.past.on_way.iter().any(|x| x.n == n) {
            return;
        }
        self.past.on_way.push(crate::launch::OnWay { n, key, at: now_ms(), words });
        self.link.wake_ms(crate::launch::MOMENT.unsigned_abs() + 20);
    }

    /// A new task: here, on another computer, in a sandbox, for a crew member, or at a time.
    fn send_new(&mut self, text: &str, goal: Option<String>, files: &[Value]) -> bool {
        let member = match &self.page {
            Page::Member(id) => Some((id.clone(), text.to_owned())),
            _ => self.for_member(&crate::suggest::decoded(text)),
        };
        if let Some((id, job)) = member {
            if goal.is_some() {
                self.say("A job for your crew takes no goal yet. Take it out, or start a plain task".to_owned());
                return false;
            }
            self.off(&id, text);
            self.link.cmd("crew.assign", json!({ "id": id, "prompt": job, "attachments": files }), self.created());
            return true;
        }
        let mut a = self.new_args(text);
        if let Some(g) = goal {
            a["goal"] = self.goal_with(&g);
        }
        if let Some(path) = self.to_set_up() {
            self.set_up_then(&path, text, a, files);
            return true;
        }
        self.go_new(text, a, files)
    }

    /// What a new task is made of, as the box has it picked.
    #[must_use]
    pub fn new_args(&self, text: &str) -> Value {
        let mut a = json!({ "prompt": text, "agent": self.pick.agent });
        for (k, v) in
            [("model", &self.pick.model), ("mode", &self.pick.mode), ("effort", &self.pick.effort), ("account", &self.pick.account)]
        {
            if !v.is_empty() {
                a[k] = json!(v);
            }
        }
        if let Some(p) = self.projects().list.iter().find(|p| p.id == self.pick.project).filter(|p| !p.path.is_empty()) {
            a["cwd"] = json!(p.path);
        }
        if self.place_has_trees() {
            a["worktree"] = json!(self.own_tree(&self.pick.project));
        }
        a
    }

    /// The rest of a new task: where it goes, and when.
    pub fn go_new(&mut self, text: &str, mut a: Value, files: &[Value]) -> bool {
        if let Place::Sandbox(to) = self.place.clone() {
            if !files.is_empty() || self.team_rows().is_some() {
                self.say("A sandbox can't take files or helpers from here yet".to_owned());
                return false;
            }
            if !to.is_empty() {
                a["destination"] = json!(to);
            }
            self.start_box(a);
            return true;
        }
        if !files.is_empty() {
            a["attachments"] = json!(files);
        }
        if let Some(t) = self.team_rows() {
            a["team"] = json!(t);
        }
        // the file's own fields, over the picks: that's what it was picked for
        if let (Some(f), Some(o)) = (&self.extra.file, a.as_object_mut()) {
            o.extend(f.adds.clone());
        }
        if let Some(x) = self.instead_of_auto() {
            a["autoOverride"] = x;
        }
        self.auto_shown = false;
        if let Some(at) = self.extra.when.and_then(|b| clock::back_at(b, now_ms())) {
            self.there().cmd("later.plan", json!({ "kind": "task", "at": at, "body": a }), For::Plans);
            self.say(format!("It starts {}", lower(&clock::said(at, now_ms()))));
            return true;
        }
        if !self.extra.dirs.is_empty() {
            a["dirs"] = json!(self.extra.dirs);
        }
        if self.past.anyway {
            a["confirmLimit"] = json!(true);
        }
        if self.begins_later(text, &a) {
            return true;
        }
        if let Some(words) = text.strip_prefix("/terminal").filter(|r| r.starts_with(char::is_whitespace) && !r.trim().is_empty()) {
            (a["prompt"], a["terminal"]) = (json!(words.trim()), json!(true));
        }
        if !self.extra.also.is_empty() || self.extra.way.differs() {
            self.send_several(&a);
            return true;
        }
        let far = if let Place::Far(id) = &self.place { Some(id.clone()) } else { None };
        self.off("", text);
        self.begin_task(a);
        if let Some(id) = far {
            self.say(format!("Starting on {}", self.place_name(&id)));
        }
        true
    }

    /// Words that say the task starts another time: kept as a draft, after a task, or at that time.
    fn begins_later(&mut self, text: &str, a: &Value) -> bool {
        use crate::launch::{Start, start_of};
        let now = now_ms();
        let with = |words: &str| {
            let mut b = a.clone();
            b["prompt"] = json!(words);
            b
        };
        let (plan, say) = match start_of(text, now, !self.conf_is("settings.readTimes", "off")) {
            Start::Now => return false,
            Start::Draft(w) => (json!({ "kind": "task", "draft": true, "body": with(&w) }), "Kept as a draft in Automations".to_owned()),
            Start::After(id, w) => {
                let title = self.task(&id).map_or_else(String::new, |t| s(t, "title").to_owned());
                (
                    json!({ "kind": "task", "after": { "id": id, "title": title }, "body": with(&w) }),
                    format!("It starts once “{title}” is settled"),
                )
            }
            Start::At { at, words, remind: true } => {
                (json!({ "kind": "reminder", "at": at, "text": words }), format!("You're reminded {}", lower(&clock::said(at, now))))
            }
            Start::At { at, words, .. } => {
                (json!({ "kind": "task", "at": at, "body": with(&words) }), format!("It starts {}", lower(&clock::said(at, now))))
            }
        };
        self.there().cmd("later.plan", plan, For::Plans);
        self.say(say);
        true
    }

    /// A message on the open task: an answer to what it asks, a follow-up now or next, or one for later.
    pub fn send_on(&mut self, id: &str, text: &str, goal: Option<String>, files: &[Value]) -> bool {
        let words = text.is_empty() && files.is_empty();
        if words && let Some(g) = goal {
            self.set_goal(id, &g);
            return true;
        }
        if let Some(g) = goal.filter(|g| !self.has_goal(id, g)) {
            self.on(id).cmd(
                "goal.set",
                {
                    let mut a = self.goal_with(&g);
                    a["id"] = json!(id);
                    a["kick"] = json!(false);
                    a
                },
                For::Other,
            );
        }
        if words {
            return true;
        }
        if let Some(at) = self.extra.when.and_then(|b| clock::back_at(b, now_ms())) {
            self.on(id).cmd(
                "later.add",
                json!({ "sessionId": id, "text": text, "at": at, "attachments": files }),
                For::Said(format!("It goes {}", lower(&clock::said(at, now_ms())))),
            );
            return true;
        }
        // a member named first is who it's for: their answer comes under the message, and the agent isn't stopped
        if files.is_empty()
            && self.machine_of(id).is_none()
            && let Some((who, words)) = crate::suggest::asked_of(text).or_else(|| self.for_member(text).map(|(m, words)| (vec![m], words)))
        {
            self.say("Asking".to_owned());
            for m in who {
                self.link.cmd("crew.ask", json!({ "sessionId": id, "id": m, "text": words }), For::Said(String::new()));
            }
            return true;
        }
        // you wrote back: its ask to look at the page is behind you
        self.page_answered(id);
        let back = For::Sent(self.past.n, id.to_owned(), text.to_owned());
        let ask = self.open_of(id).and_then(Transcript::ask);
        if let Some(ask) = ask.filter(|_| files.is_empty()) {
            self.say_soon(id, text, files, Some(&ask.id));
            self.on(id).cmd("runtime.answer", json!({ "id": id, "text": text, "askId": ask.id }), back);
            return true;
        }
        // a message that begins with a time goes then
        if !text.starts_with('@')
            && !self.conf_is("settings.readTimes", "off")
            && self.task(id).is_some_and(|t| s(t, "parentId").is_empty() || t.get("sideOf").is_some_and(|v| !v.is_null()))
            && let Some((at, words, remind)) = clock::lead(text, now_ms())
        {
            let a = json!({ "sessionId": id, "text": words, "at": at, "remind": remind, "attachments": files });
            let when = lower(&clock::said(at, now_ms()));
            self.on(id).cmd("later.add", a, For::Said(if remind { format!("You're reminded {when}") } else { format!("It goes {when}") }));
            return true;
        }
        // your pick for this task, else the setting's
        let mut a = json!({ "id": id, "text": text, "queue": self.queues(id) });
        if self.past.anyway {
            a["confirmLimit"] = json!(true);
        }
        if let Some(r) = self.runs.get(id) {
            a["run"] = json!({ "agent": r.agent, "model": r.model, "effort": r.effort });
        }
        if !files.is_empty() {
            a["attachments"] = json!(files);
        }
        if let Some(t) = self.team_rows() {
            a["team"] = json!(t);
        }
        self.say_soon(id, text, files, None);
        self.on(id).cmd("runtime.followUp", a, back);
        true
    }

    /// An issue becomes the start of a prompt you can still change.
    pub fn from_issue(&mut self, i: usize, tx: &mut Tx) {
        let Some(x) = self.issues.get(i) else { return };
        let words = format!("Fix {}: {}\n{}\n", s(x, "ref"), s(x, "title"), s(x, "url"));
        if let Some(d) = self.draft() {
            *d = TextEdit::new(if d.text.trim().is_empty() { words } else { format!("{}\n\n{words}", d.text.trim_end()) });
        }
        self.pop = None;
        tx.focus("prompt", false);
    }

    /// A goal as the wisp takes it: its words, and who checks it if that isn't the wisp itself.
    pub(crate) fn goal_with(&self, g: &str) -> Value {
        let mut a = json!({ "text": g });
        if !self.extra.judges.is_empty() || self.extra.judged {
            a["judges"] = json!(self.extra.judges);
            a["vote"] = json!(if self.extra.vote.is_empty() { "majority" } else { &self.extra.vote });
        }
        a
    }

    /// Who checks a goal when you don't say: read when a new one is written.
    pub fn ask_judges(&mut self) {
        let fill = !self.extra.judged;
        let done = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let Ok(v) = r else { return };
            a.judges = v.as_array().into_iter().flatten().find(|x| s(x, "name") == "default").map_or(json!({}), |x| x["spec"].clone());
            if fill && a.extra.goal.is_some() && !a.extra.judged {
                a.extra.judges = judges_in(&a.judges);
                s(&a.judges, "vote").clone_into(&mut a.extra.vote);
                a.extra.judged = true;
            }
        });
        self.link.cmd("resources.export", json!({ "kinds": ["goal"] }), For::Then(done));
    }

    /// Whether these are the ones every goal is checked by.
    #[must_use]
    pub fn usual_judges(&self) -> bool {
        let vote = |v: &str| if v.is_empty() { "majority".to_owned() } else { v.to_owned() };
        judges_in(&self.judges) == self.extra.judges
            && (self.extra.judges.len() < 2 || vote(s(&self.judges, "vote")) == vote(&self.extra.vote))
    }

    /// Every goal from now on is checked by these.
    pub fn always_judge(&mut self) {
        let mut spec = if self.judges.is_object() { self.judges.clone() } else { json!({}) };
        spec["judges"] = json!(self.extra.judges);
        spec["vote"] = json!(if self.extra.vote.is_empty() { "majority" } else { &self.extra.vote });
        self.judges.clone_from(&spec);
        let a = json!({ "resources": [{ "kind": "goal", "name": "default", "spec": spec }], "trust": true });
        self.link.cmd("resources.apply", a, For::Said("Your goals are checked like this from now on".to_owned()));
    }

    /// The line a goal is written in, in the box. Pressed again it goes when nothing was written in it, and only then.
    pub fn write_goal(&mut self, tx: &mut Tx) {
        match &self.extra.goal {
            Some(g) if g.text.trim().is_empty() => {
                self.drop_goal();
                return tx.focus("prompt", false);
            }
            Some(_) => {}
            None => {
                let id = self.draft_key().to_owned();
                if let Some(g) = self.task(&id).filter(|t| crate::ui::work::aims(t)).map(|t| t["goal"].clone()) {
                    return self.edit_goal(&g, tx);
                }
                self.extra.goal = Some(TextEdit::new(""));
                self.ask_judges();
            }
        }
        self.to_goal(tx);
    }

    /// A goal on its own: what's done is checked against it now. A task that was cut short has nothing to check, so it
    /// goes on, once the goal is there.
    pub fn set_goal(&mut self, id: &str, words: &str) {
        let short = self
            .task(id)
            .is_some_and(|t| s(t, "state") != "running" && (wisp_view::sections::truthy(t, "stopped") || s(t, "halt") == "failed"));
        let when = self.extra.when;
        if self.has_goal(id, words) {
            self.say("It works towards that already".to_owned());
            if short {
                self.goes_on_until(id, words, when);
            }
            return;
        }
        let mut a = self.goal_with(words);
        a["id"] = json!(id);
        a["kick"] = json!(true);
        let (me, wrote) = (id.to_owned(), Extra { goal: Some(TextEdit::new(words)), ..self.extra.clone() });
        self.then(id, "goal.set", a, move |a, r| match r {
            Ok(v) => {
                a.say("It works until that holds".to_owned());
                if short {
                    a.goes_on_until(&me, s(&v, "text"), when);
                }
            }
            Err(e) => {
                a.say(e);
                // back in its box, to change and send again
                if a.draft_key() == me && a.extra.goal.is_none() {
                    a.extra = wrote;
                }
            }
        });
    }

    fn goes_on_until(&mut self, id: &str, goal: &str, when: Option<Back>) {
        let now = std::mem::replace(&mut self.extra.when, when);
        self.send_on(id, &format!("Carry on until this holds: {goal}"), None, &[]);
        self.extra.when = now;
    }

    /// Enter in the goal's line sends, unless Settings has it for a new line there as in the prompt.
    pub fn goal_sends(&self) -> bool {
        match self.conf("settings.sendShortcut").as_str() {
            Some("mod-enter") => false,
            Some("mod-enter-multiline") => !self.extra.goal.as_ref().is_some_and(|g| g.text.contains('\n')),
            _ => true,
        }
    }

    /// The keyboard goes to the goal's line. Said twice: a list that closes gives it to the prompt after this.
    pub fn to_goal(&mut self, tx: &mut Tx) {
        self.suggest = None;
        self.focus = Some("goal-in");
        tx.focus_when_shown("goal-in", false);
    }

    /// The goal it has, in the line where one is written.
    pub fn edit_goal(&mut self, g: &Value, tx: &mut Tx) {
        self.extra.goal = Some(TextEdit::new(s(g, "text")));
        self.extra.judges = judges_in(g);
        s(g, "vote").clone_into(&mut self.extra.vote);
        self.extra.judged = true;
        self.pop = None;
        self.ask_judges();
        self.to_goal(tx);
    }

    pub fn drop_goal(&mut self) {
        self.extra.goal = None;
        self.extra.judges.clear();
        self.extra.vote.clear();
        self.extra.judged = false;
        if self.pop == Some(crate::state::Pop::Goal) {
            self.pop = None;
        }
    }

    /// Enter in the goal's line: a new task still needs saying what to do, else all of it goes.
    pub fn enter_goal(&mut self, tx: &mut Tx) {
        let said = self.drafts.get(self.draft_key()).is_some_and(|d| !d.text.trim().is_empty());
        if self.starts() && !said { tx.focus("prompt", false) } else { self.send(tx) }
    }

    /// The task works on exactly this already: setting it again would start its rounds over.
    fn has_goal(&self, id: &str, words: &str) -> bool {
        let vote = |v: &str| if v.is_empty() { "majority".to_owned() } else { v.to_owned() };
        self.task(id).and_then(|t| t.get("goal")).is_some_and(|g| {
            !matches!(s(g, "status"), "met" | "handed" | "paused" | "out" | "impossible")
                && s(g, "text").trim() == words
                && judges_in(g) == self.extra.judges
                && (self.extra.judges.len() < 2 || vote(s(g, "vote")) == vote(&self.extra.vote))
        })
    }

    pub fn read_issues(&mut self) {
        self.issues.clear();
        "Looking for issues".clone_into(&mut self.issues_say);
        let p = self.projects().list.iter().find(|p| p.id == self.pick.project).map(|p| p.id.clone());
        self.there().cmd("issues.list", json!({ "source": self.issue_from, "project": p, "q": self.pop_q.text.trim() }), For::Issues);
    }
}

/// A path under your home, the short way.
#[must_use]
pub fn tilde(p: &str) -> String {
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && p.starts_with(&h) => format!("~{}", &p[h.len()..]),
        _ => p.to_owned(),
    }
}

/// Words as a sentence: a capital, and a full stop.
pub fn sentence(x: &str) -> String {
    let mut c = x.trim().chars();
    let s: String = c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect());
    if s.is_empty() || s.ends_with(['.', '!', '?']) { s } else { format!("{s}.") }
}

pub fn lower(x: &str) -> String {
    let mut c = x.chars();
    c.next().map_or_else(String::new, |f| f.to_lowercase().chain(c).collect())
}
