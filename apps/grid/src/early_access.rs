//! The phone apps' early access (ADR-0169; the iPhone's, ADR-0174). Google Play's closed testing track takes its testers
//! from a Google Group, and
//! Play's API can't add one address to a track, so whoever asks (`POST /api/waitlist {kind: phone-app, platform:
//! android|both}`, from trywisp.dev or wisp's own Get the app) is added to that group through the Cloud Identity
//! Groups API, then emailed the track's opt-in link. The answer says `added` (with the link) or `requested` (the
//! group refused or was down: the sweep tries again, and the email follows).
//!
//! The iPhone's is a `TestFlight` public link (`earlyAccess.ios.testflightUrl`): anyone with it can install, so there's no
//! one to add, and whoever asks (`platform: ios|both`) is emailed it at once. Each phone has its own table (`app_access`,
//! `ios_access`), so an address that asked for one is still emailed the other's steps when it asks for that.
//!
//! One row per address and phone: pending → added → sent. An address is emailed once, ever, and the grid sends
//! at most `sendPerHour` of these mails an hour: anyone can type a stranger's address, and that must cost the stranger
//! one email at most. The answer is the same for a new address and one already in, so the list can't be probed.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use rusqlite::{OptionalExtension as _, params};
use serde::Serialize;
use serde_json::{Value, json};

use crate::clock::SharedClock;
use crate::config::{AccessMailConfig, AndroidAccessConfig, EarlyAccessConfig, Env, read_secret};

/// Which phone's early access: its table and its email.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phone {
    Android,
    Ios,
}

impl Phone {
    const fn table(self) -> &'static str {
        match self {
            Self::Android => "app_access",
            Self::Ios => "ios_access",
        }
    }

    /// The waitlist's `platform` that asks for this phone (or `both`).
    const fn platform(self) -> &'static str {
        match self {
            Self::Android => "android",
            Self::Ios => "ios",
        }
    }
}

/// A `TestFlight` public link: `https://testflight.apple.com/join/<code>`.
pub fn is_testflight_link(u: &str) -> bool {
    u.strip_prefix("https://testflight.apple.com/join/").is_some_and(|c| !c.is_empty() && c.chars().all(|c| c.is_ascii_alphanumeric()))
}
use crate::db::Db;
use crate::error::{GridError, Result};
use crate::google_sa::ServiceAccount;

const GROUPS_SCOPE: &str = "https://www.googleapis.com/auth/cloud-identity.groups";
/// a row stops being retried after this many failures (the operator sees it in `wisp-grid waitlist`)
const MAX_ATTEMPTS: i64 = 6;
const HOUR_MS: i64 = 3_600_000;

/// Where an address stands, as the answer says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// in the testers group: the link works for it now
    Added,
    /// kept; it's added (and emailed) when the group answers
    Requested,
}

/// The testers group.
#[async_trait]
pub trait Testers: Send + Sync {
    /// `email` in the group; already in it is fine.
    async fn add(&self, email: &str, now_ms: i64) -> std::result::Result<(), String>;
}

/// How the email leaves.
#[async_trait]
pub trait Mailer: Send + Sync {
    async fn send(&self, to: &str, subject: &str, text: &str, now_ms: i64) -> std::result::Result<(), String>;
}

pub struct EarlyAccess {
    /// whose early access this is: its table and its email
    pub phone: Phone,
    db: Arc<Db>,
    clock: SharedClock,
    /// the closed track's opt-in link
    pub link: String,
    /// `joinUrl`: the testers group people join themselves, before the opt-in link
    pub join: Option<String>,
    testers: Arc<dyn Testers>,
    mailer: Option<Arc<dyn Mailer>>,
    per_hour: i64,
    /// `byHand`: the operator adds each address in Play Console and says so (`mark_added`); requests just wait
    by_hand: bool,
    /// one address at a time through the steps, so two posts of one address add it once and email it once
    busy: tokio::sync::Mutex<()>,
}

impl std::fmt::Debug for EarlyAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EarlyAccess").field("mail", &self.mailer.is_some()).finish_non_exhaustive()
    }
}

