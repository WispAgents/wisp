//! Notes that are spoken (ADR-0299). The app listens and says what it heard; here it's kept, and once it's over an
//! agent reads it: one short run that changes nothing. Nobody but the app that listens knows it still does, so a note
//! it stops telling about is ended here.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use wisp_kernel::{Ctx, Result, WireError};
use wisp_pad_api::{self as api, Ack, HearArgs, Heard, HeardArgs, Line, ListenArgs, Pick, Said, Stage};
use wisp_pad_core::{heard, words};
use wisp_store::{Query, Store, Writer};

use crate::{asks, db, now, store};

/// An app that listens says so every few seconds. This long without: it's gone.
const QUIET_MS: i64 = 120_000;
const LOOK_MS: u64 = 30_000;

/// When each note that listens was last told about.
pub type Ears = Arc<Mutex<HashMap<String, i64>>>;

fn lock(ears: &Ears) -> std::sync::MutexGuard<'_, HashMap<String, i64>> {
    ears.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn on(ctx: &Ctx) -> Result<()> {
    if ctx.setting(api::SETTING_LISTEN).and_then(|v| v.as_bool()) == Some(true) {
        return Ok(());
    }
    Err(WireError::invalid("Listening is off. Switch on \"Listen on the Pad\" in Settings."))
}

/// Notes that it was told about now, and watches it from the first time on.
fn told(ctx: &Ctx, st: &Store, ears: &Ears, id: &str) {
    if lock(ears).insert(id.to_owned(), now(ctx)).is_some() {
        return;
    }
    let (ctx2, st, ears, id) = (ctx.clone(), st.clone(), ears.clone(), id.to_owned());
    ctx.spawn(async move {
        let Ok(clock) = ctx2.clock() else { return };
        loop {
            clock.sleep(LOOK_MS).await;
            let Some(last) = lock(&ears).get(&id).copied() else { return };
            if clock.now_ms() - last < QUIET_MS {
                continue;
            }
            lock(&ears).remove(&id);
            if let Err(e) = over(&ctx2, &st, &ears, HeardArgs { id: id.clone(), pick: Pick::default() }).await {
                tracing::debug!(error = %e.message, line = %id, "pad: a note nobody tells about wasn't ended");
            }
            return;
        }
    });
}

pub async fn listen(ctx: &Ctx, st: &Store, ears: &Ears, a: ListenArgs) -> Result<Line> {
    on(ctx)?;
    let l = Line {
        id: a.id.clone(),
        project: a.project,
        text: heard::name(a.hears).0.into(),
        heard: Some(Heard { hears: a.hears, ..Heard::default() }),
        at: now(ctx),
        ..Line::default()
    };
    if l.id.is_empty() {
        return Err(WireError::invalid("Say the new line's id."));
    }
    if let Some(why) = crate::wrong(&l) {
        return Err(WireError::invalid(why));
    }
    let made = st
        .write(move |w| {
            let all = store::in_write(w, &Query::new().eq("project", l.project.as_str()))?;
            if store::get(w, &l.id)?.is_some() || all.len() >= api::LINES_MAX {
                return Ok(None);
            }
            // on top, where it's seen: a call has no place among what you wrote before it
            let first = all.iter().map(|x| x.ord).fold(f64::INFINITY, f64::min);
            let l = Line { ord: if first.is_finite() { first - 1024.0 } else { 1024.0 }, ..l };
            store::put(w, &l)?;
            Ok(Some(l))
        })
        .await
        .map_err(|e| db(&e))?;
    let made = made.ok_or_else(|| WireError::invalid(format!("A project's Pad holds {} lines.", api::LINES_MAX)))?;
    told(ctx, st, ears, &made.id);
    Ok(made)
}

pub async fn hear(ctx: &Ctx, st: &Store, ears: &Ears, a: HearArgs) -> Result<Ack> {
    if a.said.len() > api::HEAR_MAX || a.ms > api::LISTEN_MAX_MS {
        return Err(WireError::invalid("A note listens for at most 12 hours."));
    }
    let said: Vec<Said> = a
        .said
        .into_iter()
        .map(|s| Said { at: s.at.max(0), to: s.to.max(s.at), text: s.text.trim().chars().take(api::SAID_TEXT_MAX).collect(), ..s })
        .filter(|s| !s.text.is_empty())
        .collect();
    let (id, ms) = (a.id.clone(), a.ms);
    let there = st
        .write(move |w| {
            let Some(mut l) = store::get(w, &id)? else { return Ok(false) };
            let Some(h) = &mut l.heard else { return Ok(false) };
            // it was given up on and still listens: it goes on
            h.stage = Stage::Listening;
            h.ms = h.ms.max(ms);
            store::put(w, &l)?;
            store::said_more(w, &id, &said)?;
            Ok(true)
        })
        .await
        .map_err(|e| db(&e))?;
    if !there {
        lock(ears).remove(&a.id);
        return Err(WireError::not_found("That note is gone."));
    }
    told(ctx, st, ears, &a.id);
    Ok(Ack { ok: true })
}

/// What ending it came to.
enum End {
    Gone,
    Nothing,
    Reads,
    Read(String),
}

