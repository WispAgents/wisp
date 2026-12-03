//! The processes a Stop just signalled. SIGTERM gives a process up to `KILL_MS` before SIGKILL, so a sample in that
//! window still sees it: left in, Left behind showed a row that had just gone, then took it away again (Stop all
//! "acting weird"). A stopped pid stays out of the leftovers and their groups until the kill is due plus a tick; one
//! still alive after that shows again, as it should.

use std::collections::HashMap;

use wisp_machine_api::this_mac::{Leftover, LeftoverGroup, MachineView};
use wisp_machine_core::this_mac::{KILL_MS, TICK_MS};

/// pid → until when it stays hidden (ms)
#[derive(Debug, Default)]
pub struct Stopping(HashMap<u32, i64>);

impl Stopping {
    /// `pid` was signalled at `now`.
    pub fn add(&mut self, pid: u32, now: i64) {
        self.0.insert(pid, now + KILL_MS + TICK_MS);
    }

    /// Drops what is due, then takes the rest out of a sample's leftovers and groups.
    pub fn hide(&mut self, leftovers: &mut Vec<Leftover>, groups: &mut Vec<LeftoverGroup>, now: i64) {
        self.0.retain(|_, until| *until > now);
        if !self.0.is_empty() {
            forget(leftovers, groups, |pid| self.0.contains_key(&pid));
        }
    }
}

/// Takes `gone` pids out of the leftovers and their groups, and a group left with none.
pub fn forget(leftovers: &mut Vec<Leftover>, groups: &mut Vec<LeftoverGroup>, gone: impl Fn(u32) -> bool) {
    leftovers.retain(|l| !gone(l.pid));
    for g in groups.iter_mut() {
        let before = g.pids.len();
        g.pids.retain(|p| !gone(*p));
        if g.pids.len() != before {
            g.count = u32::try_from(g.pids.len()).unwrap_or(u32::MAX);
            g.rss = leftovers.iter().filter(|l| g.pids.contains(&l.pid)).map(|l| l.rss).sum();
        }
    }
    groups.retain(|g| !g.pids.is_empty());
}

/// The same on a whole view (the one the last sample made, republished at once after a Stop).
pub fn forget_in(v: &mut MachineView, gone: impl Fn(u32) -> bool) {
    forget(&mut v.leftovers, &mut v.leftover_groups, gone);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(pid: u32, rss: u64) -> Leftover {
        Leftover { pid, command: "node dev.js".into(), rss, cpu: 0.0, task: None, since: 0 }
    }

    fn group(pids: &[u32]) -> LeftoverGroup {
        LeftoverGroup {
            id: "g".into(),
            command: "node dev.js".into(),
            task: None,
            count: u32::try_from(pids.len()).unwrap(),
            rss: 30,
            cpu: 0.0,
            pids: pids.to_vec(),
            commands: Vec::new(),
            since: 0,
        }
    }

    /// Stop all on three: a sample inside SIGTERM's grace still sees them, and none comes back; once the kill is due
    /// plus a tick, one still alive shows again.
    #[test]
    fn stopped_pids_stay_hidden_through_the_kill_window_then_show_if_alive() {
        let mut s = Stopping::default();
        for pid in [10, 11, 12] {
            s.add(pid, 1_000);
        }
        let (mut l, mut g) = (vec![left(10, 10), left(11, 10), left(12, 10), left(13, 7)], vec![group(&[10, 11, 12]), group(&[12, 13])]);
        s.hide(&mut l, &mut g, 1_000 + KILL_MS);
        assert_eq!(l.iter().map(|x| x.pid).collect::<Vec<_>>(), vec![13]);
        assert_eq!(g.len(), 1, "the group all of whose pids stopped goes");
        assert_eq!((g[0].pids.clone(), g[0].count, g[0].rss), (vec![13], 1, 7));
        let (mut l, mut g) = (vec![left(12, 10)], vec![group(&[12])]);
        s.hide(&mut l, &mut g, 1_000 + KILL_MS + TICK_MS);
        assert_eq!((l.len(), g.len()), (1, 1), "still alive past the kill: it shows again");
    }
}