/// The email: what to do with the link (after joining the group, when people join it themselves), and that it won't
/// come again.
pub fn email_text(email: &str, link: &str, join: Option<&str>) -> (String, String) {
    let steps = match join {
        Some(join) => format!(
            "1. Signed in to Google as {email}, join the testers group (one tap, \"Join group\"):\n   {join}\n\
             2. Then on your Android phone, signed in to Google Play as {email}, open:\n   {link}\n\
             3. Tap \"Become a tester\", then \"Download it on Google Play\".\n\n"
        ),
        None => format!(
            "1. On your Android phone, signed in to Google Play as {email}, open:\n   {link}\n\
             2. Tap \"Become a tester\", then \"Download it on Google Play\".\n\n"
        ),
    };
    (
        "Your wisp app for Android".to_owned(),
        format!(
            "You asked for the wisp app for Android: here it is.\n\n\
             {steps}\
             Google Play can take a few minutes to let you in.\n\n\
             If you didn't ask for this, ignore this email: you won't get another one.\n\n\
             wisp · https://trywisp.dev\n"
        ),
    )
}

/// The iPhone's email: `TestFlight`, then the public link. Any Apple Account works: the address only says where it goes.
pub fn ios_email_text(link: &str) -> (String, String) {
    (
        "Your wisp app for iPhone".to_owned(),
        format!(
            "You asked for the wisp app for iPhone: here it is.\n\n\
             1. On your iPhone or iPad, get Apple's TestFlight app from the App Store:\n   https://apps.apple.com/app/testflight/id899247664\n\
             2. Then open this link there:\n   {link}\n\
             3. Tap \"Accept\", then \"Install\".\n\n\
             TestFlight tells you when a new build is out.\n\n\
             If you didn't ask for this, ignore this email: you won't get another one.\n\n\
             wisp · https://trywisp.dev\n"
        ),
    )
}

impl EarlyAccess {
    pub fn new(
        db: Arc<Db>,
        clock: SharedClock,
        link: String,
        testers: Arc<dyn Testers>,
        mailer: Option<Arc<dyn Mailer>>,
        per_hour: i64,
    ) -> Self {
        Self {
            phone: Phone::Android,
            db,
            clock,
            link,
            join: None,
            testers,
            mailer,
            per_hour: per_hour.max(1),
            by_hand: false,
            busy: tokio::sync::Mutex::new(()),
        }
    }

    /// This early access is `phone`'s (its own table and email).
    #[must_use]
    pub fn for_phone(mut self, phone: Phone) -> Self {
        self.phone = phone;
        self
    }

    /// People join the testers group themselves at `join` (`joinUrl`): nothing to add, the email sends them there.
    #[must_use]
    pub fn joined_at(mut self, join: Option<String>) -> Self {
        self.join = join;
        self
    }

    /// The link an answer gives: the group to join first, when people join it themselves; else the opt-in link.
    pub fn first_link(&self) -> &str {
        self.join.as_deref().unwrap_or(&self.link)
    }

    /// Requests wait for the operator (`byHand`) instead of going into the group.
    #[must_use]
    pub fn by_hand(mut self, on: bool) -> Self {
        self.by_hand = on;
        self
    }

    /// grid.json's `earlyAccess`, its secrets read now. None without `android` (no early access to give); an error
    /// when it's there and can't work (no service account, an unknown mail provider).
    pub fn from_config(c: Option<&EarlyAccessConfig>, env: &Env, db: Arc<Db>, clock: SharedClock) -> Result<Option<Self>> {
        let Some(c) = c else { return Ok(None) };
        let Some(a) = c.android.as_ref() else { return Ok(None) };
        if !a.opt_in_url.starts_with("https://") || !a.group.contains('@') {
            return Err(GridError::Config("earlyAccess.android: needs optInUrl (https://…) and group (its address)".into()));
        }
        let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap_or_default();
        let join = a.join_url.clone().filter(|u| !u.trim().is_empty());
        if join.as_deref().is_some_and(|u| !u.starts_with("https://")) {
            return Err(GridError::Config("earlyAccess.android.joinUrl: needs https://…".into()));
        }
        // a group people join themselves has nothing to add them with
        let testers: Arc<dyn Testers> =
            if join.is_some() { Arc::new(SelfJoin) } else { Arc::new(CloudIdentity::from(a, env, http.clone())?) };
        let mailer = c.mail.as_ref().map(|m| mailer_of(m, env, http)).transpose()?;
        Ok(Some(
            Self::new(db, clock, a.opt_in_url.clone(), testers, mailer, c.send_per_hour.unwrap_or(30))
                .by_hand(a.by_hand == Some(true))
                .joined_at(join),
        ))
    }