fn end(w: &mut Writer<'_>, id: &str) -> wisp_store::Result<End> {
    let Some(mut l) = store::get(w, id)? else { return Ok(End::Gone) };
    let Some(h) = &mut l.heard else { return Ok(End::Gone) };
    if h.stage == Stage::Reading {
        return Ok(End::Reads);
    }
    let was = store::said_in(w, id)?;
    let said = heard::clean(was.clone());
    if said.is_empty() {
        store::said_none(w, id)?;
        w.del(api::KIND, id.to_owned())?;
        return Ok(End::Nothing);
    }
    if said != was {
        store::said_none(w, id)?;
        store::said_more(w, id, &said)?;
    }
    h.stage = Stage::Reading;
    h.why.clear();
    let project = l.project.clone();
    store::put(w, &l)?;
    Ok(End::Read(project))
}

/// It's over: an agent reads it. Again for one it couldn't read, or that you want read anew.
pub async fn over(ctx: &Ctx, st: &Store, ears: &Ears, a: HeardArgs) -> Result<Ack> {
    lock(ears).remove(&a.id);
    let id = a.id.clone();
    match st.write(move |w| end(w, &id)).await.map_err(|e| db(&e))? {
        End::Gone => Err(WireError::not_found("That note is gone.")),
        End::Nothing => Ok(Ack { ok: false }),
        End::Reads => Ok(Ack { ok: true }),
        End::Read(project) => {
            let (ctx2, st) = (ctx.clone(), st.clone());
            ctx.spawn(async move {
                let read = read(&ctx2, &st, &a.id, project, &a.pick).await;
                if let Err(e) = kept(&st, a.id, read).await {
                    tracing::warn!(error = %e.message, "pad: what an agent read wasn't kept");
                }
            });
            Ok(Ack { ok: true })
        }
    }
}

async fn read(ctx: &Ctx, st: &Store, id: &str, project: String, pick: &Pick) -> Result<(String, Heard)> {
    let (l, said) = note(st, id).await?;
    let was = l.heard.unwrap_or_default();
    let mut so_far = None;
    for (from, part) in heard::parts(&said) {
        let q = heard::reading(was.hears, from, part, so_far.as_ref());
        let r = asks::quick(ctx, &ctx.root_call(), project.clone(), q, true, pick.clone(), None).await?;
        so_far = Some(r.json.ok_or_else(|| WireError::conflict("The agent didn't answer in the shape it was asked for."))?);
    }
    heard::read(so_far.as_ref(), &was, &said).ok_or_else(|| WireError::conflict("The agent didn't say what it was about."))
}

async fn kept(st: &Store, id: String, read: Result<(String, Heard)>) -> Result<()> {
    st.write(move |w| {
        let Some(mut l) = store::get(w, &id)? else { return Ok(()) };
        let Some(h) = l.heard.as_mut().filter(|h| h.stage == Stage::Reading) else { return Ok(()) };
        match read {
            Ok((title, new)) => {
                *h = new;
                // a name you gave it stays
                if l.text.trim() == heard::name(h.hears).0 {
                    l.text = title;
                }
            }
            Err(e) => (h.stage, h.why) = (Stage::Unread, e.message),
        }
        store::put(w, &l)
    })
    .await
    .map_err(|e| db(&e))
}

/// A note and what was said in it.
pub async fn note(st: &Store, id: &str) -> Result<(Line, Vec<Said>)> {
    let id = id.to_owned();
    let got = st.read_async(move |r| store::note(r, &id)).await.map_err(|e| db(&e))?;
    got.filter(|x| x.0.heard.is_some()).ok_or_else(|| WireError::not_found("There's no such note on the Pad."))
}

/// The note with its words, to go along with a task or a question.
pub async fn along(st: &Store, id: &str) -> Result<String> {
    let (l, said) = note(st, id).await?;
    Ok(heard::along(&l.text, &l.heard.unwrap_or_default(), &said))
}

/// The wisp started: what was being read is to read again, and what listened may still.
pub async fn resume(ctx: &Ctx, st: &Store, ears: &Ears) -> Result<()> {
    let listening = st
        .write(|w| {
            let mut out = Vec::new();
            for mut l in store::in_write(w, &Query::new())? {
                match l.heard.as_mut().map(|h| (h.stage, h)) {
                    Some((Stage::Listening, _)) => out.push(l.id),
                    Some((Stage::Reading, h)) => {
                        stopped(h);
                        store::put(w, &l)?;
                    }
                    _ => {}
                }
            }
            Ok(out)
        })
        .await
        .map_err(|e| db(&e))?;
    for id in listening {
        told(ctx, st, ears, &id);
    }
    Ok(())
}

/// Nobody reads it anymore.
pub fn stopped(h: &mut Heard) {
    if matches!(h.stage, Stage::Listening | Stage::Reading) {
        (h.stage, h.why) = (Stage::Unread, "It was stopped before it was read.".into());
    }
}

/// A line that was spoken, as a client may write it: its words are the wisp's, and it always has a name.
pub fn written(l: &mut Line, own: Option<&Heard>) {
    l.heard = own.map(|own| heard::merged(own, l.heard.as_ref()));
    if let Some(h) = l.heard.as_ref().filter(|_| words::bare(&l.text).is_empty()) {
        l.text = heard::name(h.hears).0.into();
    }
}
