//! A warm sandbox (ADR-0202, `sandbox.makeAhead`, off by default): while a task is typed in New task with Sandbox
//! picked, one sandbox is made, woken and seeded with the project ahead (`sandbox.warm`). The next launch from the
//! same folder to the same destination takes it, even while it's still coming up, and only brings its folder to what
//! Send carries (the head and what isn't committed: `SeedArgs::refresh`), so the task starts in seconds instead of
//! the ~25 s boot and the copy after it.
//!
//! One spare at a time for this wisp: a sandbox is one of the user's few. Asked again for the same folder and
//! destination, the spare is kept (and its wait starts again); for another, the old one goes and a new one is made.
//! One nobody took goes after [`KEEP_MS`] of no typing. Its owner is a launch's (`pending`), so one a stopped server
//! left behind goes with the sweep, as a launch's would.

use std::sync::{Mutex, PoisonError};

use tokio::sync::watch;
use wisp_kernel::{Call, Ctx};
use wisp_sandbox_core::Owner;
use wisp_sandbox_core::dest::Pick;

use crate::{calls, make};

/// How long a spare waits for its launch after the last key typed.
pub(crate) const KEEP_MS: u64 = 10 * 60_000;

/// What a spare is for: the folder that goes along ('' none) and where it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Key {
    pub cwd: String,
    pub at: Pick,
}

/// A sandbox made ahead, up and answering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Up {
    pub machine: String,
    pub sandbox: String,
    pub peer: String,
    /// the project's folder there when it was seeded ahead (a launch refreshes it), else none (it seeds as usual)
    pub seeded: Option<String>,
    /// how the project's `.wisp/sandbox.sh` went when the seed ahead ran it
    pub setup: Option<wisp_sandbox_api::SetupRun>,
}

/// Where a spare is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum State {
    /// being made, woken or seeded; the machine once the grid made it
    Coming(Option<(String, String)>),
    Up(Up),
    /// it couldn't be made (the grid full, no sign-in): a launch makes its own
    Failed,
}

struct Spare {
    id: u64,
    key: Key,
    /// the last time it was asked for (a key typed): its wait counts from here
    touched: i64,
    state: watch::Receiver<State>,
}

static SPARE: Mutex<Option<Spare>> = Mutex::new(None);
static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn slot() -> std::sync::MutexGuard<'static, Option<Spare>> {
    SPARE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The spare made for `key`, taken out: its state to wait on. None: there's none for it (one for another folder or
/// destination stays for its own launch).
pub(crate) fn take(key: &Key) -> Option<watch::Receiver<State>> {
    let mut s = slot();
    if s.as_ref().is_some_and(|sp| sp.key == *key && *sp.state.borrow() != State::Failed) { s.take().map(|sp| sp.state) } else { None }
}

/// The spare's state once it's no longer coming: up or failed. `seen`: told the machine as soon as the grid made it.
pub(crate) async fn settled(mut rx: watch::Receiver<State>, seen: &(dyn Fn(&str, &str) + Send + Sync)) -> State {
    let mut told = false;
    loop {
        let now = rx.borrow_and_update().clone();
        match &now {
            State::Coming(Some((m, sb))) if !told => {
                told = true;
                seen(m, sb);
            }
            State::Coming(_) => {}
            other => return other.clone(),
        }
        if rx.changed().await.is_err() {
            // the maker went without a last word: nothing to take
            return State::Failed;
        }
    }
}

