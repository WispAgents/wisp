//! A forge from a user's plugin (ADR-0254): its manifest says which hosts it answers for, and one command of its own
//! answers what ship asks. An exec plugin fills the point this way, as it can't hand over a Rust trait.

use serde::de::DeserializeOwned;
use wisp_kernel::Ctx;
use wisp_ship_api::{
    CheckItem, Forge, ForgeAsk, ForgeError, ForgeFuture, ForgeItem, MergeAsk, NewPr, OpenThread, PrAt, PrDetail, PrLink, PrSummary, Remote,
};

pub struct CommandForge {
    ctx: Ctx,
    item: ForgeItem,
}

impl CommandForge {
    pub fn new(ctx: &Ctx, item: ForgeItem) -> Self {
        Self { ctx: ctx.clone(), item }
    }

    fn has(&self, host: &str) -> bool {
        self.item.hosts.iter().any(|h| h.eq_ignore_ascii_case(host))
    }

    fn ask<T: DeserializeOwned + Send + 'static>(&self, ask: ForgeAsk) -> ForgeFuture<'_, T> {
        Box::pin(async move {
            let said = |e: String| ForgeError::Said(format!("{}: {e}", self.item.name));
            let args = serde_json::to_value(ask).map_err(|e| said(e.to_string()))?;
            let out = self.ctx.run_json(&self.ctx.root_call(), &self.item.command, args).await.map_err(|e| {
                let blocked = e.details.as_ref().and_then(|d| d["reason"].as_str()) == Some(wisp_ship_api::MERGE_BLOCKED);
                if blocked { ForgeError::Blocked(e.message) } else { said(e.message) }
            })?;
            serde_json::from_value(out).map_err(|e| said(format!("its answer isn't what ship reads: {e}")))
        })
    }
}

/// `https://<host>/<repo path><link><n>…` (`link`: `/pulls/`) cut after the number: its host, the repo's path and the
/// cut link.
fn cut(url: &str, link: &str) -> Option<(String, String, String)> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    let (repo, tail) = path.split_once(link).filter(|_| link.len() > 2 && link.starts_with('/'))?;
    let n: String = tail.chars().take_while(char::is_ascii_digit).collect();
    if repo.is_empty() || n.is_empty() || n.starts_with('0') || tail[n.len()..].starts_with(|c: char| c.is_alphanumeric()) {
        return None;
    }
    Some((host.to_owned(), repo.to_owned(), format!("https://{host}/{repo}{link}{n}")))
}

impl Forge for CommandForge {
    fn name(&self) -> &str {
        &self.item.name
    }
    fn claims(&self, remote: &Remote) -> bool {
        self.has(&remote.host)
    }
    fn link(&self, url: &str) -> Option<PrLink> {
        let (_, repo, url) = cut(url, &self.item.link).filter(|(h, ..)| self.has(h))?;
        Some(PrLink { url, repo: repo.rsplit('/').next().unwrap_or_default().to_owned() })
    }
    fn view<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, PrSummary> {
        self.ask(ForgeAsk::View { at: at.clone() })
    }
    fn detail<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, PrDetail> {
        self.ask(ForgeAsk::Detail { at: at.clone() })
    }
    fn checks<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, Vec<CheckItem>> {
        self.ask(ForgeAsk::Checks { at: at.clone() })
    }
    fn log<'a>(&'a self, dir: &'a str, url: &'a str) -> ForgeFuture<'a, String> {
        self.ask(ForgeAsk::Log { dir: dir.into(), url: url.into() })
    }
    fn fails_on_base<'a>(&'a self, at: &'a PrAt, base: &'a str, check: &'a str) -> ForgeFuture<'a, bool> {
        self.ask(ForgeAsk::FailsOnBase { at: at.clone(), base: base.into(), check: check.into() })
    }
    fn threads<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, Vec<OpenThread>> {
        self.ask(ForgeAsk::Threads { at: at.clone() })
    }
    fn is_mine<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, bool> {
        self.ask(ForgeAsk::IsMine { at: at.clone() })
    }
    fn diff<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, String> {
        self.ask(ForgeAsk::Diff { at: at.clone() })
    }
    fn create<'a>(&'a self, new: &'a NewPr) -> ForgeFuture<'a, PrSummary> {
        self.ask(ForgeAsk::Create { new: new.clone() })
    }
    fn merge<'a>(&'a self, at: &'a PrAt, ask: &'a MergeAsk) -> ForgeFuture<'a, ()> {
        self.ask(ForgeAsk::Merge { at: at.clone(), ask: ask.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::cut;

    #[test]
    fn a_link_is_cut_after_its_number_and_anything_else_is_none() {
        let got = cut("https://git.acme.com/team/app/pulls/12/files#r1", "/pulls/");
        assert_eq!(got, Some(("git.acme.com".into(), "team/app".into(), "https://git.acme.com/team/app/pulls/12".into())));
        for bad in [
            "https://git.acme.com/team/app/pulls/",
            "https://git.acme.com/team/app/pulls/12x",
            "http://git.acme.com/a/b/pulls/1",
            "https://git.acme.com/pulls/1",
        ] {
            assert_eq!(cut(bad, "/pulls/"), None, "{bad}");
        }
        assert_eq!(cut("https://git.acme.com/team/app/pulls/12", ""), None, "an item with no link shape claims no link");
    }
}
