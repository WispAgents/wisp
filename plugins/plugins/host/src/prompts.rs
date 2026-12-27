//! What the plugins that are on tell agents, and do with a prompt of yours before it goes (ADR-0288).

use wisp_kernel::{Ctx, Failure, InterceptOpts, Manifest, Setup, Verdict};
use wisp_plugins_core::prompts::{self, Now};
use wisp_runtime_api::hooks::{BeforeCreate, BeforeFollowUp};
use wisp_runtime_api::model::Session;
use wisp_runtime_api::points::{PROMPT, PromptPart};

/// The plugins of yours that are on, by id: the same order every time.
fn on(ctx: &Ctx) -> Vec<Manifest> {
    let on: Vec<String> = ctx.plugins().unwrap_or_default().into_iter().filter(|p| p.state != "off" && !p.builtin).map(|p| p.id).collect();
    let mut all: Vec<Manifest> =
        ctx.manifests().into_iter().filter(|m| m.contributes.contains_key("prompts") && on.contains(&m.id)).collect();
    all.sort_by(|a, b| a.id.cmp(&b.id));
    all
}

#[derive(Debug)]
struct Tells {
    ctx: Ctx,
}

impl PromptPart for Tells {
    fn id(&self) -> &'static str {
        "wisp.plugins.tells"
    }
    fn part(&self, _s: &Session) -> String {
        on(&self.ctx).iter().filter_map(prompts::tells).collect::<Vec<_>>().join("\n\n")
    }
}

fn refused<C>(message: String) -> Verdict<C> {
    Verdict::Veto { code: "refused".into(), message, then: Vec::new() }
}

pub(crate) fn register(s: &mut Setup) {
    let tells: std::sync::Arc<dyn PromptPart> = std::sync::Arc::new(Tells { ctx: s.ctx() });
    s.contribute(&PROMPT, tells);
    // after wisp's own commands were read, and only what a person typed: an agent's or a schedule's words stay theirs
    let opts = || InterceptOpts { priority: 20, failure: Failure::Open, timeout_ms: 200 };
    s.intercept::<BeforeCreate, _, _>(opts(), |ctx, _call, mut a| async move {
        if a.parent_id.is_some() || a.by.is_some() {
            return Verdict::Continue;
        }
        match prompts::apply(&on(&ctx), &a.prompt) {
            Now::Same => Verdict::Continue,
            Now::Refused(why) => refused(why),
            Now::Words(w) => {
                a.prompt = w;
                Verdict::Modify { ctx: a }
            }
        }
    });
    s.intercept::<BeforeFollowUp, _, _>(opts(), |ctx, _call, mut a| async move {
        if a.by.is_some() {
            return Verdict::Continue;
        }
        match prompts::apply(&on(&ctx), &a.text) {
            Now::Same => Verdict::Continue,
            Now::Refused(why) => refused(why),
            Now::Words(w) => {
                a.text = w;
                Verdict::Modify { ctx: a }
            }
        }
    });
}