/// `sandbox.warm`: the spare for `cwd` and `destination`, made if there's none for them. Answers at once.
pub(crate) async fn warm(ctx: &Ctx, call: &Call, a: &wisp_sandbox_api::WarmArgs) -> wisp_kernel::Result<wisp_sandbox_api::Empty> {
    let on = ctx.setting(wisp_sandbox_api::MAKE_AHEAD_SETTING).as_ref().and_then(serde_json::Value::as_bool) == Some(true);
    if !on {
        return Ok(wisp_sandbox_api::Empty {});
    }
    let at = make::pick(ctx, call, a.destination.as_deref()).await?;
    let key = Key { cwd: a.cwd.clone().unwrap_or_default(), at };
    let now = make::now(ctx);
    let (tx, rx) = watch::channel(State::Coming(None));
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let replaced = {
        let mut s = slot();
        if let Some(sp) = s.as_mut().filter(|sp| sp.key == key && *sp.state.borrow() != State::Failed) {
            // the same one asked again: it waits from now
            sp.touched = now;
            return Ok(wisp_sandbox_api::Empty {});
        }
        s.replace(Spare { id, key: key.clone(), touched: now, state: rx }).map(|old| old.state)
    };
    // the spare outlives this call (it answers now, and its request's call is cancelled then), as a launch does
    let (ctx2, call2) = (ctx.clone(), ctx.root_call());
    ctx.spawn(async move {
        // another folder or destination picked meanwhile: the spare it had goes (once it's made, if it's coming)
        if let Some(old) = replaced {
            let ctx3 = ctx2.clone();
            let call3 = call2.clone();
            ctx2.spawn(async move { drop_when_made(&ctx3, &call3, old).await });
        }
        make_spare(&ctx2, &call2, id, &key, &tx).await;
        keep(&ctx2, &call2, id).await;
    });
    Ok(wisp_sandbox_api::Empty {})
}

/// The spare made, woken and seeded, saying each state on `tx`; dropped at once if it was taken over meanwhile.
async fn make_spare(ctx: &Ctx, call: &Call, id: u64, key: &Key, tx: &watch::Sender<State>) {
    let made = async {
        // its machine's name until a launch takes it and names it after its task
        let name = format!("{} warm-{id:x}", if key.cwd.is_empty() { "scratch".to_owned() } else { wisp_sandbox_core::name_of(&key.cwd) });
        let (machine, sandbox) = make::new_box(ctx, call, &key.at, &name).await?;
        let _ = tx.send(State::Coming(Some((machine.clone(), sandbox.clone()))));
        let up = async {
            make::set_owner(ctx, call, &machine, &Owner::Pending { pending: make::now(ctx) }).await?;
            let peer = make::wait_up(ctx, call, &machine).await?;
            // the project in now, as a launch would carry it; a launch then only refreshes it
            let (seeded, setup) = if key.cwd.is_empty() {
                (None, None)
            } else {
                let (there, setup) = make::seed(ctx, call, &machine, Some(&key.cwd), false, None, false).await?;
                (Some(there), setup)
            };
            Ok::<_, wisp_kernel::WireError>(Up { machine: machine.clone(), sandbox: sandbox.clone(), peer, seeded, setup })
        };
        match up.await {
            Ok(u) => Ok(u),
            Err(e) => {
                make::drop_one(ctx, call, &machine, &sandbox).await;
                Err(e)
            }
        }
    }
    .await;
    match made {
        Ok(u) => {
            tracing::info!(machine = %u.machine, seeded = u.seeded.is_some(), "sandbox: a warm sandbox is ready");
            let (machine, sandbox) = (u.machine.clone(), u.sandbox.clone());
            // nobody waits on it any more (the launch that took it was cancelled before the grid made it): it goes
            if tx.send(State::Up(u)).is_err() {
                make::drop_one(ctx, call, &machine, &sandbox).await;
            }
        }
        Err(e) => {
            tracing::info!(error = %e.message, "sandbox: a warm sandbox couldn't be made");
            let _ = tx.send(State::Failed);
        }
    }
}

/// The spare waits [`KEEP_MS`] after the last time it was asked for; nobody took it by then: it goes.
async fn keep(ctx: &Ctx, call: &Call, id: u64) {
    let Ok(clock) = ctx.clock() else { return };
    loop {
        let touched = match slot().as_ref() {
            Some(sp) if sp.id == id => sp.touched,
            // taken by a launch, or replaced (the replacing one drops it)
            _ => return,
        };
        let left = touched + i64::try_from(KEEP_MS).unwrap_or(i64::MAX) - clock.now_ms();
        if left > 0 {
            clock.sleep(u64::try_from(left).unwrap_or(KEEP_MS)).await;
            continue;
        }
        let gone = {
            let mut s = slot();
            if s.as_ref().is_some_and(|sp| sp.id == id) { s.take() } else { None }
        };
        if let Some(sp) = gone {
            tracing::info!("sandbox: a warm sandbox nobody took goes");
            drop_when_made(ctx, call, sp.state).await;
        }
        return;
    }
}