    /// grid.json's `earlyAccess.ios` (ADR-0174): a `TestFlight` public link, emailed to whoever asks with the same mail as
    /// Android's. None without it; an error when the link isn't a `TestFlight` one.
    pub fn ios_from_config(c: Option<&EarlyAccessConfig>, env: &Env, db: Arc<Db>, clock: SharedClock) -> Result<Option<Self>> {
        let Some(c) = c else { return Ok(None) };
        let Some(i) = c.ios.as_ref() else { return Ok(None) };
        if !is_testflight_link(&i.testflight_url) {
            return Err(GridError::Config("earlyAccess.ios.testflightUrl: needs https://testflight.apple.com/join/<code>".into()));
        }
        let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap_or_default();
        let mailer = c.mail.as_ref().map(|m| mailer_of(m, env, http)).transpose()?;
        Ok(Some(
            Self::new(db, clock, i.testflight_url.clone(), Arc::new(SelfJoin), mailer, c.send_per_hour.unwrap_or(30)).for_phone(Phone::Ios),
        ))
    }

    /// `email` (already checked and lowercased by the waitlist) asked for this phone's app.
    pub async fn request(&self, email: &str) -> Access {
        let now = self.clock.now_ms();
        if let Err(e) = self.db.with(|c| {
            c.execute(&self.sql("INSERT OR IGNORE INTO {t} (email, state, created_at) VALUES (?1, 'pending', ?2)"), params![email, now])
        }) {
            tracing::warn!("grid: early access: not kept: {e}");
            return Access::Requested;
        }
        self.step(email).await
    }

    /// Takes `email` as far as it goes now: into the group, then the email.
    async fn step(&self, email: &str) -> Access {
        let _one = self.busy.lock().await;
        let state: Option<String> = self
            .db
            .with(|c| c.query_row(&self.sql("SELECT state FROM {t} WHERE email = ?1"), [email], |r| r.get(0)).optional())
            .ok()
            .flatten();
        let Some(mut state) = state else { return Access::Requested };
        // by hand, only the operator moves an address on (`mark_added`): until then no email and no link
        if state == "pending" && self.by_hand {
            return Access::Requested;
        }
        if state == "pending" {
            let now = self.clock.now_ms();
            match self.testers.add(email, now).await {
                Ok(()) => {
                    self.set(email, "UPDATE {t} SET state = 'added', added_at = ?2, last_error = NULL WHERE email = ?1", now);
                    state = "added".into();
                }
                Err(e) => {
                    tracing::warn!("grid: early access: the testers group refused an address: {e}");
                    self.failed(email, &e);
                    return Access::Requested;
                }
            }
        }
        if state == "added"
            && let Some(m) = &self.mailer
            && self.sent_last_hour() < self.per_hour
        {
            let now = self.clock.now_ms();
            let (subject, text) = match self.phone {
                Phone::Android => email_text(email, &self.link, self.join.as_deref()),
                Phone::Ios => ios_email_text(&self.link),
            };
            match m.send(email, &subject, &text, now).await {
                Ok(()) => self.set(email, "UPDATE {t} SET state = 'sent', sent_at = ?2, last_error = NULL WHERE email = ?1", now),
                Err(e) => {
                    tracing::warn!("grid: early access: the email didn't go: {e}");
                    self.failed(email, &e);
                }
            }
        }
        Access::Added
    }

    /// The operator added `email` to the track's testers by hand: from now on it's `added`, and the link goes out now
    /// (or with the sweep, past the hour's cap). Answers where it stands: `sent`, `added` (the email waits) or `pending`.
    /// An address emailed before isn't emailed again.
    pub async fn mark_added(&self, email: &str) -> Result<String> {
        let email = email.trim().to_lowercase();
        if !email.contains('@') || email.chars().any(char::is_whitespace) {
            return Err(GridError::Config(format!("{email:?} isn't an email address")));
        }
        let now = self.clock.now_ms();
        self.db.with(|c| {
            c.execute(
                &self.sql(
                    "INSERT INTO {t} (email, state, created_at, added_at) VALUES (?1, 'added', ?2, ?2)
                 ON CONFLICT(email) DO UPDATE SET state = 'added', added_at = ?2, attempts = 0, last_error = NULL
                 WHERE state = 'pending'",
                ),
                params![email, now],
            )
        })?;
        self.step(&email).await;
        self.db.with(|c| c.query_row(&self.sql("SELECT state FROM {t} WHERE email = ?1"), [&email], |r| r.get(0)))
    }

