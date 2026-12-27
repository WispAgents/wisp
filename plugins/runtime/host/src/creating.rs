//! New tasks being made under the id their client already shows (`runtime.create`'s `id`, ADR-0017): the row and page
//! are on screen at once, but the task is in the store only once its project, worktree and hooks are read, and its
//! first turn starts only once its worktree is made and set up. A Stop pressed then failed with "no task" (the create
//! took more than the 5 s a write waits for the one before it) or did nothing (the worktree came back and its first
//! turn started anyway). A Stop on a task being made is kept here: its first turn waits, held, and never starts by
//! itself. A follow-up sent then waits for the task to be saved instead of failing: until its first turn is starting, or
//! for a task held for its worktree until its create ends (it would run in the main checkout before the worktree).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::watch;

#[derive(Debug)]
struct Entry {
    /// a Stop reached it while it was being made
    stopped: bool,
    /// true once its row is in the store (or its create ended)
    saved: watch::Sender<bool>,
}

/// Every task being made (one `Runtime` keeps one).
#[derive(Debug, Default)]
pub(crate) struct Creating {
    inner: Arc<Mutex<HashMap<String, Entry>>>,
}

fn lock(m: &Mutex<HashMap<String, Entry>>) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Creating {
    /// `id` is being made until the returned guard drops; None when a create of it is already under way (that one's
    /// guard keeps it).
    pub(crate) fn begin(&self, id: &str) -> Option<Made> {
        let mut m = lock(&self.inner);
        if m.contains_key(id) {
            return None;
        }
        m.insert(id.to_owned(), Entry { stopped: false, saved: watch::channel(false).0 });
        Some(Made { inner: self.inner.clone(), id: id.to_owned() })
    }

    /// A Stop for `id`: kept when it is being made (true). Marked before the Stop reads the task, so a create that saves
    /// it and then finds no mark is read by that Stop as saved (and stopped there, as any starting task).
    pub(crate) fn stop(&self, id: &str) -> bool {
        lock(&self.inner).get_mut(id).is_some_and(|e| {
            e.stopped = true;
            true
        })
    }

    /// Whether a Stop reached `id` while it was being made.
    pub(crate) fn stopped(&self, id: &str) -> bool {
        lock(&self.inner).get(id).is_some_and(|e| e.stopped)
    }

    /// `id`'s row is in the store: what waits for it goes on.
    pub(crate) fn saved(&self, id: &str) {
        if let Some(e) = lock(&self.inner).get(id) {
            e.saved.send_replace(true);
        }
    }

    /// Waits until `id` is saved, when it is being made; at once otherwise.
    pub(crate) async fn until_saved(&self, id: &str) {
        let rx = lock(&self.inner).get(id).map(|e| e.saved.subscribe());
        if let Some(mut rx) = rx {
            // a closed channel is a create that ended: its guard dropped the entry
            let _ = rx.wait_for(|s| *s).await;
        }
    }
}

/// A task being made (`Creating::begin`); dropped when its create ended, saved or not.
#[derive(Debug)]
pub(crate) struct Made {
    inner: Arc<Mutex<HashMap<String, Entry>>>,
    id: String,
}

impl Drop for Made {
    fn drop(&mut self) {
        if let Some(e) = lock(&self.inner).remove(&self.id) {
            e.saved.send_replace(true);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use wisp_runtime_api::SessionId;
    use wisp_runtime_api::commands::{FollowUpArgs, StartArgs};
    use wisp_runtime_api::model::SessionState;
    use wisp_store::{Location, Store, SystemClock};

    use crate::error::RuntimeError;
    use crate::repo::Repo;
    use crate::runtime::Runtime;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn runtime() -> Arc<Runtime> {
        let store = Store::open(Location::Memory, Arc::new(SystemClock)).unwrap();
        crate::schema::install(&store).unwrap();
        let sim = wisp_proc::sim::SimProc::new();
        Runtime::new(Repo::new(store), Arc::new(crate::host::Recorder::default()), Arc::new(sim), Arc::new(SystemClock))
    }

    fn start(hold: bool) -> StartArgs {
        let cwd = std::env::temp_dir().display().to_string();
        StartArgs { id: Some(SessionId::from(ID)), prompt: "fix the login".into(), cwd: Some(cwd), hold, ..StartArgs::default() }
    }

    /// The bug: Stop on a new task whose create hadn't saved it yet failed with "no task"; the turn then ran anyway.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stop_before_a_new_task_is_saved_holds_its_first_turn_instead_of_failing() {
        let rt = runtime();
        let made = rt.creating.begin(ID).unwrap();
        rt.stop(ID, false).await.unwrap();
        let c = rt.create(start(false)).await.unwrap();
        drop(made);
        assert_eq!(c.turn_id, None, "no turn started");
        let s = rt.get(ID).await.unwrap();
        assert_eq!((s.state, s.queue_held, s.queue.len()), (SessionState::Review, true, 1));
        assert_eq!(s.queue[0].text, "fix the login", "the prompt kept, held, to send again");
        assert_eq!(rt.turns(ID, None, None).await.unwrap().len(), 0, "no turn");
    }

    /// A Stop while the new task's worktree is made: the worktree coming back started the first turn anyway.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stop_while_the_worktree_is_made_keeps_the_first_turn_held() {
        let rt = runtime();
        let made = rt.creating.begin(ID).unwrap();
        rt.create(start(true)).await.unwrap();
        rt.stop(ID, false).await.unwrap();
        assert_eq!(rt.worktree_ready(ID, None, None).await.unwrap(), None, "nothing started");
        drop(made);
        let s = rt.get(ID).await.unwrap();
        assert_eq!((s.state, s.queue_held, s.queue.len()), (SessionState::Review, true, 1));
        assert_eq!(rt.turns(ID, None, None).await.unwrap().len(), 0, "no turn");
    }

