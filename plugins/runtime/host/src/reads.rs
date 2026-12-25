//! What an agent reads of the user's tasks (v1 routes/internal.js `/internal/sessions/:id`,
//! `/internal/session/:id`, `sessionLine`, `sessionText`): plain text it can quote. A capped agent
//! reads only its own task and the ones under it (the kernel's scope lets an `agent:session` read any).

use std::sync::Arc;

use wisp_runtime_api::commands::{AgentSessionArgs, AgentSessionsArgs, AgentText, ListArgs};
use wisp_runtime_api::model::{Summary, TurnStatus};

use crate::error::Result;
use crate::runtime::Runtime;

/// v1 `age`: "5m ago", "3h ago", "2d ago" (Math.round of minutes, hours, days).
fn age(now: i64, t: i64) -> String {
    let round = |x: i64, d: i64| (x + d / 2).div_euclid(d);
    let m = round(now - t, 60_000);
    if m < 1 {
        "just now".into()
    } else if m < 60 {
        format!("{m}m ago")
    } else if m < 48 * 60 {
        format!("{}h ago", round(m, 60))
    } else {
        format!("{}d ago", round(m, 1440))
    }
}

fn clip(s: &str, n: usize) -> String {
    let t: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > n { format!("{}…", t.chars().take(n - 1).collect::<String>()) } else { t }
}

