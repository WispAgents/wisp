//! `runtime.folders@1`: the processes in a folder about to be removed let go of it (`Runtime::let_go`).

use std::sync::Arc;

use wisp_kernel::{BoxFuture, Call, Result as WireResult, Setup};
use wisp_runtime_api::folders::{Folders, FoldersService};

use super::{Slot, rt};

struct InFolder(Slot);

impl Folders for InFolder {
    fn let_go(&self, call: &Call, path: &str) -> BoxFuture<'static, WireResult<()>> {
        let (slot, call, path) = (self.0.clone(), call.clone(), path.to_owned());
        Box::pin(async move {
            call.require("runtime:release")?;
            rt(&slot)?.let_go(&path).await;
            Ok(())
        })
    }
}

pub(crate) fn provide(s: &mut Setup, slot: &Slot) {
    s.provide::<FoldersService>(Arc::new(InFolder(slot.clone())) as Arc<dyn Folders>);
}
