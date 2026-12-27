//! Cloud (ADR-0296): a service the user picked hears them too, with their own key, beside the engine on this computer.
//! [`mix`] says whose words count, [`wire`] what each service speaks; this connects them.
//!
//! A connection opens with the first sound and closes after [`QUIET`] without any: these services bill the time it's open.

pub mod mix;
#[cfg(test)]
mod tests;
pub mod wire;

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::Instant;
use wisp_kernel::services::{NetRequest, NetService, Socket, SocketMsg};
use wisp_kernel::{Code, Ctx};

use crate::engine::Ev;
use mix::{Mix, Said};
use wire::{CHUNK, Got, Reader, Service, Why};

/// The setting that says which service.
pub const SETTING: &str = "voice.cloud";
/// The value of `voice.model` that means one of [`wire::SERVICES`].
pub const CLOUD: &str = "cloud";

/// How long a connection may take.
const DIAL_MS: u64 = 4_000;
/// How long the end of a dictation, and a turn on a call, wait for the service's last words.
const END_WAIT: Duration = Duration::from_millis(1_500);
const TURN_WAIT: Duration = Duration::from_millis(600);
/// A connection with no sound for this long closes (a muted call, one on hold).
const QUIET: Duration = Duration::from_secs(20);
/// How long after a lost connection another one is tried.
const AGAIN: Duration = Duration::from_secs(5);
/// The same, when the account has opened all it may in a minute.
const MINUTE: Duration = Duration::from_secs(60);

/// What the user's side sends.
pub enum In {
    Audio(Vec<u8>),
    /// a call asks whether the turn is over
    Judge,
    /// the dictation stopped
    End,
}

/// Where the service is and how it's let in.
pub struct Access {
    pub net: NetService,
    pub service: &'static Service,
    pub key: String,
    pub url: String,
}

/// Why the cloud isn't what hears the user.
pub fn trouble(s: &Service, why: &Why) -> String {
    match why {
        Why::Key => format!("{} didn't accept the key", s.name),
        Why::Money => format!("Your {} account is out of credit", s.name),
        Why::Often => format!("Your {} account allows no more connections this minute", s.name),
        Why::Lost => format!("{} didn't answer", s.name),
    }
}

/// Puts the cloud beside the engine: the engine's words come from `here`, the better ones go to `out`. `tell` hears why it
/// stopped, None once it works. It ends with the engine's stream.
pub fn beside(
    ctx: &Ctx,
    access: Access,
    call: bool,
    mut here: mpsc::Receiver<Ev>,
    out: mpsc::Sender<Ev>,
    tell: impl Fn(Option<Why>) + Send + Sync + 'static,
) -> mpsc::UnboundedSender<In> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (access, ctx2) = (Arc::new(access), ctx.clone());
    ctx.spawn(async move {
        let mut mix = Mix::default();
        let mut line: Option<Line> = None;
        let mut rest: Vec<u8> = Vec::new();
        let (mut until, mut heard, mut again) = (None::<Instant>, Instant::now(), Some(Instant::now()));
        let mut open = true;
        loop {
            let quiet = line.is_some().then(|| heard + QUIET);
            let evs = tokio::select! {
                // what the user's side asked first: the engine's answer to it waits for the cloud's
                biased;
                m = rx.recv(), if open => match m {
                    Some(In::Audio(pcm)) => {
                        heard = Instant::now();
                        if line.is_none() && again.is_some_and(|t| t <= heard) {
                            mix.dial();
                            line = Some(Line::open(&ctx2, access.clone()));
                        }
                        if let Some(l) = &line {
                            rest.extend_from_slice(&pcm);
                            let whole = rest.len() / CHUNK * CHUNK;
                            for c in rest.drain(..whole).collect::<Vec<_>>().chunks(CHUNK) {
                                l.send(access.service.audio(c));
                            }
                        }
                        Vec::new()
                    }
                    Some(m) => {
                        if let Some(l) = &line {
                            let end = matches!(m, In::End);
                            for x in access.service.finish(&std::mem::take(&mut rest), end) {
                                l.send(x);
                            }
                            mix.asked(end && access.service.says_done());
                        }
                        Vec::new()
                    }
                    None => {
                        open = false;
                        Vec::new()
                    }
                },
                ev = here.recv() => match ev {
                    Some(ev) => mix.here(ev),
                    None => return,
                },
                got = said(&mut line) => match got {
                    Got::Said(s) => {
                        if s == Said::Up {
                            tell(None);
                        }
                        mix.there_said(s)
                    }
                    Got::Stopped(why) => {
                        line = None;
                        again = match why {
                            Why::Lost => Some(Instant::now() + AGAIN),
                            Why::Often => Some(Instant::now() + MINUTE),
                            Why::Key | Why::Money => None,
                        };
                        rest.clear();
                        if !mix.over() {
                            tell(Some(why));
                        }
                        mix.there_said(Said::Gone)
                    }
                },
                () = at(until) => {
                    let (evs, there) = mix.late();
                    if !there && mix.linked() {
                        (line, again) = (None, Some(Instant::now() + AGAIN));
                        rest.clear();
                        tell(Some(Why::Lost));
                        mix.there_said(Said::Gone);
                    }
                    evs
                }
                () = at(quiet) => {
                    line = None;
                    rest.clear();
                    mix.there_said(Said::Gone)
                }
            };
            until = mix.holding().then(|| until.unwrap_or_else(|| Instant::now() + if call { TURN_WAIT } else { END_WAIT }));
            for ev in evs {
                let last = matches!(ev, Ev::Final(..) | Ev::Error(_));
                if out.send(ev).await.is_err() || last {
                    return;
                }
            }
        }
    });
    tx
}