    fn set(&self, email: &str, sql: &str, now: i64) {
        if let Err(e) = self.db.with(|c| c.execute(&self.sql(sql), params![email, now])) {
            tracing::warn!("grid: early access: {e}");
        }
    }

    fn failed(&self, email: &str, why: &str) {
        let why: String = why.chars().take(300).collect();
        if let Err(e) = self
            .db
            .with(|c| c.execute(&self.sql("UPDATE {t} SET attempts = attempts + 1, last_error = ?2 WHERE email = ?1"), params![email, why]))
        {
            tracing::warn!("grid: early access: {e}");
        }
    }

    fn sent_last_hour(&self) -> i64 {
        let since = self.clock.now_ms() - HOUR_MS;
        self.db.with(|c| c.query_row(&self.sql("SELECT COUNT(*) FROM {t} WHERE sent_at > ?1"), [since], |r| r.get(0))).unwrap_or(i64::MAX)
    }

    /// Takes every address still on its way one step on (oldest first, a few at a time): those the group refused, and
    /// the added ones whose email didn't go or waited for the hour's cap. Ones that failed `MAX_ATTEMPTS` times stay.
    /// First it takes in this phone's waitlist addresses that have no row (ADR-0174), so they get the link too, within
    /// the cap.
    pub async fn sweep(&self) -> usize {
        // whoever joined the list before this grid gave early access (or while it was off), or whose request was cut off
        // between the list and here, is owed the link
        if let Err(e) = self.db.with(|c| {
            c.execute(
                &self.sql(
                    "INSERT OR IGNORE INTO {t} (email, state, created_at)
                     SELECT email, 'pending', created_at FROM app_waitlist WHERE kind = 'phone-app' AND platform IN (?1, 'both')",
                ),
                [self.phone.platform()],
            )
        }) {
            tracing::warn!("grid: {} early access: the waitlist wasn't read: {e}", self.phone.platform());
        }
        let mail = self.mailer.is_some();
        let due: Vec<String> = self
            .db
            .with(|c| {
                let mut s = c.prepare(&self.sql(
                    "SELECT email FROM {t} WHERE ((state = 'pending' AND NOT ?3) OR (state = 'added' AND ?1)) AND attempts < ?2
                     ORDER BY created_at LIMIT 20",
                ))?;
                s.query_map(params![mail, MAX_ATTEMPTS, self.by_hand], |r| r.get(0))?.collect()
            })
            .unwrap_or_default();
        for e in &due {
            self.step(e).await;
        }
        due.len()
    }

    /// The operator's view: (email, state, attempts, last error).
    pub fn rows(&self) -> Result<Vec<Row>> {
        rows_of(&self.db, self.phone)
    }

    /// `q` on this phone's table (`{t}`; a constant of ours, never input).
    fn sql(&self, q: &str) -> String {
        q.replace("{t}", self.phone.table())
    }
}

/// One `app_access` row: (email, state, attempts, last error).
pub type Row = (String, String, i64, Option<String>);

/// `app_access`'s rows (Android's), oldest first, for `wisp-grid waitlist`.
pub fn rows(db: &Db) -> Result<Vec<Row>> {
    rows_of(db, Phone::Android)
}

/// `phone`'s rows, oldest first.
pub fn rows_of(db: &Db, phone: Phone) -> Result<Vec<Row>> {
    db.with(|c| {
        let mut s = c.prepare(&format!("SELECT email, state, attempts, last_error FROM {} ORDER BY created_at", phone.table()))?;
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect()
    })
}

/// A Cloud Identity (or Workspace) group, through the Groups API as a service account the group made its manager.
struct CloudIdentity {
    sa: ServiceAccount,
    group: String,
    api: String,
    http: reqwest::Client,
    /// `groups/<id>`, looked up from the address once
    name: Mutex<Option<String>>,
}