    /// The bug: a new task read as finished (Needs review) while its worktree was made, and phones said it was done.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_task_waiting_for_its_worktree_is_working() {
        let rt = runtime();
        rt.create_for_worktree(start(false)).await.unwrap();
        let s = rt.get(ID).await.unwrap();
        assert_eq!((s.state, s.queue_held, s.queue.len()), (SessionState::Running, true, 1));
        assert!(rt.worktree_ready(ID, None, None).await.unwrap().is_some());
    }

    /// One created held (a workflow's breakpoint) waits for you, not for a worktree.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_task_created_held_is_not_working() {
        let rt = runtime();
        rt.create(start(true)).await.unwrap();
        assert_eq!(rt.get(ID).await.unwrap().state, SessionState::Review);
    }

    /// Stopped, or its prompt taken out, while its worktree was made: nothing starts, so it doesn't stay in Working.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_task_with_nothing_to_start_leaves_working() {
        for stop in [true, false] {
            let rt = runtime();
            let made = rt.creating.begin(ID).unwrap();
            rt.create_for_worktree(start(false)).await.unwrap();
            if stop {
                rt.stop(ID, false).await.unwrap();
                assert_eq!(rt.get(ID).await.unwrap().state, SessionState::Review, "at once");
            } else {
                let item = rt.get(ID).await.unwrap().queue[0].id.clone();
                rt.queue_cancel(ID, &item).await.unwrap();
            }
            assert_eq!(rt.worktree_ready(ID, None, None).await.unwrap(), None, "nothing started");
            assert_eq!(rt.get(ID).await.unwrap().state, SessionState::Review);
            drop(made);
        }
    }

    /// wisp stopped while the worktree was made: the next start leaves the prompt held, not a task working for good.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_restart_holds_a_task_whose_worktree_was_being_made() {
        let rt = runtime();
        rt.create_for_worktree(start(false)).await.unwrap();
        let sim = wisp_proc::sim::SimProc::new();
        let again = Runtime::new(
            Repo::new(rt.repo.store.clone()),
            Arc::new(crate::host::Recorder::default()),
            Arc::new(sim),
            Arc::new(SystemClock),
        );
        again.start().await.unwrap();
        let s = again.get(ID).await.unwrap();
        assert_eq!((s.state, s.queue_held, s.queue.len()), (SessionState::Review, true, 1));
    }

    /// Unstopped, the worktree coming back starts it as before.
    #[tokio::test(flavor = "multi_thread")]
    async fn without_a_stop_the_worktree_coming_back_starts_the_first_turn() {
        let rt = runtime();
        let made = rt.creating.begin(ID).unwrap();
        rt.create(start(true)).await.unwrap();
        assert!(rt.worktree_ready(ID, None, None).await.unwrap().is_some());
        drop(made);
    }

    /// A follow-up sent before the task is saved waits for it instead of failing with "no task"; one to a task held for
    /// its worktree waits until the worktree is made (its create's end), not to run in the main checkout before it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_follow_up_before_a_new_task_is_made_waits_for_it() {
        let rt = runtime();
        let made = rt.creating.begin(ID).unwrap();
        let r2 = rt.clone();
        let f = tokio::spawn(async move {
            r2.follow_up(FollowUpArgs { id: ID.into(), text: "and the signup".into(), ..FollowUpArgs::default() }).await
        });
        // time for it to fail, as it did: it waits instead
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!f.is_finished(), "it waits for the task");
        rt.create(start(true)).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!f.is_finished(), "and for its worktree");
        drop(made);
        assert!(f.await.unwrap().is_ok(), "it went once the task was made");
    }

    /// A follow-up to a task saved with its first turn starting goes at once.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_follow_up_to_a_new_task_whose_turn_started_goes_while_its_create_runs_on() {
        let rt = runtime();
        let made = rt.creating.begin(ID).unwrap();
        rt.create(start(false)).await.unwrap();
        let fu = rt.follow_up(FollowUpArgs { id: ID.into(), text: "and the signup".into(), ..FollowUpArgs::default() });
        assert!(tokio::time::timeout(std::time::Duration::from_secs(5), fu).await.is_ok(), "it didn't wait for the create's end");
        drop(made);
    }

    /// A task no create is making is still unknown.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stop_on_a_task_nobody_is_making_is_still_no_task() {
        let rt = runtime();
        assert!(matches!(rt.stop(ID, false).await, Err(RuntimeError::NoTask(_))));
    }
}