async fn at(t: Option<Instant>) {
    match t {
        Some(t) => tokio::time::sleep_until(t).await,
        None => std::future::pending().await,
    }
}

async fn said(line: &mut Option<Line>) -> Got {
    match line {
        Some(l) => l.from.recv().await.unwrap_or(Got::Stopped(Why::Lost)),
        None => std::future::pending().await,
    }
}

/// One connection, in a task of its own: dropped, it closes.
struct Line {
    to: mpsc::UnboundedSender<SocketMsg>,
    from: mpsc::Receiver<Got>,
}

impl Line {
    fn send(&self, m: SocketMsg) {
        let _ = self.to.send(m);
    }

    fn open(ctx: &Ctx, access: Arc<Access>) -> Self {
        let (to, mut msgs) = mpsc::unbounded_channel();
        let (tell, from) = mpsc::channel(64);
        ctx.spawn(async move {
            let s = access.service;
            let req =
                NetRequest { url: access.url.clone(), headers: vec![s.header(&access.key)], timeout_ms: DIAL_MS, ..NetRequest::default() };
            let sock = tokio::select! {
                r = access.net.socket(req) => match r {
                    Ok(sock) => sock,
                    Err(e) => {
                        let _ = tell.send(Got::Stopped(if e.code == Code::Forbidden { Why::Key } else { Why::Lost })).await;
                        return;
                    }
                },
                () = tell.closed() => return,
            };
            let why = talk(s, &sock, &mut msgs, &tell).await;
            let _ = sock.send(SocketMsg::Close(1000, String::new())).await;
            if let Some(why) = why {
                let _ = tell.send(Got::Stopped(why)).await;
            }
        });
        Self { to, from }
    }
}

/// Both ways until it stops, and why; None when nobody listens any more.
async fn talk(s: &Service, sock: &Arc<dyn Socket>, msgs: &mut mpsc::UnboundedReceiver<SocketMsg>, tell: &mpsc::Sender<Got>) -> Option<Why> {
    let mut reader = Reader::default();
    loop {
        tokio::select! {
            m = msgs.recv() => match m {
                Some(m) => if sock.send(m).await.is_err() {
                    return Some(Why::Lost);
                },
                None => return None,
            },
            m = sock.recv() => match m {
                Some(SocketMsg::Text(t)) => match s.read(&mut reader, &t) {
                    Some(Got::Stopped(why)) => return Some(why),
                    Some(got) => if tell.send(got).await.is_err() {
                        return None;
                    },
                    None => {}
                },
                Some(SocketMsg::Binary(_)) => {}
                Some(SocketMsg::Close(code, why)) => return Some(Service::closed(code, &why)),
                None => return Some(Why::Lost),
            },
        }
    }
}