impl CloudIdentity {
    fn from(a: &AndroidAccessConfig, env: &Env, http: reqwest::Client) -> Result<Self> {
        let file = a.service_account_file.as_deref().map(std::path::Path::new);
        let text = read_secret(None, file, Some(a.service_account_env.as_deref().unwrap_or("GRID_EARLY_ACCESS_SERVICE_ACCOUNT")), env)?;
        Ok(Self {
            sa: ServiceAccount::from_json(&text, GROUPS_SCOPE, "earlyAccess.android")?,
            group: a.group.clone(),
            api: a.api.clone().unwrap_or_else(|| "https://cloudidentity.googleapis.com".into()).trim_end_matches('/').to_owned(),
            http,
            name: Mutex::new(None),
        })
    }

    async fn name(&self, tok: &str) -> std::result::Result<String, String> {
        if let Some(n) = self.name.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone() {
            return Ok(n);
        }
        let mut url = url::Url::parse(&format!("{}/v1/groups:lookup", self.api)).map_err(|e| e.to_string())?;
        url.query_pairs_mut().append_pair("groupKey.id", &self.group);
        let r = self
            .http
            .get(url)
            .bearer_auth(tok)
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        let status = r.status().as_u16();
        let v: Value = r.json().await.unwrap_or(Value::Null);
        let Some(n) = v.get("name").and_then(Value::as_str).filter(|n| status == 200 && n.starts_with("groups/")) else {
            return Err(format!("looking up {} answered {status}: {}", self.group, google_message(&v)));
        };
        *self.name.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(n.to_owned());
        Ok(n.to_owned())
    }
}

/// Google's `{error: {message}}`, short.
fn google_message(v: &Value) -> String {
    v.pointer("/error/message").and_then(Value::as_str).unwrap_or("no message").chars().take(200).collect()
}

/// A group anyone can join (`joinUrl`): people add themselves, so there's nothing to do here.
struct SelfJoin;

#[async_trait]
impl Testers for SelfJoin {
    async fn add(&self, _email: &str, _now_ms: i64) -> std::result::Result<(), String> {
        Ok(())
    }
}

#[async_trait]
impl Testers for CloudIdentity {
    async fn add(&self, email: &str, now_ms: i64) -> std::result::Result<(), String> {
        let tok = self.sa.access(&self.http, now_ms).await?;
        let name = self.name(&tok).await?;
        let body = json!({ "preferredMemberKey": { "id": email }, "roles": [{ "name": "MEMBER" }] });
        let r = self
            .http
            .post(format!("{}/v1/{name}/memberships", self.api))
            .bearer_auth(tok)
            .json(&body)
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        let status = r.status().as_u16();
        // 409: already a member (an address asked twice, or the operator added it by hand)
        if r.status().is_success() || status == 409 {
            return Ok(());
        }
        let v: Value = r.json().await.unwrap_or(Value::Null);
        Err(format!("adding a member answered {status}: {}", google_message(&v)))
    }
}

fn mailer_of(m: &AccessMailConfig, env: &Env, http: reqwest::Client) -> Result<Arc<dyn Mailer>> {
    if m.from.is_empty() || m.from.contains(['\r', '\n']) {
        return Err(GridError::Config("earlyAccess.mail: needs from (an address the provider sends from)".into()));
    }
    let file = m.api_key_file.as_deref().map(std::path::Path::new);
    let key = read_secret(None, file, Some(m.api_key_env.as_deref().unwrap_or("GRID_EARLY_ACCESS_MAIL_KEY")), env)?;
    if key.is_empty() {
        return Err(GridError::Config("earlyAccess.mail: no key (GRID_EARLY_ACCESS_MAIL_KEY or apiKeyFile)".into()));
    }
    match m.provider.as_str() {
        "resend" => Ok(Arc::new(Resend {
            from: m.from.clone(),
            key,
            api: m.api.clone().unwrap_or_else(|| "https://api.resend.com".into()).trim_end_matches('/').to_owned(),
            http,
        })),
        "ses" => {
            let (Some(region), Some(key_id)) = (m.region.clone(), m.access_key_id.clone()) else {
                return Err(GridError::Config("earlyAccess.mail: ses needs region and accessKeyId".into()));
            };
            Ok(Arc::new(Ses { from: m.from.clone(), region, key_id, secret: key, endpoint: m.api.clone(), http }))
        }
        "mailgun" => {
            // the sending domain is the from address's (`wisp <hello@trywisp.dev>` → trywisp.dev)
            let domain = m.from.rsplit_once('@').map(|(_, d)| d.trim_end_matches('>').trim().to_owned()).unwrap_or_default();
            if domain.is_empty() {
                return Err(GridError::Config("earlyAccess.mail: mailgun needs from with an address on its domain".into()));
            }
            let api = m.api.clone().unwrap_or_else(|| "https://api.mailgun.net".into()).trim_end_matches('/').to_owned();
            Ok(Arc::new(Mailgun { from: m.from.clone(), key, url: format!("{api}/v3/{domain}/messages"), http }))
        }
        p => Err(GridError::Config(format!("earlyAccess.mail: no provider called {p} (resend, mailgun or ses)"))),
    }
}

