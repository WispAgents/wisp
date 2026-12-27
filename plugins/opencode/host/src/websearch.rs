//! Whether the user already said who searches the web in opencode 2, read where it keeps that (as recorded on
//! 2026-12-27, opencode 2.6.7): `websearch` in a config file (its global folder, `OPENCODE_CONFIG_DIR`, then the
//! project's folder and each one above it), else `websearch:provider` in its database's `kv`, where its own window
//! puts the answer. Read-only: wisp never writes either.

use std::path::{Path, PathBuf};

use rusqlite::OptionalExtension;
use wisp_opencode_core::{is_web_search_choice, sets_web_search};
use wisp_runtime_api::harness::{HarnessRun, HarnessSys};

const FILES: [&str; 2] = ["opencode.json", "opencode.jsonc"];
const VARS: [&str; 5] = ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "OPENCODE_CONFIG_DIR", "OPENCODE_DB"];

/// What decides where a run's opencode reads its config: its folder, and the variables wisp sets for it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Place {
    cwd: String,
    env: [Option<String>; 5],
}

impl Place {
    pub(crate) fn of(run: &HarnessRun) -> Self {
        let env = VARS.map(|k| run.env.get(k).cloned());
        Self { cwd: run.cwd.clone(), env }
    }

    fn config_files(&self, sys: &dyn HarnessSys) -> Vec<PathBuf> {
        let [home, config, _, dir, _] = self.resolved(sys);
        let home = PathBuf::from(home.unwrap_or_else(|| sys.home()));
        let global = config.map_or_else(|| home.join(".config"), PathBuf::from).join("opencode");
        let mut dirs = vec![global];
        dirs.extend(dir.map(PathBuf::from));
        for d in Path::new(&self.cwd).ancestors() {
            dirs.extend([d.to_path_buf(), d.join(".opencode")]);
        }
        dirs.iter().flat_map(|d| FILES.map(|f| d.join(f))).collect()
    }

    fn db(&self, sys: &dyn HarnessSys) -> PathBuf {
        let [home, _, data, _, db] = self.resolved(sys);
        let home = PathBuf::from(home.unwrap_or_else(|| sys.home()));
        let data = data.map_or_else(|| home.join(".local").join("share"), PathBuf::from).join("opencode");
        // an absolute OPENCODE_DB replaces the folder, a name is a file in it
        data.join(db.as_deref().unwrap_or("opencode.db"))
    }

    fn resolved(&self, sys: &dyn HarnessSys) -> [Option<String>; 5] {
        let mut out = self.env.clone();
        for (v, name) in out.iter_mut().zip(VARS) {
            *v = v.take().or_else(|| sys.env(name)).filter(|v| !v.is_empty());
        }
        out
    }

    pub(crate) async fn chosen(&self, sys: &dyn HarnessSys) -> bool {
        for f in self.config_files(sys) {
            if sys.read_file(&f.to_string_lossy()).await.is_some_and(|t| sets_web_search(&t)) {
                return true;
            }
        }
        let db = self.db(sys);
        tokio::task::spawn_blocking(move || stored(&db)).await.unwrap_or(false)
    }
}

/// opencode 1's database has no `kv`: nothing chosen.
fn stored(db: &PathBuf) -> bool {
    let row = crate::sessions::open(db).and_then(|c| {
        c.query_row("SELECT value FROM kv WHERE key = 'websearch:provider'", [], |r| r.get::<_, String>(0)).optional().ok()?
    });
    row.is_some_and(|v| is_web_search_choice(&v))
}