/// The state's wire name (`review`, `running`, …).
fn state(s: wisp_runtime_api::model::SessionState) -> String {
    serde_json::to_value(s).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

fn project(cwd: &str) -> &str {
    cwd.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(cwd)
}

fn line(x: &Summary, now: i64) -> String {
    let model = if x.model.is_empty() { String::new() } else { format!(" ({})", x.model) };
    let tail = if state(x.state) == "running" && !x.live.is_empty() {
        format!(": {}", x.live)
    } else if x.preview.is_empty() {
        String::new()
    } else {
        format!(": {}", clip(&x.preview, 160))
    };
    format!(
        "- `{}` **{}** — {}{}, {}{model}, {}, {}{tail}",
        x.id,
        x.title,
        if x.archived { "archived, " } else { "" },
        state(x.state),
        x.agent,
        project(&x.cwd),
        age(now, x.updated_at)
    )
}

impl Runtime {
    /// A capped agent's reads stay in its own tree (v1 read its project; the lead chose own task + children).
    async fn capped_sees(&self, asking: &str, id: &str, capped: bool) -> bool {
        !capped || self.under(id, asking).await
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    /// `mask`: each row as `runtime.list` answers it, .env values masked (ADR-0050).
    pub async fn agent_sessions(&self, a: &AgentSessionsArgs, capped: bool, mask: bool) -> Result<AgentText> {
        let me = self.get(&a.session).await?;
        let now = self.now();
        let states: Option<Vec<String>> = a.state.as_ref().map(|s| s.split(',').map(|x| x.trim().to_owned()).collect());
        let words: Vec<String> =
            a.query.as_deref().unwrap_or("").to_lowercase().split_whitespace().map(|w| w.trim_start_matches('#').to_owned()).collect();
        let mut all = Vec::new();
        for x in self.list(&ListArgs::default()) {
            let x = if mask { Arc::new(crate::env_row::summary_out(self, &x, true)) } else { x };
            let parent = me.lead().map(|p| p.0.as_str());
            // a side discussion is the user's own task, a subagent is its lead's
            let sub = x.parent_id.is_some() && x.fields.get("sideOf").is_none_or(serde_json::Value::is_null);
            if x.id.0 == a.session || sub || x.agent == "wisp" || Some(x.id.0.as_str()) == parent {
                continue;
            }
            if (!a.archived.unwrap_or(false) && x.archived) || states.as_ref().is_some_and(|s| !s.iter().any(|st| *st == state(x.state))) {
                continue;
            }
            let hay = format!("{} {}", x.title, x.preview).to_lowercase();
            if !words.iter().all(|w| hay.contains(w.as_str())) || !self.capped_sees(&a.session, &x.id.0, capped).await {
                continue;
            }
            all.push(x);
        }
        all.sort_by_key(|x| std::cmp::Reverse(x.updated_at));
        let n = a.limit.unwrap_or(20).clamp(1, 100) as usize;
        let list: Vec<String> = all.iter().take(n).map(|x| line(x, now)).collect();
        let text = if list.is_empty() {
            "No tasks match.".to_owned()
        } else {
            let more = if all.len() > list.len() { format!(", the newest {}", list.len()) } else { String::new() };
            format!(
                "{} task{}{more}. Read one with wisp_session; show one in your answer with a task block.\n\n{}",
                all.len(),
                if all.len() == 1 { "" } else { "s" },
                list.join("\n")
            )
        };
        Ok(AgentText { text: Some(text), error: None })
    }

    /// A turn's work as an agent reads it: the feed's Quiet rows in words, at most 20 lines.
    async fn did(&self, t: &wisp_runtime_api::model::Turn) -> Vec<String> {
        use wisp_runtime_api::feed_reduce::{Reducer, TurnEnd};
        use wisp_runtime_api::model::TurnStatus;
        let Ok(steps) = self.repo.steps(t.id.as_str(), None).await else { return Vec::new() };
        let Ok(steps) = crate::env_view::mask_items(steps) else { return Vec::new() };
        let end = match t.status {
            TurnStatus::Done => Some(TurnEnd::Finished),
            TurnStatus::Error | TurnStatus::Stopped => Some(TurnEnd::Cut),
            TurnStatus::Running | TurnStatus::Held => None,
        };
        let at = t.ended_at.or_else(|| steps.iter().map(|x| x.t).max()).unwrap_or(t.started_at);
        let f = Reducer::from_steps(&steps, end.map(|how| (how, at)));
        let quiet = wisp_runtime_api::feed::Prefs { density: wisp_runtime_api::feed::Density::Quiet, thinking: false, opened: Vec::new() };
        let rows = wisp_runtime_api::feed_project::project(f.items(), end.is_none(), &quiet);
        let took = t.ended_at.map(|e| e - t.started_at).filter(|d| *d >= 0);
        let subs = self.handoffs(t, &f).await;
        let look = |i: &wisp_runtime_api::feed::Item| subs.get(&i.id).cloned().unwrap_or_default();
        wisp_runtime_api::feed_words::plain_lines(&f, &rows, took, 20, &look)
    }

    /// How the subagents of each wisp hand-off in `f` stand (its item id → them), from the lead's delegation records and
    /// each child's turn: what the web's hand-off card says, for an agent reading the task (QA #7).
    pub(crate) async fn handoffs(
        &self,
        t: &wisp_runtime_api::model::Turn,
        f: &wisp_runtime_api::feed_reduce::Reducer,
    ) -> std::collections::HashMap<u64, Vec<wisp_runtime_api::feed_words::SubagentInfo>> {
        use serde_json::Value;
        use wisp_runtime_api::feed::{ItemStatus, Via};
        use wisp_runtime_api::model::TurnStatus;
        let mut out = std::collections::HashMap::new();
        let hands: Vec<_> = f.items().filter(|i| i.via == Some(Via::Wisp)).collect();
        if hands.is_empty() {
            return out;
        }
        let records: Vec<Value> = match self.repo.turns(t.session_id.as_str(), None, None).await {
            Ok(ts) => ts
                .iter()
                .filter_map(|x| x.ext.get("wisp.runtime").and_then(|r| r.get("delegations")).and_then(Value::as_array))
                .flatten()
                .cloned()
                .collect(),
            Err(_) => return out,
        };
        let now = self.now();
        for h in hands {
            let mut list = Vec::new();
            for (name, _, turn) in wisp_runtime_api::feed_words::handoff_records(h.label.as_deref().unwrap_or(""), h.t, &records) {
                let Ok(c) = self.repo.turn(&turn).await else { continue };
                let status = match c.status {
                    TurnStatus::Running | TurnStatus::Held => ItemStatus::Running,
                    TurnStatus::Done => ItemStatus::Done,
                    TurnStatus::Error => ItemStatus::Failed,
                    TurnStatus::Stopped => ItemStatus::Interrupted,
                };
                let took = Some(c.ended_at.unwrap_or(now) - c.started_at).filter(|d| *d >= 0);
                list.push(wisp_runtime_api::feed_words::SubagentInfo { name, status, took, doing: None });
            }
            out.insert(h.id, list);
        }
        out
    }

    pub async fn agent_session(&self, a: &AgentSessionArgs, capped: bool) -> Result<AgentText> {
        let id = a.of.trim().trim_start_matches("wisp:");
        let missing = || AgentText {
            text: Some(format!(
                "No wisp task `{id}` on this computer. It may have been deleted, or it ran on another machine. List tasks with wisp_sessions."
            )),
            error: None,
        };
        let Ok(x) = self.get(id).await else { return Ok(missing()) };
        if !self.capped_sees(&a.session, id, capped).await {
            return Ok(AgentText {
                text: Some("Refused: this task was started with a mode cap, so it reads only its own task and the ones under it.".into()),
                error: None,
            });
        }
        let turns = self.turns(id, None, None).await?;
        let now = self.now();
        let model = if x.model.is_empty() { String::new() } else { format!(" ({})", x.model) };
        let mut out = vec![
            format!("# {}", x.title),
            format!(
                "Task `{}` · {}{} · {}{model} · project {} · updated {}",
                x.id,
                if x.archived { "archived · " } else { "" },
                state(x.state),
                x.agent,
                project(&x.cwd),
                age(now, x.updated_at)
            ),
            format!("Folder: `{}`", x.cwd),
        ];
        let asks = requests(&turns);
        let pick = a.turn.filter(|n| *n > 0).map_or_else(|| turns.last(), |n| turns.get(n as usize - 1));
        let Some(t) = pick else {
            out.extend([
                String::new(),
                format!("Turn {} doesn't exist; this task has {}.", a.turn.unwrap_or(0), turns.len()),
                String::new(),
                "## Requests".into(),
            ]);
            out.extend(asks);
            return Ok(AgentText { text: Some(out.join("\n")), error: None });
        };
        let i = turns.iter().position(|x| x.id == t.id).unwrap_or(0);
        out.extend([
            String::new(),
            format!("## Turn {} of {}", i + 1, turns.len()),
            format!("Asked: {}", clip(&t.prompt, 600)),
            String::new(),
        ]);
        // what it did, in the chat feed's Quiet words (ADR-0221): the steps masked as `runtime.activity` answers them,
        // left out when they couldn't be (fail closed)
        // its paths as its folder names them (QA r4: "Failed: Edited /private/tmp/…/math.py")
        let did: Vec<String> = self.did(t).await.into_iter().map(|l| wisp_runtime_api::feed_words::relative(&l, &x.cwd)).collect();
        if !did.is_empty() {
            out.push("What it did:".into());
            out.extend(did);
            out.push(String::new());
        }
        // its words, the ```wisp blocks drawn for people left out (QA r2)
        out.push(
            t.text
                .as_deref()
                // a turn that ended without one says how it ended, not that one is coming (QA r4)
                .map_or_else(
                    || match t.status {
                        TurnStatus::Stopped => "(stopped before it answered)".into(),
                        TurnStatus::Error => "(it failed before it answered)".into(),
                        _ => "(no answer yet)".into(),
                    },
                    |a| wisp_runtime_api::feed_words::without_blocks(a).trim_end().to_owned(),
                ),
        );
        out.extend([String::new(), "## Requests".into()]);
        out.extend(asks);
        Ok(AgentText { text: Some(out.join("\n")), error: None })
    }
}

/// How a check-in the agent scheduled for itself (`resume_later`) starts: wisp's words, not the user's.
pub(crate) const OWN_CHECK_IN: &str = "(wisp: this is the follow-up you scheduled";

/// The task's asks, numbered as its turns (`turn=N` reads one). A run of check-ins the agent scheduled for itself is one
/// line: a long CI wait was 50 of a task's 74 requests and buried what the user asked.
fn requests(turns: &[wisp_runtime_api::model::Turn]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(t) = turns.get(i) {
        let run = turns[i..].iter().take_while(|t| t.prompt.starts_with(OWN_CHECK_IN) && t.status == TurnStatus::Done).count();
        if run > 1 {
            out.push(format!("{}–{}. _{run} check-ins the agent scheduled for itself_", i + 1, i + run));
            i += run;
            continue;
        }
        let note = match t.status {
            TurnStatus::Running => " _(running)_",
            TurnStatus::Error => " _(failed)_",
            TurnStatus::Stopped => " _(stopped)_",
            _ => "",
        };
        out.push(format!("{}. {}{note}", i + 1, clip(&t.prompt, 300)));
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use wisp_runtime_api::model::{Turn, TurnStatus};

    use super::requests;

    fn turn(prompt: &str, status: TurnStatus) -> Turn {
        Turn { prompt: prompt.into(), status, ..Turn::default() }
    }

    #[test]
    fn a_run_of_the_agents_own_check_ins_is_one_line_and_the_numbers_stay_the_turns() {
        let check =
            "(wisp: this is the follow-up you scheduled at 10:00 for 10:15. Carry on from where this conversation left off.) Check CI";
        let turns = [
            turn("Fix the login", TurnStatus::Done),
            turn(check, TurnStatus::Done),
            turn(check, TurnStatus::Done),
            turn(check, TurnStatus::Done),
            turn("Merge it", TurnStatus::Done),
            turn(check, TurnStatus::Done),
            turn(check, TurnStatus::Stopped),
            turn("(wisp: this is the follow-up the user scheduled at 9:00 for 9:30.) Ship it", TurnStatus::Done),
        ];
        let r = requests(&turns);
        assert_eq!(r[0], "1. Fix the login");
        assert_eq!(r[1], "2–4. _3 check-ins the agent scheduled for itself_");
        assert_eq!(r[2], "5. Merge it");
        // one alone, a stopped one and one the user scheduled are each their own line
        assert!(r[3].starts_with("6. (wisp: this is the follow-up you scheduled"), "{r:?}");
        assert!(r[4].starts_with("7. ") && r[4].ends_with("_(stopped)_"), "{r:?}");
        assert!(r[5].starts_with("8. (wisp: this is the follow-up the user scheduled"), "{r:?}");
        assert_eq!(r.len(), 6);
    }
}