struct Resend {
    from: String,
    key: String,
    api: String,
    http: reqwest::Client,
}

#[async_trait]
impl Mailer for Resend {
    async fn send(&self, to: &str, subject: &str, text: &str, _now_ms: i64) -> std::result::Result<(), String> {
        let body = json!({ "from": self.from, "to": [to], "subject": subject, "text": text });
        let r = self
            .http
            .post(format!("{}/emails", self.api))
            .bearer_auth(&self.key)
            .json(&body)
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if r.status().is_success() { Ok(()) } else { Err(format!("Resend answered {}", r.status().as_u16())) }
    }
}

/// Mailgun's messages API (`api.mailgun.net`, or `api.eu.mailgun.net` in `api` for an EU domain): a form, basic auth
/// `api:<key>`.
struct Mailgun {
    from: String,
    key: String,
    url: String,
    http: reqwest::Client,
}

#[async_trait]
impl Mailer for Mailgun {
    async fn send(&self, to: &str, subject: &str, text: &str, _now_ms: i64) -> std::result::Result<(), String> {
        let form = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs([("from", self.from.as_str()), ("to", to), ("subject", subject), ("text", text)])
            .finish();
        let r = self
            .http
            .post(&self.url)
            .basic_auth("api", Some(&self.key))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(form)
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if r.status().is_success() { Ok(()) } else { Err(format!("Mailgun answered {}", r.status().as_u16())) }
    }
}

struct Ses {
    from: String,
    region: String,
    key_id: String,
    secret: String,
    endpoint: Option<String>,
    http: reqwest::Client,
}

/// A plain-text message, every header line written here (`to` was checked as an address; the rest is ours).
fn raw_message(from: &str, to: &str, subject: &str, text: &str, now_ms: i64) -> String {
    use base64::Engine as _;
    let body = base64::engine::general_purpose::STANDARD.encode(text);
    let lines: Vec<&str> = body.as_bytes().chunks(76).filter_map(|c| std::str::from_utf8(c).ok()).collect();
    let domain = from.rsplit_once('@').map_or("wisp", |(_, d)| d.trim_end_matches('>'));
    [
        format!("From: {from}"),
        format!("To: {to}"),
        format!("Subject: {subject}"),
        format!("Date: {}", crate::mail::rfc5322(now_ms)),
        format!("Message-ID: <early-access.{now_ms}@{domain}>"),
        "MIME-Version: 1.0".into(),
        "Content-Type: text/plain; charset=utf-8".into(),
        "Content-Transfer-Encoding: base64".into(),
        "Auto-Submitted: auto-generated".into(),
        String::new(),
        lines.join("\r\n"),
    ]
    .join("\r\n")
}

#[async_trait]
impl Mailer for Ses {
    async fn send(&self, to: &str, subject: &str, text: &str, now_ms: i64) -> std::result::Result<(), String> {
        let raw = raw_message(&self.from, to, subject, text, now_ms);
        let creds = crate::mail::ses::Creds {
            region: &self.region,
            key_id: &self.key_id,
            secret: &self.secret,
            endpoint: self.endpoint.as_deref(),
        };
        let (url, body, headers) = crate::mail::ses::send_request(creds, &self.from, to, &raw, &crate::mail::service::stamp(now_ms));
        let mut req = self.http.post(url).body(body).timeout(std::time::Duration::from_secs(15));
        for (k, v) in headers {
            req = req.header(k, v);
        }
        let r = req.send().await.map_err(|e| e.without_url().to_string())?;
        if r.status().is_success() { Ok(()) } else { Err(format!("SES answered {}", r.status().as_u16())) }
    }
}

#[cfg(test)]
#[path = "early_access_tests.rs"]
mod tests;
