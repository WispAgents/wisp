//! Which host a pull request is on (ADR-0252): the `ship.forge@1` contribution that claims its link or its repo's
//! remote, else GitHub's CLI, which is what ship always asked. With no other forge switched on nothing is read to
//! decide it, so GitHub goes exactly as before.

use std::sync::Arc;

use wisp_kernel::Ctx;
use wisp_ship_api::{
    CheckItem, FORGE, FORGE_POINT, Forge, ForgeError, ForgeItem, MergeAsk, NewPr, OpenThread, PrAt, PrDetail, PrSummary, Remote,
};

use crate::error::{Result, ShipError};
use crate::gh::Gh;

/// The forges that are on, read at each use: a host switched on in Settings counts at once.
pub type More = Arc<dyn Fn() -> Vec<Arc<dyn Forge>> + Send + Sync>;

#[derive(Clone)]
pub struct Forges {
    pub gh: Gh,
    pub more: More,
}

impl From<ForgeError> for ShipError {
    fn from(e: ForgeError) -> Self {
        match e {
            ForgeError::Said(m) => Self::Gh(m),
            ForgeError::Blocked(m) => Self::Blocked(m),
        }
    }
}

impl std::fmt::Debug for Forges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Forges").field("gh", &self.gh).finish_non_exhaustive()
    }
}

/// The forge for one pull request, and how it's asked for.
pub struct Asked {
    forge: Arc<dyn Forge>,
    /// GitHub's CLI, the default
    pub gh: bool,
    pub at: PrAt,
}

impl std::fmt::Debug for Asked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Asked").field("who", &self.who()).field("at", &self.at).finish_non_exhaustive()
    }
}

impl Forges {
    fn default_for(&self, at: PrAt) -> Asked {
        Asked { forge: Arc::new(self.gh.clone()), gh: true, at }
    }

    /// The forge a pull request ship knows is on, by its link. `pr`: how gh is asked for it (its number in `dir`'s
    /// repo, or its link).
    pub fn of(&self, dir: &str, pr: &str, url: &str) -> Asked {
        let at = |pr: &str| PrAt { dir: dir.to_owned(), pr: pr.to_owned(), remote: None };
        match (self.more)().into_iter().find_map(|f| f.link(url).map(|l| (f, l))) {
            Some((forge, link)) => Asked { forge, gh: false, at: at(&link.url) },
            None => self.default_for(at(pr)),
        }
    }

    /// Whether a remote is worth reading: some other forge is on.
    pub fn any(&self) -> bool {
        !(self.more)().is_empty()
    }

    /// The forge `remote`'s repo is on, for `pr` in it. An ssh alias (`git@work:group/app.git`) is looked up first.
    pub async fn at_remote(&self, dir: &str, pr: &str, remote: Option<&str>) -> Asked {
        let more = (self.more)();
        let at = |remote| PrAt { dir: dir.to_owned(), pr: pr.to_owned(), remote };
        let Some(mut r) = remote.filter(|_| !more.is_empty()).and_then(Remote::parse) else { return self.default_for(at(None)) };
        if !r.host.contains('.')
            && let Some(host) = self.gh.ssh_host(&r.host).await
        {
            r.host = host;
        }
        match more.into_iter().find(|f| f.claims(&r)) {
            Some(forge) => Asked { forge, gh: false, at: at(Some(r)) },
            None => self.default_for(at(None)),
        }
    }

    /// The pull request links in a message, each once, at most `MAX_PER_MESSAGE`: GitHub's, then the other forges'.
    pub fn links(&self, text: &str) -> Vec<String> {
        let mut out = wisp_ship_core::links::pr_links(text);
        let more = (self.more)();
        if !more.is_empty() {
            for u in wisp_ship_core::links::urls(text) {
                if let Some(l) = more.iter().find_map(|f| f.link(u))
                    && !out.contains(&l.url)
                {
                    out.push(l.url);
                }
            }
            out.truncate(wisp_ship_core::links::MAX_PER_MESSAGE);
        }
        out
    }
}

impl Asked {
    /// Who couldn't, in an error: `gh`, or the host.
    pub fn who(&self) -> &str {
        self.forge.name()
    }

    /// The repo's name in a pull request's link, "" when the link isn't this host's.
    pub fn repo_of(&self, url: &str) -> String {
        if self.gh { wisp_ship_core::text::repo_of_url(url) } else { self.forge.link(url).map(|l| l.repo).unwrap_or_default() }
    }

    fn mark(&self, pr: &mut PrSummary, now: i64) {
        pr.checked_at = now;
        pr.forge = if self.gh { String::new() } else { self.forge.name().to_owned() };
    }

    pub async fn view(&self, now: i64) -> Result<PrSummary> {
        let mut pr = self.forge.view(&self.at).await?;
        self.mark(&mut pr, now);
        Ok(pr)
    }

    pub async fn detail(&self, now: i64) -> Result<PrDetail> {
        let mut d = self.forge.detail(&self.at).await?;
        self.mark(&mut d.pr, now);
        Ok(d)
    }

    pub async fn checks(&self) -> Result<Vec<CheckItem>> {
        Ok(self.forge.checks(&self.at).await?)
    }

    pub async fn threads(&self) -> Result<Vec<OpenThread>> {
        Ok(self.forge.threads(&self.at).await?)
    }

    pub async fn log(&self, url: &str) -> String {
        let log = self.forge.log(&self.at.dir, url).await.unwrap_or_else(|e| {
            tracing::warn!(error = %ShipError::from(e), "ship: a check's log");
            String::new()
        });
        // gh's lines start with two tabbed columns, which the log's readers take off: another host's have none
        if self.gh { log } else { log.replace('\t', "    ") }
    }

    pub async fn fails_on_base(&self, base: &str, check: &str) -> bool {
        self.forge.fails_on_base(&self.at, base, check).await.unwrap_or(false)
    }

    pub async fn is_mine(&self) -> bool {
        self.forge.is_mine(&self.at).await.unwrap_or(false)
    }

    pub async fn diff(&self) -> Result<String> {
        Ok(self.forge.diff(&self.at).await?)
    }

    pub async fn create(&self, new: &NewPr, now: i64) -> Result<PrSummary> {
        let mut pr = self.forge.create(new).await?;
        self.mark(&mut pr, now);
        Ok(pr)
    }

    pub async fn merge(&self, pr: &PrSummary, admin: bool) -> Result<()> {
        Ok(self.forge.merge(&self.at, &MergeAsk { pr: pr.clone(), admin }).await?)
    }
}

/// Every forge contributed: the built-in hosts' and those of the user's plugins that are on.
pub fn more(ctx: &Ctx) -> More {
    let ctx = ctx.clone();
    Arc::new(move || {
        let mut out = ctx.contributions(&FORGE);
        let manifests: Vec<_> = ctx.manifests().into_iter().filter(|m| m.contributes.contains_key(FORGE_POINT)).collect();
        if manifests.is_empty() {
            return out;
        }
        let on: Vec<String> =
            ctx.plugin_status().into_iter().filter(|p| !matches!(p.state.as_str(), "off" | "refused")).map(|p| p.id).collect();
        for m in manifests.iter().filter(|m| on.contains(&m.id)) {
            for item in m.contributions(FORGE_POINT).into_iter().filter_map(|v| serde_json::from_value::<ForgeItem>(v).ok()) {
                out.push(Arc::new(crate::forge_cmd::CommandForge::new(&ctx, item)) as Arc<dyn Forge>);
            }
        }
        out
    })
}
