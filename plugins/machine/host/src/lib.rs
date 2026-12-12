//! wisp.machine: This Mac. The plugin wires `this_mac` (sampling, the load guard, the routes of v1
//! routes/machine.js), `hold` (the before:run limit guard) and `watch` (GET /sessions/:id/watch) to the
//! kernel, the proc service and HTTP; and `pages` with `page_sockets` (a page on this computer's loopback, its websocket
//! included, for the wisp that keeps this computer: ADR-0212).

mod calls;
mod hold;
mod index;
mod kinds;
mod page_sockets;
mod pages;
mod procs;
mod rows;
mod stopping;
mod this_mac;
mod watch;

use wisp_kernel::{Manifest, Plugin, Result, Setup};

#[derive(Debug, Default)]
pub struct MachinePlugin;

impl Plugin for MachinePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        crate::kinds::register(s);
        this_mac::setup(s);
        hold::setup(s);
        watch::setup(s);
        pages::register(s);
        page_sockets::register(s);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid() {
        if let Err(e) = Manifest::parse(include_str!("../wisp-plugin.json")) {
            panic!("{}", e.message);
        }
        assert_eq!(MachinePlugin.manifest().id, "wisp.machine");
    }
}
