//! All computers (the app's, `apps/web` `followMachines`): the TUI follows every linked machine's list and projects
//! besides this computer's, each on its own sync connection through this wisp (`--on`'s route), in its own task, so a
//! slow or asleep machine never holds up a key or the others. What comes is tagged with the machine it came from.

use std::collections::BTreeMap;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::attach::{Conn, Got};
use crate::client::{Client, Result};

/// Which of a machine's topics something came on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    List,
    Config,
}

/// What a machine's stream handed over: its first look, a change, or why it stopped (then it's said once, and that
/// machine's rows stay as they were).
pub struct Came {
    pub on: String,
    pub topic: Topic,
    pub got: Result<Vec<Got>>,
}

/// The machines followed: their clients (commands on their tasks go through them) and streams.
pub struct Followers {
    clients: BTreeMap<String, Client>,
    tasks: Vec<(String, JoinHandle<()>)>,
    tx: mpsc::Sender<Came>,
    pub rx: mpsc::Receiver<Came>,
}

impl Default for Followers {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel(64);
        Self { clients: BTreeMap::new(), tasks: Vec::new(), tx, rx }
    }
}

impl Followers {
    /// Follow `ids` (from `home`, this wisp): one gone from the list stops, a new one starts; the rest go on.
    pub fn set(&mut self, home: &Client, ids: &[String]) {
        self.tasks.retain(|(id, h)| {
            let keep = ids.contains(id);
            if !keep {
                h.abort();
            }
            keep
        });
        self.clients.retain(|id, _| ids.contains(id));
        for id in ids {
            if self.clients.contains_key(id) {
                continue;
            }
            let c = home.with_on(Some(id));
            for (topic, name) in [(Topic::List, wisp_runtime_api::TOPIC_LIST), (Topic::Config, "config")] {
                let h = tokio::spawn(follow(c.clone(), id.clone(), topic, name.to_owned(), self.tx.clone()));
                self.tasks.push((id.clone(), h));
            }
            self.clients.insert(id.clone(), c);
        }
    }

    /// Follow none (the TUI is on one machine again).
    pub fn stop(&mut self) {
        for (_, h) in self.tasks.drain(..) {
            h.abort();
        }
        self.clients.clear();
    }

    /// The client for machine `on`'s commands, once it's followed.
    pub fn client(&self, on: &str) -> Option<&Client> {
        self.clients.get(on)
    }
}

impl Drop for Followers {
    fn drop(&mut self) {
        self.stop();
    }
}

/// One topic of one machine, handed over as it comes, until it fails or no one listens.
async fn follow(c: Client, on: String, topic: Topic, name: String, tx: mpsc::Sender<Came>) {
    let mut conn = Conn::new(&c, &[name]);
    let mut got = conn.start().await;
    loop {
        let failed = got.is_err();
        if tx.send(Came { on: on.clone(), topic, got }).await.is_err() || failed {
            return;
        }
        got = conn.next().await;
    }
}
