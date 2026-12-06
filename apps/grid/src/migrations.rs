//! grid.db's migrations, in order. Forward only: a migration is never edited once released, and a
//! new one is appended. Each runs in its own transaction (`db.rs`). The index + 1 is the schema version
//! kept in `meta('schema')`, so the order is the contract with every grid.db already out there: these
//! are v1's `grid/db.js` migrations, byte for byte, so a live grid.db opens as it was.

pub const MIGRATIONS: &[&str] = &[
    r"CREATE TABLE users (
     id TEXT PRIMARY KEY, handle TEXT UNIQUE NOT NULL, email TEXT, name TEXT, avatar TEXT,
     created_at INTEGER NOT NULL, disabled INTEGER NOT NULL DEFAULT 0);
   CREATE TABLE identities (
     provider TEXT NOT NULL, subject TEXT NOT NULL, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
     email TEXT, login TEXT, created_at INTEGER NOT NULL, PRIMARY KEY (provider, subject));
   CREATE INDEX identities_user ON identities(user_id);
   CREATE TABLE sessions (
     id_hash TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, scope TEXT NOT NULL,
     created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL, last_seen_at INTEGER NOT NULL, ua TEXT);
   CREATE TABLE devices (
     id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, name TEXT NOT NULL,
     token_hash TEXT UNIQUE NOT NULL, created_at INTEGER NOT NULL, last_seen_at INTEGER, revoked_at INTEGER);
   CREATE TABLE device_codes (
     code_hash TEXT PRIMARY KEY, user_code TEXT UNIQUE NOT NULL, name TEXT NOT NULL, user_id TEXT,
     created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL, approved_at INTEGER, denied_at INTEGER,
     consumed_at INTEGER, last_poll_at INTEGER);
   CREATE TABLE tickets (hash TEXT PRIMARY KEY, user_id TEXT NOT NULL, expires_at INTEGER NOT NULL, used_at INTEGER);
   CREATE TABLE instances (
     user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, state TEXT NOT NULL, host TEXT,
     created_at INTEGER NOT NULL, started_at INTEGER, stopped_at INTEGER, last_active_at INTEGER,
     next_wake_at INTEGER, stop_reason TEXT);
   CREATE TABLE keys (user_id TEXT PRIMARY KEY, kid TEXT NOT NULL, wrapped TEXT NOT NULL);
   CREATE TABLE user_secrets (user_id TEXT NOT NULL, purpose TEXT NOT NULL, sealed TEXT NOT NULL, PRIMARY KEY (user_id, purpose));
   CREATE TABLE audit (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id TEXT, action TEXT NOT NULL, meta TEXT, at INTEGER NOT NULL);",
    // Computers added to the grid (wisp on a desktop: Machines → This computer), one per device,
    // reached at <label>.<domain> through the tunnel the computer holds open (grid/tunnels.js).
    r"CREATE TABLE computers (
     id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
     device_id TEXT UNIQUE NOT NULL REFERENCES devices(id) ON DELETE CASCADE, name TEXT NOT NULL,
     label TEXT UNIQUE NOT NULL, created_at INTEGER NOT NULL, last_seen_at INTEGER);
   CREATE INDEX computers_user ON computers(user_id);",
    // People waiting for a seat (the site's form, or a sign-in the full grid turned away): the
    // oldest get the next seats, held for them a while. How busy the host was, every few minutes,
    // which is what opens seats with auth.maxUsers "auto". And what more people with a seat want
    // (another machine, a bigger one, a GPU), from their account page.
    r"CREATE TABLE waitlist (
     email TEXT PRIMARY KEY, source TEXT NOT NULL, created_at INTEGER NOT NULL, invited_at INTEGER,
     joined_at INTEGER, user_id TEXT);
   CREATE TABLE load_samples (at INTEGER PRIMARY KEY, running INTEGER NOT NULL, capacity INTEGER NOT NULL, waits INTEGER NOT NULL);
   CREATE TABLE machine_wishes (
     user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, wants TEXT NOT NULL, note TEXT,
     created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);",
    // Apps people published from My Stuff (grid/sites.js), open to anyone at <label>.<domain>. key:
    // the item in their My Stuff, so publishing it again updates the same link. db: null, or its
    // database's seed file ('' for none) when its wisp-app.json asks for one (server/app-db.js).
    r"CREATE TABLE sites (
     id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, key TEXT NOT NULL,
     label TEXT UNIQUE NOT NULL, title TEXT NOT NULL, entry TEXT NOT NULL, files INTEGER NOT NULL,
     size INTEGER NOT NULL, db TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, UNIQUE (user_id, key));",
    // Tasks people shared from their wisp (grid/shares.js), at <publicUrl>/s/<id>. key: the task on
    // their wisp, so sharing it again updates the same link. pass: the passkey's scrypt hash, or null.
    r"CREATE TABLE shares (
     id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, key TEXT NOT NULL,
     title TEXT NOT NULL, pass TEXT, size INTEGER NOT NULL, meta TEXT NOT NULL,
     created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, UNIQUE (user_id, key));",
    // Sandboxes (grid/sandboxes.js): a box of its own for one task (/sandbox in wisp), at
    // <label>.<domain> (label "sb-<id>--<handle>"). Its home is its own; it goes when its task does.
    r"CREATE TABLE sandboxes (
     id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
     label TEXT UNIQUE NOT NULL, name TEXT NOT NULL, created_at INTEGER NOT NULL);
   CREATE INDEX sandboxes_user ON sandboxes(user_id);",
    // API keys (grid/accounts.js): a script's way in to its user's own wisp, and nowhere else. hint:
    // the key's last 4 characters, so a person can tell keys apart; the key itself is never kept.
    r"CREATE TABLE api_keys (
     id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, name TEXT NOT NULL,
     token_hash TEXT UNIQUE NOT NULL, hint TEXT NOT NULL, created_at INTEGER NOT NULL, last_used_at INTEGER, revoked_at INTEGER);
   CREATE INDEX api_keys_user ON api_keys(user_id);",
    // What a ticket is good for. 'preview:<label>': that one box's or computer's preview addresses (a
    // preview link, which anything on a box can ask for, must never become a session anywhere else).
    // NULL: the user's own addresses, never a preview's.
    r"ALTER TABLE tickets ADD COLUMN scope TEXT;",
    // Channels on a box (grid/inbox.js): one unguessable URL per user and channel, and what came to it
    // while the box slept. The token itself is sealed in user_secrets; dropped: lost messages the box
    // hasn't been told about. event_key stops a sender's retry; a delivered row keeps only that, until
    // its hour is up.
    r"CREATE TABLE channel_urls (
     user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, channel TEXT NOT NULL,
     token_hash TEXT UNIQUE NOT NULL, created_at INTEGER NOT NULL, dropped INTEGER NOT NULL DEFAULT 0,
     PRIMARY KEY (user_id, channel));
   CREATE TABLE channel_inbox (
     id INTEGER PRIMARY KEY AUTOINCREMENT, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
     channel TEXT NOT NULL, event_key TEXT NOT NULL, headers TEXT NOT NULL, body BLOB NOT NULL,
     size INTEGER NOT NULL, at INTEGER NOT NULL, tries INTEGER NOT NULL DEFAULT 0,
     next_at INTEGER NOT NULL DEFAULT 0, done_at INTEGER, UNIQUE (user_id, event_key));
   CREATE INDEX channel_inbox_held ON channel_inbox(user_id, done_at, id);",
    // Mail (grid/mail.js): a message a box accepted, which is all it may answer, and the replies of the
    // last hour, which is how many it may. The address and ids stay in the clear: the grid has to use them.
    r"CREATE TABLE mail_threads (
     user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, message_id TEXT NOT NULL,
     to_addr TEXT NOT NULL, refs TEXT NOT NULL, at INTEGER NOT NULL,
     PRIMARY KEY (user_id, message_id));
   CREATE TABLE mail_sent (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, at INTEGER NOT NULL);
   CREATE INDEX mail_sent_user ON mail_sent(user_id, at);",
    // `on laptop` (grid/route.js). channel_routes: a bot's webhook URL, by its token's hash; the token,
    // the bot's and the webhook's secret are sealed in user_secrets. channel_threads: one per routed
    // message, where a computer's report goes; channel_thread_msgs: what the grid sent there, for a
    // reply to it. verified: the grid checked this row itself, so the box doesn't have to.
    r"CREATE TABLE channel_routes (
     user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, channel TEXT NOT NULL,
     token_hash TEXT UNIQUE NOT NULL, created_at INTEGER NOT NULL, PRIMARY KEY (user_id, channel));
   CREATE TABLE channel_threads (
     id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
     computer_id TEXT NOT NULL REFERENCES computers(id) ON DELETE CASCADE, channel TEXT NOT NULL,
     chat TEXT NOT NULL, message INTEGER NOT NULL, created_at INTEGER NOT NULL);
   CREATE TABLE channel_thread_msgs (
     user_id TEXT NOT NULL, chat TEXT NOT NULL, message INTEGER NOT NULL,
     thread_id TEXT NOT NULL REFERENCES channel_threads(id) ON DELETE CASCADE, at INTEGER NOT NULL,
     PRIMARY KEY (user_id, chat, message));
   ALTER TABLE channel_inbox ADD COLUMN verified INTEGER NOT NULL DEFAULT 0;",
    // v2 (ADR-0038, ADR-0041): one Share for every kind. A share has versions (each signed by the sharer's
    // peer key, the same key every time: signer), access (anyone, people, teams or a password), an expiry,
    // a revoke, counts, and a place in the gallery once published. Teams hold members with a role.
    r"ALTER TABLE shares ADD COLUMN kind TEXT NOT NULL DEFAULT 'task';
   ALTER TABLE shares ADD COLUMN version INTEGER NOT NULL DEFAULT 0;
   ALTER TABLE shares ADD COLUMN access TEXT NOT NULL DEFAULT 'anyone';
   ALTER TABLE shares ADD COLUMN people TEXT NOT NULL DEFAULT '[]';
   ALTER TABLE shares ADD COLUMN teams TEXT NOT NULL DEFAULT '[]';
   ALTER TABLE shares ADD COLUMN expires_at INTEGER;
   ALTER TABLE shares ADD COLUMN revoked_at INTEGER;
   ALTER TABLE shares ADD COLUMN views INTEGER NOT NULL DEFAULT 0;
   ALTER TABLE shares ADD COLUMN imports INTEGER NOT NULL DEFAULT 0;
   ALTER TABLE shares ADD COLUMN signer TEXT;
   ALTER TABLE shares ADD COLUMN published INTEGER NOT NULL DEFAULT 0;
   ALTER TABLE shares ADD COLUMN summary TEXT NOT NULL DEFAULT '';
   ALTER TABLE shares ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';
   CREATE TABLE share_versions (
     share_id TEXT NOT NULL REFERENCES shares(id) ON DELETE CASCADE, version INTEGER NOT NULL,
     body BLOB NOT NULL, hash TEXT NOT NULL, sig TEXT NOT NULL, created_at INTEGER NOT NULL,
     PRIMARY KEY (share_id, version));
   CREATE TABLE teams (id TEXT PRIMARY KEY, slug TEXT UNIQUE NOT NULL, name TEXT NOT NULL, created_at INTEGER NOT NULL);
   CREATE TABLE team_members (
     team_id TEXT NOT NULL REFERENCES teams(id) ON DELETE CASCADE,
     user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, role TEXT NOT NULL,
     created_at INTEGER NOT NULL, PRIMARY KEY (team_id, user_id));
   CREATE INDEX team_members_user ON team_members(user_id);",
    // Discord's interactions reach a box through the grid, which checks their Ed25519 signature before it holds or
    // wakes anything: the application's public key (public, set by the box: `/api/channels/key`).
    r"ALTER TABLE channel_urls ADD COLUMN channel_key TEXT;",
    // The phone relay (ADR-0065 §3): a phone's FCM or APNs token behind an opaque handle the phone gives its wisps.
    // Only the handle's hash is kept (the handle is what reaches the phone); a token FCM/APNs says is gone drops its row.
    r"CREATE TABLE push_handles (
     handle_hash TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
     device_id TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE, platform TEXT NOT NULL, token TEXT NOT NULL,
     created_at INTEGER NOT NULL, last_sent_at INTEGER);
   CREATE INDEX push_handles_device ON push_handles(device_id);",
    // People waiting for one of wisp's apps (trywisp.dev's "Get the app": the phone apps for now), one row per address
    // and app: kept apart from the seat waitlist, whose rows a sign-up marks joined. platform: ios, android or both.
    r"CREATE TABLE app_waitlist (
     email TEXT NOT NULL, kind TEXT NOT NULL, platform TEXT NOT NULL, source TEXT NOT NULL, created_at INTEGER NOT NULL,
     PRIMARY KEY (email, kind));",
    // Where a device sign-in was asked from (ADR-0129): the approve page shows the address and warns when it isn't the
    // approver's, and the grid caps the codes waiting from one address. The user-agent is kept to 200 characters.
    r"ALTER TABLE device_codes ADD COLUMN requester_ip TEXT;
   ALTER TABLE device_codes ADD COLUMN requester_agent TEXT;",
    // ADR-0130: a share's capability, 128 random bits in hex. A share that isn't published opens by name only with it
    // (`grid://<handle>/<key>#<cap>`), so a guessed handle and key (`crew`, a setup's name) open nothing. Every share
    // there is gets one now; a new share gets its own when it's made (`shares.rs`).
    r"ALTER TABLE shares ADD COLUMN cap TEXT;
   UPDATE shares SET cap = lower(hex(randomblob(16))) WHERE cap IS NULL;",
    // ADR-0147: a computer's webhook trigger URLs (`<computer>--<handle>/_hook/<token>`). Only the token's hash is kept
    // and its last four characters (`hint`); a revoked one keeps its row (`revoked_at`) so a list can say so. Calls to
    // an offline computer are held in `hook_held`, sealed under the user's data key, until its tunnel is back.
    r"CREATE TABLE hook_tokens (
     id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
     computer_id TEXT NOT NULL REFERENCES computers(id) ON DELETE CASCADE, trigger TEXT NOT NULL,
     token_hash TEXT UNIQUE NOT NULL, hint TEXT NOT NULL, created_at INTEGER NOT NULL, last_used_at INTEGER,
     calls INTEGER NOT NULL DEFAULT 0, revoked_at INTEGER);
   CREATE INDEX hook_tokens_computer ON hook_tokens(computer_id);
   CREATE TABLE hook_held (
     id INTEGER PRIMARY KEY AUTOINCREMENT, hook_id TEXT NOT NULL REFERENCES hook_tokens(id) ON DELETE CASCADE,
     computer_id TEXT NOT NULL REFERENCES computers(id) ON DELETE CASCADE, user_id TEXT NOT NULL,
     delivery TEXT, sealed TEXT NOT NULL, size INTEGER NOT NULL, at INTEGER NOT NULL,
     tries INTEGER NOT NULL DEFAULT 0, next_at INTEGER NOT NULL DEFAULT 0, UNIQUE(hook_id, delivery));
   CREATE INDEX hook_held_computer ON hook_held(computer_id, id);",
    // ADR-0148: a team's hub is an account of its own (a users row with the team's slug and no identity), so it gets a
    // box like anyone's. Invite links, deploy keys (`wgt_`), deploys and its webhook trigger URLs (`team_hooks`, ADR-0147's tokens at the hub's
    // address) belong to the team and go with it.
    r"ALTER TABLE teams ADD COLUMN hub_user_id TEXT REFERENCES users(id) ON DELETE SET NULL;
   CREATE UNIQUE INDEX teams_hub ON teams(hub_user_id) WHERE hub_user_id IS NOT NULL;
   CREATE TABLE team_invites (
     id TEXT PRIMARY KEY, team_id TEXT NOT NULL REFERENCES teams(id) ON DELETE CASCADE, code_hash TEXT UNIQUE NOT NULL,
     role TEXT NOT NULL, created_by TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
     uses_left INTEGER NOT NULL, revoked_at INTEGER);
   CREATE INDEX team_invites_team ON team_invites(team_id);
   CREATE TABLE team_keys (
     id TEXT PRIMARY KEY, team_id TEXT NOT NULL REFERENCES teams(id) ON DELETE CASCADE, name TEXT NOT NULL,
     token_hash TEXT UNIQUE NOT NULL, hint TEXT NOT NULL, rights TEXT NOT NULL, created_by TEXT NOT NULL,
     created_at INTEGER NOT NULL, last_used_at INTEGER, revoked_at INTEGER);
   CREATE INDEX team_keys_team ON team_keys(team_id);
   CREATE TABLE team_deploys (
     team_id TEXT NOT NULL REFERENCES teams(id) ON DELETE CASCADE, n INTEGER NOT NULL, by_kind TEXT NOT NULL,
     by_name TEXT NOT NULL, source TEXT NOT NULL DEFAULT '', state TEXT NOT NULL, summary TEXT NOT NULL DEFAULT '{}',
     error TEXT, started_at INTEGER NOT NULL, finished_at INTEGER, PRIMARY KEY (team_id, n));
   CREATE TABLE team_hooks (
     id TEXT PRIMARY KEY, team_id TEXT NOT NULL REFERENCES teams(id) ON DELETE CASCADE, trigger TEXT NOT NULL,
     token_hash TEXT UNIQUE NOT NULL, hint TEXT NOT NULL, created_by TEXT NOT NULL, created_at INTEGER NOT NULL,
     last_used_at INTEGER, calls INTEGER NOT NULL DEFAULT 0, revoked_at INTEGER);
   CREATE INDEX team_hooks_team ON team_hooks(team_id);",
    // ADR-0148 §8e: the GitHub App installation a team connected to its hub (one each way: an installation is one
    // team's), proven its installer's at connect time
    r"CREATE TABLE team_github (
     team_id TEXT PRIMARY KEY REFERENCES teams(id) ON DELETE CASCADE, installation_id INTEGER UNIQUE NOT NULL,
     account TEXT NOT NULL, connected_by TEXT NOT NULL, connected_at INTEGER NOT NULL);",
    // ADR-0152: a team's own sign-in (OIDC, `team_sso`, its client secret sealed on the hub's account), the accounts it
    // made (`users.managed_by`), when each identity last signed in (a required SSO's freshness) with what it said then
    // (`email_verified`, GitHub `orgs`: the offboarding sweep re-checks `auth.allow` from them), and SCIM 2.0: its
    // tokens, the users and groups the team's identity provider keeps here.
    r"CREATE TABLE team_sso (
     team_id TEXT PRIMARY KEY REFERENCES teams(id) ON DELETE CASCADE, issuer TEXT NOT NULL, client_id TEXT NOT NULL,
     label TEXT NOT NULL, domains TEXT NOT NULL DEFAULT '[]', required INTEGER NOT NULL DEFAULT 0,
     default_role TEXT NOT NULL DEFAULT 'member', groups_claim TEXT NOT NULL DEFAULT 'groups',
     group_roles TEXT NOT NULL DEFAULT '{}', session_hours INTEGER NOT NULL DEFAULT 168, scim INTEGER NOT NULL DEFAULT 0,
     updated_by TEXT NOT NULL, updated_at INTEGER NOT NULL);
   ALTER TABLE users ADD COLUMN managed_by TEXT REFERENCES teams(id) ON DELETE SET NULL;
   ALTER TABLE identities ADD COLUMN last_auth_at INTEGER;
   ALTER TABLE identities ADD COLUMN email_verified INTEGER;
   ALTER TABLE identities ADD COLUMN orgs TEXT;
   CREATE TABLE team_scim_tokens (
     id TEXT PRIMARY KEY, team_id TEXT NOT NULL REFERENCES teams(id) ON DELETE CASCADE, token_hash TEXT UNIQUE NOT NULL,
     hint TEXT NOT NULL, created_by TEXT NOT NULL, created_at INTEGER NOT NULL, last_used_at INTEGER, revoked_at INTEGER);
   CREATE INDEX team_scim_tokens_team ON team_scim_tokens(team_id);
   CREATE TABLE team_scim_users (
     id TEXT PRIMARY KEY, team_id TEXT NOT NULL REFERENCES teams(id) ON DELETE CASCADE, user_name TEXT NOT NULL,
     external_id TEXT, email TEXT, display_name TEXT, active INTEGER NOT NULL DEFAULT 1,
     user_id TEXT REFERENCES users(id) ON DELETE SET NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
     UNIQUE (team_id, user_name));
   CREATE INDEX team_scim_users_user ON team_scim_users(user_id);
   CREATE TABLE team_scim_groups (
     id TEXT PRIMARY KEY, team_id TEXT NOT NULL REFERENCES teams(id) ON DELETE CASCADE, display_name TEXT NOT NULL,
     external_id TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, UNIQUE (team_id, display_name));
   CREATE TABLE team_scim_members (
     group_id TEXT NOT NULL REFERENCES team_scim_groups(id) ON DELETE CASCADE,
     scim_user_id TEXT NOT NULL REFERENCES team_scim_users(id) ON DELETE CASCADE, PRIMARY KEY (group_id, scim_user_id));",
    // ADR-0154: a team's sign-in may be SAML: its identity provider's metadata (public: entity ID, sign-on URL, signing
    // certificates), where it came from, and the attribute its address is under
    r"ALTER TABLE team_sso ADD COLUMN protocol TEXT NOT NULL DEFAULT 'oidc';
   ALTER TABLE team_sso ADD COLUMN saml_metadata TEXT;
   ALTER TABLE team_sso ADD COLUMN saml_metadata_url TEXT NOT NULL DEFAULT '';
   ALTER TABLE team_sso ADD COLUMN email_attribute TEXT NOT NULL DEFAULT '';",
    // a team's sign-in being set up in the guided setup (the team page's Sign-in): nothing live changes until it's
    // turned on; its client secret is sealed apart from the live one (`team_sso_draft.rs`)
    r"CREATE TABLE team_sso_draft (
     team_id TEXT PRIMARY KEY REFERENCES teams(id) ON DELETE CASCADE, provider TEXT NOT NULL DEFAULT '',
     settings TEXT NOT NULL DEFAULT '{}', saml_metadata TEXT, has_secret INTEGER NOT NULL DEFAULT 0,
     connected_at INTEGER, tested_at INTEGER, tested_as TEXT, updated_by TEXT NOT NULL, updated_at INTEGER NOT NULL);",
    // ADR-0156: MCP over OAuth 2.1. The clients that registered themselves (RFC 7591: public, no secret), and each
    // person's grant to one address from one client: the hashes of its access and refresh tokens (and the refresh
    // token before, whose reuse revokes it). Gone with the person or their sign-out (`offboard.rs`).
    r"CREATE TABLE oauth_clients (
     id TEXT PRIMARY KEY, name TEXT NOT NULL, redirect_uris TEXT NOT NULL, created_at INTEGER NOT NULL);
   CREATE TABLE mcp_grants (
     id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
     client_id TEXT NOT NULL REFERENCES oauth_clients(id) ON DELETE CASCADE, label TEXT NOT NULL,
     access_hash TEXT NOT NULL UNIQUE, access_expires_at INTEGER NOT NULL,
     refresh_hash TEXT NOT NULL UNIQUE, refresh_expires_at INTEGER NOT NULL, prev_refresh_hash TEXT,
     created_at INTEGER NOT NULL, last_used_at INTEGER);
   CREATE INDEX mcp_grants_user ON mcp_grants(user_id);
   CREATE INDEX mcp_grants_prev ON mcp_grants(prev_refresh_hash);",
    // ADR-0161: Add to your phone through the grid. A one-time code a signed-in computer shows as a QR; the phone
    // redeems it once, within minutes, for its own device token. Kept as the code's hash only.
    r"CREATE TABLE device_pairings (
     code_hash TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
     from_device TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL, consumed_at INTEGER);
   CREATE INDEX device_pairings_user ON device_pairings(user_id);",
    // ADR-0169: the Android app's early access. One row per address that asked: pending until it's in the Play testers
    // group, added once it is, sent once the email with the link went out (never twice). attempts and last_error are
    // the retries' (`early_access.rs` sweep).
    r"CREATE TABLE app_access (
     email TEXT PRIMARY KEY, state TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT,
     created_at INTEGER NOT NULL, added_at INTEGER, sent_at INTEGER);
   CREATE INDEX app_access_state ON app_access(state);
   CREATE INDEX app_access_sent ON app_access(sent_at);",
    // ADR-0174: the iPhone app's early access, the same rows as Android's, apart: an address that asked for one phone is
    // still emailed the other's steps when it asks for that.
    r"CREATE TABLE ios_access (
     email TEXT PRIMARY KEY, state TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT,
     created_at INTEGER NOT NULL, added_at INTEGER, sent_at INTEGER);
   CREATE INDEX ios_access_state ON ios_access(state);
   CREATE INDEX ios_access_sent ON ios_access(sent_at);",
    // ADR-0181: a computer's live guest links (`<computer>--<handle>/_guest/<token>`), one task each, 24 hours. Only the
    // token's hash is kept, and the hash of the one browser that opened it (`bound`).
    r"CREATE TABLE guest_links (
     id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
     computer_id TEXT NOT NULL REFERENCES computers(id) ON DELETE CASCADE, task TEXT NOT NULL,
     token_hash TEXT UNIQUE NOT NULL, hint TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
     bound TEXT, opened_at INTEGER, revoked_at INTEGER);
   CREATE INDEX guest_links_computer ON guest_links(computer_id, task);",
];

/// Every table the migrations make (and `meta`), for tests and `wisp grid backup` checks.
pub fn tables() -> Vec<&'static str> {
    let mut out = vec!["meta"];
    for m in MIGRATIONS {
        let mut rest = *m;
        while let Some(i) = rest.find("CREATE TABLE ") {
            rest = &rest[i + "CREATE TABLE ".len()..];
            let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
            let name = &rest[..end];
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}
