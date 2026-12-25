//! Going on with a turn that was still at work when its task was forked: the fork's first turn has the same message and
//! the steps taken so far, and its agent goes on from there in the fork's own folder. The task forked works on.

use serde_json::{Value, json};
use wisp_runtime_api::model::{QueueItem, Session, Turn};
use wisp_store::{Cond, Query, Row};

use crate::error::Result;
use crate::runtime::Runtime;

/// Rows a write copies at once: a turn can have thousands, and other tasks write meanwhile.
const AT_ONCE: usize = 1000;

/// What a fork's first run has of the turn it goes on with (`next.goOn`).
struct Going {
    task: String,
    turn: String,
    upto: u64,
    said: String,
    /// the conversation had this message when the fork copied it
    heard: bool,
}

impl Going {
    /// `next`'s, when `item` is that turn's message: sent something else first, the fork does that.
    fn of(next: &Value, item: &QueueItem) -> Option<Self> {
        let g = next.get("goOn")?;
        let word = |k: &str| g.get(k).and_then(Value::as_str).map(str::to_owned);
        let it = Self {
            task: word("task")?,
            turn: word("turn")?,
            upto: g.get("upto")?.as_u64()?,
            said: word("said")?,
            heard: g.get("heard") == Some(&json!(true)),
        };
        (it.said == item.text).then_some(it)
    }
}

/// What the fork's agent is told. `knows`: it has the conversation, this message in it.
fn told(said: &str, knows: bool, apart: bool) -> String {
    let place = if apart {
        "You work in a copy of its folder, on a branch of your own"
    } else {
        "It works in the same folder as you, so its edits show up there too"
    };
    let start =
        format!("This task was just forked from another one that was in the middle of answering. That one carries on by itself. {place}.");
    if knows {
        format!(
            "{start} The conversation so far is yours, with the steps already taken. Go on with the user's last message from where it stopped: don't start over, and run again any step whose result you don't have."
        )
    } else {
        format!(
            "{start} Some of the work below may be done already: read the files and `git diff` first, then go on from there.\n\n## The user's message\n\n{said}"
        )
    }
}

impl Runtime {
    /// `next.goOn` for a fork made while `t` is at work: the turn, and how far its steps had come.
    pub(super) async fn goes_on(&self, src: &Session, t: &Turn) -> Result<Value> {
        let upto = self.repo.next_seq(src.id.as_str()).await?.saturating_sub(1);
        Ok(json!({ "task": src.id, "turn": t.id, "upto": upto, "said": t.prompt, "heard": self.live_talk(src.id.as_str()).is_some() }))
    }

    /// Puts the steps taken so far under the fork's own turn, and `prompt` is what its agent is told then. A turn that
    /// hadn't begun (held, or its first step still to come) has its message sent as it is.
    pub(crate) async fn go_on(&self, s: &Session, turn: &Turn, of: (&Value, &QueueItem), prompt: &mut String) -> Result<()> {
        let Some(g) = Going::of(of.0, of.1) else { return Ok(()) };
        let (of, upto) = (g.turn.clone(), g.upto);
        let q = Query::new().eq("turn_id", of).cond("seq", Cond::Lte(upto.into())).asc("seq");
        let rows = self.repo.store.read_async(move |r| r.query("event", &q)).await?;
        if rows.is_empty() {
            return Ok(());
        }
        let mut rows: Vec<Row> = rows
            .into_iter()
            .map(|mut r| {
                r.remove("id"); // the store numbers its own rows
                r.insert("session_id".into(), json!(s.id));
                r.insert("turn_id".into(), json!(turn.id));
                r
            })
            .collect();
        while !rows.is_empty() {
            let rest = rows.split_off(rows.len().min(AT_ONCE));
            let some = std::mem::replace(&mut rows, rest);
            self.repo.store.write(move |w| w.append("event", some).map(drop)).await?;
        }
        let apart = self.repo.session(&g.task).await.map_or(true, |m| m.cwd != s.cwd);
        *prompt = told(prompt, g.heard && s.resume_id.is_some(), apart);
        Ok(())
    }
}