/// A spare nobody will take: deleted once it's made (now, when it is).
async fn drop_when_made(ctx: &Ctx, call: &Call, rx: watch::Receiver<State>) {
    let made: Mutex<Option<(String, String)>> = Mutex::new(None);
    let state = settled(rx, &|m, sb| *made.lock().unwrap_or_else(PoisonError::into_inner) = Some((m.to_owned(), sb.to_owned()))).await;
    let what = match state {
        State::Up(u) => Some((u.machine, u.sandbox)),
        // a failed make dropped its own box
        _ => None,
    };
    if let Some((machine, sandbox)) = what {
        make::drop_one(ctx, call, &machine, &sandbox).await;
    }
}

/// A taken spare named after its task (`Sandbox <title>`), as a launch's own is: a name in use stays as it was.
pub(crate) async fn name_it(ctx: &Ctx, call: &Call, machine: &str, name: &str) {
    let set = wisp_machines_api::commands::AddArgs { name: Some(format!("Sandbox {name}")), ..Default::default() };
    let r =
        ctx.run::<wisp_machines_api::commands::Update>(call, wisp_machines_api::commands::UpdateArgs { id: machine.to_owned(), set }).await;
    calls::warn("naming a warm sandbox after its task", r);
}

/// Whether `id` was taken over or taken (tests).
#[cfg(test)]
pub(crate) fn is_current(id: u64) -> bool {
    slot().as_ref().is_some_and(|s| s.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(cwd: &str, at: Pick) -> Key {
        Key { cwd: cwd.into(), at }
    }

    fn up() -> State {
        State::Up(Up {
            machine: "m1".into(),
            sandbox: "s1".into(),
            peer: "m1".into(),
            seeded: Some("/home/wisp/code/web".into()),
            setup: None,
        })
    }

    fn put(id: u64, k: Key, st: State) -> watch::Sender<State> {
        let (tx, rx) = watch::channel(st);
        *slot() = Some(Spare { id, key: k, touched: 0, state: rx });
        tx
    }

    /// One test over the process-wide slot, in order (tests run in parallel otherwise).
    #[tokio::test]
    async fn a_launch_takes_only_the_spare_made_for_its_folder_and_destination() {
        // another folder, another destination: not taken, and it stays for its own launch
        let _tx = put(1, key("/u/web", Pick::Grid), up());
        assert!(take(&key("/u/api", Pick::Grid)).is_none());
        assert!(take(&key("/u/web", Pick::Dest("aws".into()))).is_none());
        assert!(is_current(1), "still there for its own launch");
        // its own: taken out, once
        let rx = take(&key("/u/web", Pick::Grid)).expect("taken");
        assert_eq!(settled(rx, &|_, _| {}).await, up());
        assert!(take(&key("/u/web", Pick::Grid)).is_none(), "taken once");
        assert!(!is_current(1));

        // a failed one is never taken: the launch makes its own
        let _tx = put(2, key("/u/web", Pick::Grid), State::Failed);
        assert!(take(&key("/u/web", Pick::Grid)).is_none());
        *slot() = None;

        // taken while it's still coming: the launch waits for it, told the machine as soon as the grid made it
        let tx = put(3, key("", Pick::Grid), State::Coming(None));
        let rx = take(&key("", Pick::Grid)).expect("taken while coming");
        let seen: std::sync::Arc<Mutex<Vec<String>>> = std::sync::Arc::default();
        let s2 = seen.clone();
        let waiting = tokio::spawn(async move { settled(rx, &move |m, _| s2.lock().unwrap().push(m.to_owned())).await });
        tx.send(State::Coming(Some(("m1".into(), "s1".into())))).unwrap();
        tokio::task::yield_now().await;
        tx.send(up()).unwrap();
        assert_eq!(waiting.await.unwrap(), up());
        assert_eq!(*seen.lock().unwrap(), ["m1"], "told the machine once, before it was up");

        // its maker gone without a word: failed, never a hang
        let (tx, rx) = watch::channel(State::Coming(None));
        drop(tx);
        assert_eq!(settled(rx, &|_, _| {}).await, State::Failed);
    }
}
