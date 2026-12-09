# ADR-0192: Sandboxes run on pluggable BYOC providers (`sandbox.provider@1`) using the user's own accounts and API keys

- Status: accepted (owner, 2026-12-07); implemented in waves (see Waves)
- Date: 2026-12-07
- Source: owner, 2026-12-07 ("sandboxed type of task flexible for users to use other destinations than the grid … easy setup especially with AWS, Azure, Google, Vercel, Cloudflare … user sets them up using their own account, wisp just runs using their API keys"); reviewed by two delegated passes (`01a2519429d572f69f62c725d0338358` security/architecture, `01a2519a839b7763a2298514de34e064` cloud/BYOC feasibility); extends ADR-0047 (sandboxes), ADR-0060 (raw seed upload), ADR-0010 (peers & transports), ADR-0115 (agent writes), ADR-0162 (Mark done), ADR-0171 (bearer auth), ADR-0190 (secrets resolution).

## Context

Today, `wisp.sandbox` (ADR-0047) is hardcoded to wisp Grid through six calls in `plugins/sandbox/host/src/calls.rs` (`grid_info`, `grid_new`, `grid_remove`, `grid_login`, `grid_logout`, `grid_env`), plus direct grid calls in `make::logins`, `make::make`, `info`, `drop_cmd`, and `launches::run`. Yet everything *after* a sandbox exists is already provider-agnostic:

1. `machines.send` packs the repo (`git bundle --all` + uncommitted diff) and uploads it raw to `POST /api/sandbox/seed/<key>/<part>` (ADR-0060).
2. `sandbox.seed` unpacks into `~/code/<name>` and runs `.wisp/sandbox.sh` inside a normal `wisp serve` started with `WISP_SANDBOX=1`.
3. `runtime.create`, live SSE sync, `sandbox.patch`, `sandbox.bring`, and `sandbox.ofTask` (ADR-0162) all run over `machines.transport@1`.

Users want sandboxed tasks (`/sandbox`, delegates, crew jobs, goal judges) to run on **their own accounts and billing** — locally in Docker/Podman or in their own Cloudflare, Vercel, AWS, Azure, or Google Cloud accounts — with **zero wisp middleman** and **no manual cloud-console wiring**: paste an API key (or reuse local CLI credentials), let `wisp` talk straight to the provider's REST API in Rust, and run `/sandbox`.

Unlike stateless code-interpreter sandboxes, a wisp sandbox has six runtime requirements:

1. Boots an OCI image containing `wisp`, git, `gh`, and coding harnesses (`claude`, `codex`, `copilot`, `opencode`, `cursor-agent`, `grok`, `agy`), optionally with Chromium/Xvfb/noVNC/Cua Driver for Browser & Computer use.
2. Runs a long-lived `wisp serve` process (`WISP_SANDBOX=1`) listening on HTTP(S) for minutes to hours.
3. Supports **HTTP + long-lived SSE streaming** (`GET /api/events`, 15 s heartbeat in `wisp-sync`) and raw uploads up to `MAX_CARRY` (256 MB) on `POST /api/sandbox/seed/...`.
4. Preserves filesystem state across turns for the lifetime of its owner (providers with ephemeral disks must not sleep/reset mid-task).
5. Has outbound network access (for LLM APIs, package managers, `git push`, or private VPC resources) while having **zero access** to the user's cloud account credentials or the user's local host `wisp`.
6. Enforces a server-side deadline even when the user's laptop is closed, and deletes cleanly on `sandbox.drop`, `session.deleted`, `crew.left`, and the 10-minute orphan sweep.

## Decision

### 1. Feature switch and plugin layout

- Everything in this ADR is gated behind the server setting **`sandbox.byoc`** (default **off**, D-0023 — named apart from the `sandbox.providers` read command). While off, `wisp.sandbox` keeps its exact ADR-0047 Grid-only behavior with no UI or wire changes.
- `wisp.sandbox` owns `sandbox.provider@1`, the destination registry, local sandbox secrets, launch routing, and the `sandbox-http` transport (`machines.transport@1`), keeping `wisp.machines` unaware of sandboxes.
- `wisp.grid-client` registers the built-in **`grid`** provider (`wisp-grid-client` → `wisp-sandbox-api` and `wisp-sandbox` → `wisp-grid-client-api` has no crate cycle; both depend only on each other's `api` crate).
- Shared pure-Rust cloud signing and validation moves out of `apps/grid` (plugins cannot depend on apps) into a new sans-IO crate **`crates/wisp-cloudsign`**:
  - AWS SigV4 request signing (generalized from `apps/grid/src/mail/ses.rs`).
  - Google RFC 7523 Service Account RS256 JWT signing (generalized from `apps/grid/src/google_sa.rs`).
  - Shared `env_key_ok` (extending `apps/grid/src/sandboxes.rs` to also reserve `DYLD_*`, `PORT`, `K_*`, and `AWS_CONTAINER_*`).
- Each BYOC provider is a lazily activated (`onCommand`, zero cold-start cost under ADR-0011) plugin crate (`plugins/sandbox-<name>/{core,host}`, sans-IO request builders/parsers in `core/`, kernel `Net`/`Proc` adapters in `host/`) contributing to `sandbox.provider@1`:
  - `wisp.sandbox-docker` (Local Docker / Podman)
  - `wisp.sandbox-cloudflare` (Cloudflare Containers + Workers/Durable Objects)
  - `wisp.sandbox-vercel` (Vercel Sandbox)
  - `wisp.sandbox-aws` (AWS ECS Fargate)
  - `wisp.sandbox-azure` (Azure Container Apps Sandboxes, ACI fallback)
  - `wisp.sandbox-gcp` (Google Cloud Run)
- Third-party plugins (ADR-0046) can contribute to `sandbox.provider@1` (Fly.io, Daytona, E2B, Modal, Kubernetes, GKE Agent Sandbox, SSH+Docker) with no private API.

### 2. The `sandbox.provider@1` contract

Defined in `wisp-sandbox-api` using `BoxFuture` (matching `machines.transport@1` and `Secrets`):

```rust
pub const PROVIDER: Point<dyn SandboxProvider> = Point::new("sandbox.provider", 1);

pub struct ProviderMeta {
    pub id: String,                // "grid", "docker", "cloudflare", "vercel", "aws", "azure", "gcp"
    pub label: String,             // "AWS (ECS Fargate)"
    pub local: bool,               // true ONLY for built-in wisp.sandbox-docker
    pub boot_timeout_ms: u64,      // e.g. 90_000 (grid/docker/cf/vercel), 240_000 (aws/azure/gcp)
    pub token_url: Option<String>, // direct link to create an API key/credential
    pub scopes: Vec<String>,       // minimal permissions shown in Setup
    pub fields: Vec<FieldSpec>,    // typed config, registry & secret inputs (secret: bool, optional, default)
    pub caps: ProviderCaps,        // sleep_wake, persistent_disk, browser, custom_image, private_network
}

pub struct CreateSpec {
    pub sandbox_id: String,        // 8-hex id, globally qualified as (destination, sandbox_id)
    pub name: String,              // sanitized label (≤ 60 chars)
    pub claim_hash: String,        // "sha256:<64 hex>" of a 32-byte host nonce (non-secret!)
    pub deadline_ms: Option<i64>,  // UTC unix ms; passed as WISP_SANDBOX_DEADLINE so box self-exits
    pub cpu_millis: Option<u32>,
    pub memory_mb: Option<u32>,
    pub labels: BTreeMap<String, String>, // wisp-managed=true, wisp-host=<peer>, wisp-sandbox=<id>
}
// NOTE: CreateSpec carries NO secrets (no bearer, no TLS key, no Claude token, no user env vars).
// Secrets travel ONLY in the single-use encrypted claim handoff (§3.2).

pub struct CreatedSandbox {
    pub id: String,                // provider-native handle (container id, task ARN, service name, …)
    pub endpoint: String,          // "http://127.0.0.1:<port>" (local only) or "https://<host>"
    pub tls_pin: Option<String>,   // "sha256:<64 hex>" read from authenticated control plane when self-signed
    pub transport: String,         // "sandbox-http" (or "grid" for the grid provider)
    pub transport_data: BTreeMap<String, Value>,
}

pub trait SandboxProvider: Send + Sync + 'static {
    fn meta(&self) -> ProviderMeta;
    fn detect(&self, ctx: &Ctx) -> BoxFuture<'_, Result<Option<DetectedConfig>>>;
    fn status(&self, ctx: &Ctx, dest: &DestConfig) -> BoxFuture<'_, Result<ProviderStatus>>;
    fn bootstrap(&self, ctx: &Ctx, dest: &DestConfig, io: &dyn SetupIo) -> BoxFuture<'_, Result<BootstrapOut>>;
    /// Refresh pre-registered provider images/snapshots (Cloudflare app, Vercel VCR, Azure disk image).
    fn refresh_image(&self, ctx: &Ctx, dest: &DestConfig, io: &dyn SetupIo) -> BoxFuture<'_, Result<BootstrapOut>>;
    fn teardown(&self, ctx: &Ctx, dest: &DestConfig) -> BoxFuture<'_, Result<()>>;
    fn create(&self, ctx: &Ctx, dest: &DestConfig, spec: CreateSpec) -> BoxFuture<'_, Result<CreatedSandbox>>;
    fn list(&self, ctx: &Ctx, dest: &DestConfig) -> BoxFuture<'_, Result<Vec<RemoteSandbox>>>;
    fn remove(&self, ctx: &Ctx, dest: &DestConfig, remote_id: &str) -> BoxFuture<'_, Result<()>>;
    /// Control-plane status ONLY — must never send an HTTP request that wakes a sleeping sandbox.
    fn probe(&self, ctx: &Ctx, dest: &DestConfig, remote_id: &str) -> BoxFuture<'_, Result<RemoteState>>;
    fn wake(&self, ctx: &Ctx, dest: &DestConfig, remote_id: &str) -> BoxFuture<'_, Result<Option<String>>>;
    fn sleep(&self, ctx: &Ctx, dest: &DestConfig, remote_id: &str) -> BoxFuture<'_, Result<()>>;
}
```

#### Named destinations, identity, and caps

- A user may configure **multiple named destinations** (e.g. `docker`, `cf`, `aws-work`, `gcp-dev`), stored in `wisp.sandbox`'s store table `sandbox_destination` (`name`, `provider`, `config` JSON — non-secret fields like region, project, account_id, custom image ref, cpu, memory, caps, `agents` policy — `bootstrapped_at`, `bootstrap_state` JSON holding provider-managed image/app/snapshot handles).
- **No secret ever sits in `sandbox_destination` or `bootstrap_state`.** Provider API keys and optional private-registry credentials live in `~/.wisp/secrets.json` (0600) under `sandbox/dest:<name>:<field>` (or as `${secret:<NAME>}` / `op://…` resolved at call time via ADR-0190's `services::reveal`).
- **Compound sandbox key:** every sandbox is identified by `(destination, sandbox_id)` across `core::listed`, `drop_cmd` (`DropArgs` gains optional `destination`), and `SandboxView`. `elsewhere` listing only offers Delete for remote sandboxes whose `wisp-host` label matches this host (unless the user explicitly clicks *Show other hosts*), preventing two computers sharing one cloud account from deleting each other's sandboxes.
- **Routing all existing `wisp.sandbox` paths through the destination:** `make::make`, `make::logins`, `launches::run`, `info`, `drop_cmd`, and `owners_gone` all resolve the target destination instead of calling `wisp.grid-client` directly. `core::may_start` allows `claude` / `auto` when **either** a Claude setup-token login **or** `ANTHROPIC_API_KEY` is present in Sandbox env vars.
- **Selection precedence:** explicit `destination` (`LaunchArgs.destination`, `PlaceArgs.destination`, `/sandbox @<name> …`, `--destination`, `wisp.yml`) → `sandbox.defaultDestination` → `grid` (if signed in to a sandbox-enabled grid) → `docker` (if configured & ready) → actionable refusal naming Settings → Computers → Sandboxes.
- **Agent policy per destination:** each destination sets `agents: "allow" | "default-only" | "deny"` (default `"default-only"` for paid cloud destinations) so an agent cannot unilaterally spin up expensive cloud sandboxes on a non-default destination.
- **Cost & lifetime guardrails (enforced on BOTH host and sandbox):**
  - Configurable `maxSandboxes` per destination (default **5**; hitting it returns `CAP_CODE` `sandbox_cap` so launches fail immediately and crew jobs wait/retry, ADR-0047 §7).
  - Consistent default **`maxLifetimeHours: 8`** across all cloud destinations, plus an optional monthly sandbox-hour budget (`monthlyHoursCap`) and an hourly cost estimate shown in Setup.
  - Because the host's sweep only runs while the user's computer is awake, **every cloud sandbox enforces its own deadline**: `WISP_SANDBOX_DEADLINE=<unix_ms>` causes `wisp serve` to exit cleanly at the deadline (terminating Fargate essential tasks and Docker containers automatically); Vercel enforces `timeout`; Cloudflare sets `sleepAfter` = `maxLifetime`; Cloud Run uses a Cloud Run Job or self-terminating lifecycle noted in §6.6.
- **Manifest permissions & kernel `Net`:** `plugins/sandbox/host/wisp-plugin.json` gains `secrets:read`, `secrets:write`, `machines:add`, `machines:remove`, and `settings:write`. Each cloud provider plugin declares `net:connect{host:<api-host>}` and `secrets:read` and performs all HTTP calls through the kernel's `Net` service (never raw `reqwest` bypassing capability checks); `wisp.sandbox-docker` declares `proc:exec{bin:docker}` and `proc:exec{bin:podman}`.

### 3. Direct auth, zero-secret claim handoff, pinned TLS, and host isolation

#### 3.1 `WISP_SANDBOX=1` capability set and honest in-sandbox threat model

- Setting `WISP_SANDBOX=1` alone puts `wisp serve` into **`user_set = sets::BOX`** (currently `crates/wisp/src/serve.rs` only selects `box` when `WISP_BOX` is set, which also turns on grid-specific code in `grid-client`, `accounts`, and `computer`). Every `WISP_BOX` branch is audited so BYOC sandboxes get `sets::BOX` isolation without Grid assumptions.
- **Why not reuse `WISP_TRUSTED_PROXY_SECRET`?** Proxy mode (`crates/wisp-api/src/trust.rs`) also trusts `x-wisp-proxy-via`, `x-wisp-proxy-client-ip`, and `x-wisp-preview` headers from a trusted edge. Direct sandbox bearer mode must **ignore and strip all `x-wisp-proxy-*` headers**.
- **Direct bearer auth (`Authorization: Bearer <token>`):**
  - Active only when `WISP_SANDBOX=1` and a bearer token has been installed via §3.2's claim handoff (never active outside `WISP_SANDBOX=1`).
  - Constant-time compared via `subtle::ConstantTimeEq`, authenticates strictly into **`sets::BOX`** (never `user:full`), and bypasses loopback `Host`/`Origin` checks (necessary both for remote HTTPS URLs and for local Docker where `Host` is `127.0.0.1:<hostport>` while `wisp serve` listens on `4477`).
  - Unauthenticated requests receive `401`, except:
    - `GET /api/health` (in sandbox mode only): answers `{"ok":true}` with no version/name metadata when unauthenticated (for cloud health probes), and the full `{"name":"wisp",...}` body when authenticated with the bearer (so `machines` manager's `name == "wisp"` check succeeds). `/openapi.json` stays behind auth.
    - `POST /api/sandbox/claim` (§3.2): open only until claimed once (or until the 5-minute boot claim window expires), then returns `404`/`410`.
  - Internal `x-wisp-token` agent requests require the listener to pass peer `SocketAddr` into `Edge::handle` and verify loopback origin.
- **Honest in-sandbox threat model (no `unsafe`):**
  - We do **not** call `std::env::remove_var` (which is `unsafe` in Rust edition 2024 and forbidden outside `wisp-proc`'s `sys` module, and wouldn't clear `/proc/<pid>/environ` anyway).
  - Instead, because the bearer, logins, and env arrive via §3.2's in-memory claim handoff (never in `wisp serve`'s own process environment), they never exist in `/proc/<pid>/environ`, `docker inspect`, or cloud control planes; `wisp-proc`'s existing `env_remove` keeps internal vars off child processes; and on Linux `wisp-proc`'s reviewed `sys` module sets `prctl(PR_SET_DUMPABLE, 0)` on `wisp serve` when `WISP_SANDBOX=1`.
  - Still, any sandbox where the agent has same-UID or `sudo`/`rootd` access could inspect local processes or call loopback as `box`. Therefore the security boundary is the **VM/container + `sets::BOX` + zero cloud identity + host isolation (cloud and Linux engines; §3.5)**: the bearer only grants `box` rights inside that one ephemeral sandbox and dies with it.

#### 3.2 Single-use Claim Handoff (`POST /api/sandbox/claim`) — zero secrets in cloud control planes

Passing secrets (`WISP_SANDBOX_TOKEN`, TLS private keys, `CLAUDE_CODE_OAUTH_TOKEN`, user env vars) via container env overrides leaks them in AWS `DescribeTasks`/CloudTrail (and hits AWS's 8192-char `containerOverrides` cap), Cloud Run `services.get`, Azure ARM Reader, and `docker inspect`. Therefore **every BYOC provider uses one unified claim handoff**:

1. Before calling `Provider::create`, the host generates a random 32-byte `nonce` and a random `bearer` (`wsb_<id>_<32B>`), computes `claim_hash = sha256(nonce)`, and passes **only non-secret env** in `CreateSpec`: `WISP_SANDBOX=1`, `WISP_SANDBOX_CLAIM=sha256:<hex>`, `WISP_SANDBOX_DEADLINE=<unix_ms>`, and (when the provider needs direct TLS) `WISP_SANDBOX_SELF_TLS=1`.
2. When `WISP_SANDBOX_SELF_TLS=1`, `wisp serve` generates an ephemeral ECDSA P-256 keypair and self-signed X.509 certificate **entirely in memory** (using `p256` + `x509-cert` already in `Cargo.toml`), starts TLS 1.3 via `tokio-rustls`, and prints one line to stdout: `WISP_SANDBOX_TLS_PIN=sha256:<64 hex>`. The TLS private key never leaves the sandbox's RAM.
3. On providers using direct TLS (AWS Fargate, ACI fallback), the host reads `WISP_SANDBOX_TLS_PIN` from the provider's authenticated log API (e.g. SigV4-signed `logs:GetLogEvents`) and saves it as `data.tlsPin` on the machine row. On providers whose edge terminates TLS (Cloudflare, Vercel, Azure ACA, Cloud Run), standard WebPKI CA verification authenticates the endpoint.
4. Once `/api/health` answers, the host calls **`POST /api/sandbox/claim`** once over the authenticated/pinned channel with `{ nonce, bearer, logins, env }`.
5. `wisp serve` verifies `sha256(nonce) == WISP_SANDBOX_CLAIM` (constant time), installs `bearer` in memory, holds `logins`/`env` in memory for spawned harness runs (`runtime.run@1` env), and permanently closes `/api/sandbox/claim` (a second call is always refused; if unclaimed after 5 minutes, `wisp serve` exits).
6. For providers that support suspend/resume with memory snapshots (Azure ACA Sandboxes, Docker pause/unpause), memory survives sleep. For Docker container restart without memory snapshot, the host re-claims with a fresh nonce or passes a `0600` unlinked claim file on restart.

#### 3.3 The `sandbox-http` transport (`machines.transport@1`) and SSRF/pinning rules

- Registered by **`wisp.sandbox`**, capturing the plugin's activation `Ctx` so `probe()`, `direct()`, and `wake()` look up the destination and its `SandboxProvider` from `peer.data` without changing `machines.transport@1`'s trait signature. `calls::wake` invokes `provider.wake` before sending `/health`.
- **Transport security invariants:**
  1. **Localhost guard (anti-self-targeting):** plain `http://` and loopback (`127.0.0.1` / `[::1]`) endpoints are accepted **only** when `ProviderMeta.local == true` (restricted to built-in `wisp.sandbox-docker`), and the host's own `wisp` listen port is always refused.
  2. **SSRF & DNS rebinding guard:** every non-local endpoint MUST be `https://`, disables HTTP redirects (`redirect::Policy::none()`), and resolves through `Net::fetch_untrusted(..., allow_private = false)` (pinning the resolved IP against DNS rebinding) unless the destination explicitly sets `private_network: true`.
  3. **Pinned TLS:** when `data.tlsPin` is present, `reqwest`/`rustls` uses a custom `ServerCertVerifier` that verifies TLS 1.2/1.3 handshake signatures and requires constant-time equality of `SHA256(end_entity_der)` against `data.tlsPin` (ignoring `notAfter` so long-lived tasks never expire mid-run, and requiring no SAN IP match since cloud IPs are assigned after launch).
  4. **Passive watch hygiene:** `probe()` calls **only** `SandboxProvider::probe` (control-plane API), never `GET /health` against the sandbox URL, so passive watches never wake sleeping cloud sandboxes or keep idle timers alive.
  5. **60-minute proxy cuts:** SSE reconnects cleanly from its last cursor without flagging an outage (required for Cloud Run's 3600 s max request duration; wisp's 15 s heartbeat already clears Cloudflare's 100 s and Azure Envoy's 240 s idle timeouts).

#### 3.4 Chunked raw seed upload (amends ADR-0060 for proxy body limits)

Cloudflare Workers (100 MB) and Cloud Run HTTP/1 (32 MiB) reject single-request uploads below `MAX_CARRY` (256 MB), and proxies often strip `Content-Range` on `POST`. Rather than splitting requests inside a transport:

- `machines.send` gains an optional `chunk_bytes: Option<usize>` (default `16 << 20` = 16 MiB for `sandbox-http` destinations).
- `carry.rs::upload` streams each part (`bundle`, `patch`) as numbered chunks `POST /api/sandbox/seed/:key/:part/:index` (`index` = `0, 1, …`), each ≤ `chunk_bytes`.
- `seed::receive` writes each chunk to `~/.sandbox/incoming/<key>.<part>.<index>`, and `sandbox.seed` gains optional `bundle_parts`, `bundle_sha256`, `patch_parts`, `patch_sha256` to concatenate and verify integrity before `git clone`/`git apply` (keeping single-part `/sandbox/seed/:key/:part` intact for older Grid boxes; a `404` on `/:index` surfaces a clear "update sandbox image" error).

#### 3.5 Local Docker on Docker Desktop / OrbStack is a clean environment, not isolation from this computer

On Docker Desktop and OrbStack (macOS and Windows), a container reaches services bound to the host's `127.0.0.1` through `host.docker.internal` (and the gateway address behind it), and the packets arrive from `127.0.0.1`. The host's guard (`crates/wisp-api/src/guard.rs`) trusts a tokenless request with a local `Host` (and, for a write, no or a local `Origin`) as `user:full`, and a program in the container can send any `Host` it likes. A session cookie set on the page does **not** close this (the review's first proposal): the container can `GET` the page with the same forged `Host` and receive the cookie too.

Decision (owner, 2026-12-07):

- **The host's guard is unchanged in this ADR.** A local Docker sandbox on Docker Desktop / OrbStack is offered as **a clean, separate environment** (its own filesystem and toolchain, parallel copies of the repo, removed with its owner), **not as isolation from this computer**: an agent in it that is told to can reach this computer's wisp, as a task run here without a sandbox already can.
- **Said where the user picks it:** the destination's status (`ProviderStatus.note`, shown on its card and in Setup) says *"A clean environment, not isolation from this computer. For code you don't trust, use a cloud destination."* whenever the engine is Docker Desktop, OrbStack, Colima-on-macOS or `podman machine` (a VM that forwards the host's loopback). On a Linux engine the host's wisp binds `127.0.0.1`, which a bridge container cannot reach, so no such note.
- **Best-effort block in the container:** `wisp-sandbox-entry` (the image's entrypoint, §5), while still root, rejects outbound traffic to the address `host.docker.internal` resolves to (and Docker Desktop's `192.168.65.254`) when `WISP_SANDBOX_BLOCK_HOST=1` (the Docker provider sets it, adding `NET_ADMIN` only for that root step), then drops every capability and runs `wisp serve` as `node` (uid 1000), which cannot undo the rule. It stops casual reach, not a determined escape (gVisor runs keep `sudo`), which is why the note above stays.
- **Strict local auth** (every `/api` call carries a token; the page gets an HttpOnly cookie only by trading a one-time code that `wisp open` or the desktop app puts in its URL) is the real fix. It is its own later ADR and PR, with its own off-by-default switch; once it is on, the note above goes.

### 4. Local sandbox secrets, harness sign-ins, and env vars

- **Source of truth:** `~/.wisp/secrets.json` (0600):
  - Harness logins: `sandbox/login:<agent>` (`CLAUDE_CODE_OAUTH_TOKEN`).
  - Sandbox env vars: `sandbox/env:<KEY>` (names indexed in `wisp.sandbox`'s `sandbox_env_keys` table so `sandbox.info` returns names only).
  - Values may be plain secrets or `op://…` references (ADR-0190), resolved in memory via `services::reveal` right before the claim handoff (§3.2).
- **Grid dual-sync:** while signed in to a Grid, `sandbox.claude.code`, `sandbox.logout`, and `sandbox.env` update both local secrets and the Grid, so switching between Grid and BYOC requires no re-login.
- **Delivery:** for every BYOC provider, logins and env vars are delivered **exclusively inside `POST /api/sandbox/claim`** (§3.2) — never in provider `create` requests, container argv (ADR-0116), cloud control-plane env vars, logs (`wisp_envmask`), or store rows.
- **Other harnesses:** Codex, Copilot, opencode, Cursor, Grok, and Antigravity support in-sandbox device login (`accounts.login.start` routed over `sandbox-http`) and API keys in Sandbox env vars (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, etc.).

### 5. Official published sandbox OCI images

`apps/grid/deploy/image/Dockerfile` currently has no `ENTRYPOINT`/`CMD` (grid's `boxd` passes the command) and pins a stale default `WISP_VERSION`. For BYOC:

- Add a dedicated image entrypoint script (`wisp-sandbox-entry`) that starts `wisp serve --port "${PORT:-4477}"` with `WISP_HOST=0.0.0.0` and `WISP_SANDBOX=1` (honouring provider-assigned `$PORT` on Cloud Run, Vercel, and Azure).
- Build in CI on every release (passing `--build-arg WISP_VERSION=<release>`) and daily harness refresh, publishing multi-arch (`linux/amd64`, `linux/arm64`) to **three public registries** (each needed by specific clouds):
  - **`docker.io/wispagents/sandbox:{latest,slim,<version>}`** — required by Cloudflare Containers and directly pullable by Google Cloud Run without needing `artifactregistry.admin`.
  - **`ghcr.io/wispagents/sandbox:{latest,slim,<version>}`** — primary GitHub-hosted registry (Docker, Azure, custom mirrors).
  - **`public.ecr.aws/wispagents/sandbox:{latest,slim,<version>}`** — fast intra-AWS pulls for ECS Fargate (with a SOCI lazy-loading index where supported; verified in CI).
- **Image variants:** `:latest` (full: harnesses + Chromium/Xvfb/noVNC/Cua Driver, ~2.5–3.5 GB unpacked) and `:slim` (harnesses + git + `gh` + Node/Python, no browser/X11, ~1.2–1.8 GB unpacked — ~2× smaller; exact measured sizes recorded in CI release output).
- **Image lifecycle across providers:** Cloudflare, Vercel, and Azure pre-register images as provider artifacts (Container Application, VCR copy, SandboxGroup disk image) stored in `bootstrap_state` and updated via `Provider::refresh_image`.
- **Custom image safety:** destinations may override `image` (plus optional private registry credentials in `secrets.json`), but `Info`/`SandboxView` never exposes registry credentials, and changing `image` in `wisp.yml` requires explicit user confirmation in `wisp plan`/`wisp apply` (a repo's agent must never silently swap the sandbox image that receives the user's Claude token).

### 6. Provider specifications

All cloud providers speak **pure REST through the kernel's `Net` service** — zero cloud CLIs required. Local CLI credentials are detected optionally as a setup shortcut. Every cloud sandbox runs with **zero cloud IAM identity inside the container**.

#### 6.1 Local Docker / Podman (`wisp.sandbox-docker`)

- **Purpose:** Free, zero-account, offline-capable sandboxes (~1–2 s start).
- **Credentials:** None. Auto-detects `docker` (Docker Desktop / OrbStack / Colima / Linux engine) or `podman` (Linux / `podman machine` on macOS). *(Apple's `container` CLI has incompatible flags and is deferred to a separate adapter.)*
- **One-time bootstrap:** Pulls `ghcr.io/wispagents/sandbox:slim` (or full if `runsc` is present) and creates bridge network `wisp-sandboxes` (`enable_icc=false`).
- **Per-sandbox lifecycle (matching `apps/grid/boxd/src/run.rs` `container_run`):**
  - Uses a named home volume `wisp-sb-<id>` and **no `--rm`** (so stop/start preserves `~/code`), deleted explicitly on `remove`.
  - **Runtime split:**
    - If gVisor (`runsc`) is available: runs `--runtime=runsc` with `wisp-sandbox-init`, `--shm-size=512m`, `--pids-limit=512`, dropping only `NET_RAW`, `MKNOD`, `AUDIT_WRITE` (allowing `sudo`/`apt` and Chromium `--no-sandbox` safely under gVisor).
    - Plain `runc` (default Docker Desktop / Podman): runs unprivileged as `node` (uid 1000) with `--cap-drop=ALL`, `--security-opt=no-new-privileges`, `--pids-limit=512`; sets `caps.browser = false` (never runs Chromium `--no-sandbox` without gVisor) and documents that `sudo apt` is unavailable without `runsc`.
  - Publishes `-p 127.0.0.1:<ephemeral>:4477`, labels `wisp-managed=true`, `wisp-host=<peer>`, `wisp-sandbox=<id>`.
  - On Docker Desktop / OrbStack its status carries §3.5's note, and it sets `WISP_SANDBOX_BLOCK_HOST=1` for the entrypoint's best-effort block.

#### 6.2 Cloudflare Containers (`wisp.sandbox-cloudflare`)

- **Purpose:** One-token global edge sandboxes with native HTTP + SSE streaming (requires Cloudflare Workers Paid plan).
- **Credentials:** 1 Cloudflare API Token (*Workers Scripts: Edit*, *Workers Containers: Edit*, *Account Settings: Read*). `account_id` and `workers.dev` subdomain auto-discovered via REST.
- **One-time bootstrap (strict order, pure REST, no `wrangler`):**
  1. Uploads Worker + Durable Object router script (`PUT /client/v4/accounts/{id}/workers/scripts/wisp-sandbox-router` with `SandboxDO` binding and `new_sqlite_classes` migration) and sets `WISP_ROUTER_SECRET` via Workers Secrets API.
  2. Creates the Container Application (`POST /client/v4/accounts/{id}/containers/applications`) referencing that Durable Object's `namespace_id` and pulling `docker.io/wispagents/sandbox:slim` (Docker Hub — Cloudflare does not pull `ghcr.io` or `public.ecr.aws`).
  - Because these endpoints track Wrangler's container API, their wire shapes are pinned with golden tests.
- **Per-sandbox lifecycle:**
  - `create`: `POST /_wisp/create` (authed by `WISP_ROUTER_SECRET`) → starts DO container `<id>` with non-secret `WISP_SANDBOX_CLAIM` + `sleepAfter = maxLifetime` → returns `https://wisp-sandbox-router.<subdomain>.workers.dev/sb/<id>` → host completes §3.2 claim handoff.
  - **Ephemeral disk rule:** Cloudflare Containers wipe container disk on sleep/restart. Therefore **`caps.sleep_wake = false`, `caps.persistent_disk = false`**, `sleepAfter` equals `maxLifetimeHours`, and `probe` calls `/_wisp/state/<id>` without waking the container. *(R2 backup/restore before sleep can be added later.)*
  - `refresh_image`: updates the Container Application's image digest via `PATCH /containers/applications/{app_id}`.

#### 6.3 Vercel Sandbox (`wisp.sandbox-vercel`)

- **Purpose:** One-token Firecracker microVM sandboxes with persistent Drive snapshots.
- **Credentials:** 1 `VERCEL_TOKEN`; `team_id` and `project_id` auto-listed (or dedicated `wisp-sandboxes` project created).
- **One-time bootstrap & image refresh:**
  - Vercel custom images must live in **Vercel's own container registry (VCR)** (external `ghcr.io`/`docker.io` refs are rejected). Bootstrap copies our slim image layers into VCR via OCI distribution REST API using `VERCEL_TOKEN` (stored in `bootstrap_state`, refreshed on `refresh_image`), or builds a base Snapshot.
- **Per-sandbox lifecycle (REST against `api.vercel.com`):**
  - `create`: spawns a Firecracker microVM exposing Vercel's allowed HTTP port (bound via `$PORT`, not hardcoded `4477`), sets `timeout` from `maxLifetimeHours`, passes non-secret `WISP_SANDBOX_CLAIM` → receives public HTTPS URL → host immediately completes §3.2 claim handoff (bearer is the sole auth gate on the public port).
  - `sleep` / `wake`: uses Vercel's persistent Drive snapshot stop/resume (`caps.sleep_wake = true`, `caps.persistent_disk = true`).
  - **Plan guard:** Hobby plan caps runs at ~45 minutes; `status()` detects plan limits and warns or blocks long crew/goal runs that exceed the plan cap.

#### 6.4 AWS ECS Fargate (`wisp.sandbox-aws`)

- **Purpose:** Isolated containers inside the user's own AWS account and VPC with zero ALB infrastructure. *(Note: Fargate has no pause/resume, so a running task bills per-second until stopped or `WISP_SANDBOX_DEADLINE` exits it — there is $0 idle cost only when no sandboxes are running.)*
- **Credentials:** `access_key_id` + `secret_access_key` (optional `session_token`) + `region`, or one-click local `~/.aws` / SSO profile detection. Signed in pure Rust via `wisp-cloudsign` SigV4.
- **One-time bootstrap (two equivalent paths):**
  - **Recommended 1-click:** pre-filled **CloudFormation Quick-Create URL** (creates Cluster `wisp-sandboxes`, IAM execution role `wisp-sandbox-exec-role`, Log Group `/wisp/sandboxes`, VPC/public-subnet/IGW if no default VPC exists, Security Group `wisp-sandbox-sg`, and Task Definition `wisp-sandbox` — teardown is a single stack delete).
  - **Pure-API bootstrap** (when user grants IAM rights): runs the same steps via SigV4 (`ecs:CreateCluster`, `iam:CreateRole`/`AttachRolePolicy` for `wisp-sandbox-exec-role`, `ec2:DescribeVpcs`/`DescribeSubnets`/`DescribeRouteTables`/`CreateSecurityGroup`, `logs:CreateLogGroup`/`PutRetentionPolicy`, `ecs:RegisterTaskDefinition`). Verifies the chosen subnet's route table has an Internet Gateway route before accepting `assignPublicIp=ENABLED`.
  - **Zero cloud identity inside container:** `taskRoleArn` is **never set** (only `executionRoleArn`).
  - Minimal runtime IAM (when using CloudFormation bootstrap): `ecs:RunTask` (on task definition ARN), `ecs:StopTask`, `ecs:ListTasks`, `ecs:DescribeTasks`, `ec2:DescribeNetworkInterfaces`, `ec2:AuthorizeSecurityGroupIngress`/`RevokeSecurityGroupIngress` (on `wisp-sandbox-sg`), `logs:GetLogEvents` (on `/wisp/sandboxes`).
- **Per-sandbox lifecycle:**
  - `create`: ensures `wisp-sandbox-sg` allows TCP `4477` from the host's current egress `/32` IP (updated on connect if laptop IP changes); calls `ecs:RunTask` (`public.ecr.aws/wispagents/sandbox:slim`, 2 vCPU / 4 GB RAM, 20 GB default ephemeral storage configurable up to 200 GB) with **only non-secret env** (`WISP_SANDBOX=1`, `WISP_SANDBOX_CLAIM`, `WISP_SANDBOX_SELF_TLS=1`, `WISP_SANDBOX_DEADLINE`) and tags `wisp-managed=true`, `wisp-host=<peer>`, `wisp-sandbox=<id>`.
  - Polls `ecs:DescribeTasks` (up to `boot_timeout_ms = 240_000`) → reads public IP via `ec2:DescribeNetworkInterfaces` and reads `WISP_SANDBOX_TLS_PIN` from CloudWatch `logs:GetLogEvents` → completes §3.2 claim handoff over pinned TLS (`https://<ip>:4477`).
  - `remove`: `ecs:StopTask`.
  - *(Phase 2 private-VPC option: `assignPublicIp=DISABLED`, zero open ports, connecting via SigV4 SSM Session Manager port-forward WebSocket.)*

#### 6.5 Azure Container Apps Sandboxes (`wisp.sandbox-azure`)

- **Purpose:** Hyper-V microVM isolation, built-in HTTPS ingress, and native suspend/resume snapshots.
- **Credentials:** Service Principal (`tenant_id`, `client_id`, `client_secret`, `subscription_id`, `location`) or Microsoft Entra device-code login (RFC 8628).
- **Required RBAC:** *Contributor* on the `wisp-sandboxes` Resource Group (for ARM bootstrap) **plus** **Container Apps SandboxGroup Data Owner** (required for data-plane sandbox create/list/delete; Setup shows the exact one-line `az role assignment create …` command).
- **One-time bootstrap & image refresh (ARM `Microsoft.App/sandboxGroups`, API version pinned e.g. `2026-02-01-preview`):**
  - Creates Resource Group `wisp-sandboxes` and SandboxGroup `wisp-sandboxes` with **no managed identity**, building a SandboxGroup **disk image** from `ghcr.io/wispagents/sandbox:slim` (streamed as a multi-minute bootstrap step; refreshed on `refresh_image`).
- **Per-sandbox lifecycle (data-plane REST API, not ARM):**
  - `create`: creates a sandbox instance with public port `4477` (`$PORT`), passes non-secret `WISP_SANDBOX_CLAIM` + `WISP_SANDBOX_DEADLINE` → receives HTTPS URL → host completes §3.2 claim handoff.
  - `sleep` / `wake`: native suspend/resume (`caps.sleep_wake = true`, `caps.persistent_disk = true`; note open SSE counts as ingress activity, so idle sleep applies only after SSE detaches or `sleep()` is called).
- **Fallback:** Azure Container Apps Dynamic Sessions *does* support custom containers, but routes every call through an Entra-authenticated pool proxy (poor fit for a direct `wisp serve` peer). Where `Microsoft.App/sandboxGroups` is unavailable in a region/subscription, fall back to **Azure Container Instances** (one container group per sandbox using the exact AWS pinned-TLS + claim handoff path).

#### 6.6 Google Cloud Run (`wisp.sandbox-gcp`)

- **Purpose:** Zero-cluster gVisor sandboxes with built-in HTTPS.
- **Credentials:** Service Account JSON key (exchanged via `wisp-cloudsign` RFC 7523 JWT, zero GCP SDK) + `region`, or one-click local `gcloud` ADC detection.
- **Minimal IAM:** `roles/run.admin`, `roles/iam.serviceAccountAdmin` (one-time bootstrap only), `roles/iam.serviceAccountUser` scoped **strictly** to `wisp-sandbox-runtime` (and `roles/artifactregistry.admin` only if pulling from a private registry or `ghcr.io` — pulling `docker.io/wispagents/sandbox:slim` directly needs no Artifact Registry repo).
- **One-time bootstrap:**
  1. Verifies `run.googleapis.com` is enabled (streaming the `serviceusage` long-running operation if enabling).
  2. Creates a dedicated **zero-role runtime service account** `wisp-sandbox-runtime@<project>.iam.gserviceaccount.com` so an agent inside the sandbox can **never** call `metadata.google.internal` to acquire Compute Engine default Editor credentials.
  3. Checks org policies in `status()` (detecting `run.allowedIngress=internal` or `invokerIamDisabled` restrictions; notes that ID-token fallback works with SA keys via `target_audience`, not user ADC).
- **Per-sandbox lifecycle (REST against `run.googleapis.com/v2`):**
  - `create`: creates Cloud Run Service `wisp-sb-<id>` running `docker.io/wispagents/sandbox:slim` as `wisp-sandbox-runtime`, with `minInstanceCount: 1`, `maxInstanceCount: 1`, `cpuIdle: false`, `maxInstanceRequestConcurrency: 80` (for concurrent SSE + POSTs), `timeout: 3600s`, an **`emptyDir` disk volume** mounted at `/home/wisp` (so repos and builds do not exhaust the RAM-backed root filesystem), `invokerIamDisabled: true` (auth enforced by `WISP_SANDBOX_TOKEN`; or IAM ID token when required), non-secret `WISP_SANDBOX_CLAIM` + `WISP_SANDBOX_DEADLINE`, and labels `wisp-managed=true`, `wisp-host=<peer>`, `wisp-sandbox=<id>`.
  - Returns `https://wisp-sb-<id>-<hash>.a.run.app` → host completes §3.2 claim handoff.
  - **Ephemeral disk & deadline:** because Cloud Run instances can restart and wipe local volumes, **`caps.sleep_wake = false`, `caps.persistent_disk = false`**. Because a Cloud Run Service restarts an exiting container, `sandbox.drop` / host sweep deletes the service (`DELETE /v2/.../services/wisp-sb-<id>`), and `wisp serve` refuses new work past `WISP_SANDBOX_DEADLINE`; a future Cloud Run Jobs or self-delete webhook option can enforce unattended teardown if the laptop is off past deadline.
  - `sandbox-http` seamlessly reconnects SSE from cursor when Cloud Run cuts a stream at 60 minutes.

### 7. Commands, capability sets, UI, CLI, TUI, `wisp.yml`, and MCP

- **New commands on `wisp.sandbox`:**
  - `sandbox.providers` (`readOnly`) — registered providers, metadata, capabilities, local credential detection.
  - `sandbox.dest.list` (`readOnly`) — configured destinations, status, active count, cap, monthly hours used.
  - `sandbox.dest.add` (`uiOnly`, client `secret: true`) — save named destination + secret fields in `~/.wisp/secrets.json`.
  - `sandbox.dest.setup` (`uiOnly`) — run idempotent `Provider::bootstrap` (streaming live progress steps, ADR-0017).
  - `sandbox.dest.refresh` (`uiOnly`) — run `Provider::refresh_image`.
  - `sandbox.dest.test` (`readOnly`) — run `Provider::status`.
  - `sandbox.dest.remove` (`uiOnly`) — remove destination (refuses while sandboxes exist unless `force: true`; optional `teardown: true`).
  - `sandbox.default` — set `sandbox.defaultDestination`.
- **Additive fields on existing commands:** `LaunchArgs.destination`, `PlaceArgs.destination`, `DropArgs.destination`, `SandboxView.{destination, provider}`, `Info.{destinations, default_destination}`.
- **Capability sets (ADR-0008, ADR-0112, ADR-0115):**
  - `agent:session` allows `sandbox:*` by wildcard, so `capabilities.json` MUST explicitly deny `sandbox:dest.add`, `sandbox:dest.setup`, `sandbox:dest.refresh`, `sandbox:dest.remove`, and `sandbox:default` in **`agent:session`** AND in **`hub:member` and lower hub sets** (`hub:viewer`, `hub:deploy`, `hub:plan`). (`agent:capped` already denies all of `sandbox:*`.)
  - Any new agent-callable write (`sandbox.claim` is inside-only and unauthenticated-until-claimed; `sandbox.launch`/`place` remain existing writes) must keep ADR-0115 §3's fenced list (`every_write_an_agent_reaches_is_one_adr_0115_lists`) exact.
  - `sandbox.dest.add` is `uiOnly` + `secret: true` (never in client outbox, never reachable via MCP).
- **Frontends (ADR-0022, ADR-0024, ADR-0026, ADR-0040):**
  - **GUI (desktop, web, phone):** Settings → Computers → Sandboxes adds a *Destinations* group (default picker, destination cards with quota + cost estimate + Setup/Refresh/Test/Remove, and *Add destination…* wizard). New task shows active destination beside the Sandbox pill and supports `/sandbox @<dest> …`.
  - **TUI:** `/sandbox @<dest> …` and destination selector in the palette/picker.
  - **CLI:** `wisp sandbox dest ls|add|setup|refresh|test|rm|default` (`add` prompts hidden / reads stdin, never secret argv flags); `wisp sandbox launch --destination <name> …`.
  - **`wisp.yml` (`resource.kind@1`):** `sandbox_destinations:` resource kind declaring non-secret config + `${secret:NAME}` references (refuses literal secrets; changing `image` requires explicit confirmation in plan/apply).

## Consequences

- **Dependencies (ADR-0015, D-0055):**
  - Pinned in root `Cargo.toml`: **`rustls`** (already in `Cargo.lock`, promoted to a direct dep with explicit crypto provider matching `reqwest`, `ring`) for the custom `ServerCertVerifier` in `sandbox-http`, and **`tokio-rustls`** for server-side TLS in `wisp-api` when `WISP_SANDBOX_SELF_TLS=1`.
  - Ephemeral self-signed P-256 X.509 cert generation uses **`p256` + `x509-cert`** already pinned in root `Cargo.toml` — no `rcgen` crate added.
  - All cloud signing uses `hmac`, `sha2`, `rsa`, `subtle`, `base64`, `reqwest` already pinned in root `Cargo.toml` (via `crates/wisp-cloudsign`).
- **Zero secret exposure in cloud control planes:** the single-use claim handoff keeps bearer tokens, TLS private keys, Claude tokens, and user env vars out of AWS `DescribeTasks`/CloudTrail, GCP `services.get`, Azure ARM Reader, Cloudflare DO storage, and `docker inspect`, and avoids AWS's 8192-char `containerOverrides` cap.
- **Zero Grid lock-in & honest security:** BYOC works with no Grid account; sandboxes have zero cloud IAM identity inside; local Docker sandboxes on Linux engines cannot reach the host's `wisp`; on Docker Desktop / OrbStack they are a clean environment, said so where the user picks them (§3.5), until strict local auth lands.
- **Open items to verify during implementation of each provider wave:**
  - Cloudflare Containers' exact max instance disk/RAM tiers on current Workers Paid plans.
  - Vercel Sandbox's exact allowed exposed port numbers beyond `8080`.
  - Whether AWS Fargate SOCI lazy loading works on `public.ecr.aws` images or only private ECR.
  - Azure `Microsoft.App/sandboxGroups` exact data-plane endpoint URL and Entra token audience.
- **Not in this ADR:** non-Grid Browser/noVNC preview proxying, AWS SSM private-VPC WebSocket transport (Phase 2 of `wisp.sandbox-aws`), GKE Agent Sandbox, Apple `container` CLI adapter, Cloudflare R2 sleep/restore, and Fly.io/Daytona/E2B/Modal plugins (all plug into `sandbox.provider@1` later with no core change).

## Edge cases

Each one becomes a named test when implemented:

- `a_sandbox_provider_creates_claims_seeds_runs_and_drops_without_a_grid_account` (`wisp.sandbox` + fake provider)
- `secrets_never_appear_in_provider_create_request` (golden test on every provider's sans-IO `core` request builder)
- `claim_is_single_use_requires_nonce_and_closes_after_window` (`wisp-api` + `wisp.sandbox`)
- `wisp_sandbox_sets_box_capability_without_wisp_box_and_ignores_proxy_headers` (`wisp-api` auth)
- `a_docker_destination_on_a_desktop_engine_says_it_is_not_isolation` (`wisp.sandbox-docker` core)
- `sandbox_has_no_cloud_identity_inside` (sans-IO golden verifying GCP dedicated zero-role SA, AWS no `taskRoleArn`, Azure no managed identity)
- `sandbox_http_refuses_loopback_from_non_local_provider_and_refuses_host_port` (`sandbox-http` SSRF guard)
- `sandbox_http_pinned_tls_accepts_matching_cert_ignoring_not_after_and_refuses_mismatch` (`sandbox-http`)
- `chunked_seed_upload_reassembles_and_verifies_sha256_under_proxy_body_caps` (`machines.send` + `seed.rs`)
- `sandbox_logins_and_env_live_in_local_secrets_and_resolve_op_references_at_claim` (`wisp.sandbox` + ADR-0190)
- `agent_and_hub_member_sets_cannot_add_setup_or_remove_sandbox_destinations` (`wisp-kernel` capabilities + ADR-0115)
- `a_cloud_sandbox_stops_at_its_deadline_with_the_host_offline` (`WISP_SANDBOX_DEADLINE`)
- `elsewhere_sandboxes_from_another_host_are_not_offered_for_deletion_by_default` (`wisp.sandbox` compound key)
- `sse_resumes_after_cloud_run_60min_cut` (`sandbox-http`)
- `aws_bootstrap_refuses_subnet_without_igw_route` (`wisp.sandbox-aws` core)
- `wisp_apply_requires_confirmation_when_a_destinations_image_changes` (`wisp.resources` + `wisp.sandbox`)

## Waves

Implemented in this order, one PR each, everything behind `sandbox.byoc`:

1. **Foundation:** this ADR; the switch; `sandbox.provider@1`; destinations (store table, secrets, `sandbox.providers` / `sandbox.dest.*` / `sandbox.default`); `make`, `drop` and the sweep routed through a destination; the in-sandbox claim handoff (bearer, `box` set, `/api/health` and `/api/sandbox/claim` open, deadline); the `sandbox-http` transport with §3.3's localhost and SSRF rules; `wisp.sandbox-docker`; capability denies; a fake provider's end-to-end test.
2. Chunked seed (§3.4), `crates/wisp-cloudsign`, self-TLS and pinning (§3.3.3), the published images and their entrypoint (§5).
3. One PR per cloud provider (§6.2–§6.6).
4. Destinations in Settings, New task (`/sandbox @<dest>`), the TUI, the CLI and `wisp.yml` (§7).

### How wave 1 is built

What the code does where this ADR left a choice open:

- **The claim body** is `{nonce, bearer, env}` (`deny_unknown_fields`): the nonce as 64 hex characters, the bearer
  (`wsb_<sandbox>_<64 hex>`, at least 32 printable characters), and the variables every harness run in the box starts
  with (sign-ins as their own variables: `CLAUDE_CODE_OAUTH_TOKEN`). The box hands them to its children through
  `wisp_proc::set_env`, never its own process environment. Only a successful claim closes the window; a wrong nonce
  leaves it open.
- **A provider holds its own `Ctx`** (set when it starts, as `wisp.secrets` does), so the contract's methods take only
  the destination: `wisp.sandbox` resolves its secret fields and passes them in `DestConfig.secrets`.
- **`sandbox-http` uses its own HTTP client**, not the kernel's `Net`: the seed streams uploads, which `Net` can't, and
  the client resolves a non-local endpoint once, checks the address (§3.3's SSRF rules) and pins it, with no redirects.
- **`wisp.sandbox-docker` starts with wisp** (`onStartup`) and does nothing until a Docker destination is used. Its box
  publishes 127.0.0.1 only, on an anonymous volume that `rm -v` deletes with it; it runs hardened under runc
  (`--cap-drop=ALL`, `no-new-privileges`, `--pids-limit=512`, uid 1000) or under runsc when the engine has gVisor. On
  macOS and Windows the box starts with `WISP_SANDBOX_BLOCK_HOST=1`; the image entrypoint that acts on it is wave 2.
- **The grid as a provider** (`grid` in the destination list) is deferred: with the switch on, `grid` still goes down
  the grid's own path.

### How wave 2 is built

- **`crates/wisp-cloudsign`** holds SigV4 (any service; checked against AWS's own test suite), the Google service-account
  key and its RS256 assertion, and `env_key_ok`. The grid's SES sender, FCM push, early access and sandbox env vars
  use it; their copies in `apps/grid` are gone.
- **Self-TLS:** `wisp serve` with `WISP_SANDBOX_SELF_TLS=1` (set by `CreateSpec` when `ProviderMeta.self_tls`) makes a
  P-256 key and a certificate in memory (`x509-cert`'s builder), serves TLS 1.3 only (`tokio-rustls`, aws-lc-rs, the
  versions reqwest already brings), and prints `WISP_SANDBOX_TLS_PIN=sha256:<hex>` once. The host's client trusts only
  that certificate (`wisp_sandbox::pin`: handshake signatures verified, chain, name and dates not). A self-TLS
  provider that gives no pin fails the make: a sandbox is never trusted on first use. The pin is kept as `tlsPin` in
  the machine's data (not a secret).
- **Chunked seed:** `machines.send {chunkBytes}` (clamped to 1–64 MiB; 16 MiB for a BYOC sandbox) sends each part as
  `/<key>/<part>/<index>` and returns each part's chunk count and SHA-256; `sandbox.seed` joins the chunks (at most
  1024 a part, 256 MB in all), checks the hash, and deletes them. A grid box still takes each part whole. A box without
  the chunk route answers 404 on the first chunk, which is said as "update its image".
- **`PR_SET_DUMPABLE`:** a BYOC sandbox's wisp makes itself undumpable on Linux (`wisp_proc::not_dumpable`, in its
  reviewed `sys` module), so an agent's process of the same uid can't ptrace it or read its memory and environ.
- **A sandbox wisp with no claim refuses to start:** the image sets `WISP_SANDBOX=1`; started by hand without
  `WISP_SANDBOX_CLAIM` it would serve an ungated wisp on `0.0.0.0`. A grid box (`WISP_BOX`) is unaffected.
- **The image** is `packaging/sandbox/Dockerfile` (`slim`, `full`), apart from the grid's own image (boxd passes its
  command). Its entrypoint `wisp-sandbox-entry`, started as root, fences off `host.docker.internal`,
  `gateway.docker.internal`, OrbStack's `host.internal`/`host.orb.internal` and `192.168.65.254` when
  `WISP_SANDBOX_BLOCK_HOST=1`, then `setpriv`s to uid 1000 with no capabilities (bounding set cleared) and
  `no_new_privs`. The Docker provider starts a fenced box as root with only `NET_ADMIN`, `SETUID`, `SETGID` and
  `SETPCAP`; an unfenced one as uid 1000. `.github/workflows/sandbox-image.yml` smoke-tests the slim image on each PR
  that changes it and publishes both, multi-arch, after each release and daily: to ghcr.io always, to docker.io and
  public.ecr.aws once their credentials (`DOCKERHUB_TOKEN`, `AWS_ECR_PUBLIC_ROLE_ARN`) are set.

### How wave 3's AWS provider is built

- **`wisp.sandbox-aws`** (`plugins/sandbox-aws/{core,host}`) talks to ECS, EC2, IAM, CloudWatch Logs and STS itself,
  SigV4-signed by `wisp-cloudsign`, through the kernel's `Net`: no AWS CLI, no SDK. `core` builds and reads every
  request (EC2's, IAM's and STS's XML with the workspace's `quick-xml`; no new dependency). `onStartup`, like Docker:
  nothing is sent until an AWS destination is used.
- **Keys:** pasted (`access_key_id`, `secret_access_key`, optional `session_token`: secret fields, in
  `~/.wisp/secrets.json`), or a `profile` from `~/.aws`: static keys, or IAM Identity Center (SSO), whose role keys
  are fetched from the SSO portal with the AWS CLI's cached token and kept in memory until a minute before they expire
  (an expired sign-in says to run `aws sso login`). `detect` offers the first usable profile (or `AWS_PROFILE`) and
  its region. Profiles that assume a role or run a credential process are refused with words, for now. Commercial
  regions only (China, GovCloud and ISO have other endpoints and ARNs).
- **Setup is the pure-API path only**, each step idempotent (a second run, or another computer's, finds what's there):
  the account (`GetCallerIdentity`), cluster `wisp-sandboxes`, execution role `wisp-sandbox-exec-role` (trusted by
  `ecs-tasks.amazonaws.com` only, AWS's `AmazonECSTaskExecutionRolePolicy`), log group `/wisp/sandboxes` (7 days),
  the network, security group `wisp-sandbox-sg` (no ingress) and task definition `wisp-sandbox` (2 vCPU / 4 GB,
  `x86_64` or `arm64`, disk 20–200 GiB, no task role). The network is the destination's `subnets`, else the default
  VPC's default subnets, keeping only those whose route table (their own, else the VPC's main one) sends `0.0.0.0/0`
  to an internet gateway; none left fails setup with the subnets it refused. A region with no default VPC asks for
  `subnets`; wisp doesn't make a VPC. **The CloudFormation Quick-Create link is deferred**: AWS takes a template only
  from S3, which needs a hosted bucket; the same names make a later template and this setup interchangeable.
- **A sandbox:** `checkip.amazonaws.com` gives this computer's public address; the security group opens 4477 to that
  `/32` only, described `wisp-host=<host>`, and revokes this computer's rules for any other address (its address
  moved). `RunTask` (`clientToken` from the sandbox id and its claim hash, so a retry makes no second task) carries
  only `CreateSpec::env()` and the `wisp-*` tags. The host then watches `DescribeTasks` every 2 s until `RUNNING`,
  reads the public IP from `DescribeNetworkInterfaces`, and reads the first `WISP_SANDBOX_TLS_PIN=` line from the
  task's stream (`sb/wisp/<task id>`) with `GetLogEvents`. A task that stops says its `stoppedReason` and last log
  lines; one not up in 240 s is stopped; both stop the task. Its endpoint is `https://<ip>:4477`, its pin the logged one.
- **List, probe, remove:** `ListTasks` (`startedBy=wisp`, running) and `DescribeTasks` with tags; `StopTask` (a task
  already gone is no error). **Teardown** stops this computer's tasks and, when no other computer's run there,
  deregisters the task definitions and deletes the cluster, security group, log group and role (best effort, said in
  the log). The status note says a running sandbox bills by the second until deleted or its deadline.
- **Tested** against a fake AWS (a `Net` answering as each service does): setup made once and found again; a sandbox
  run with nothing secret in any request (the secret key is only ever the signature's key), reached at its public IP
  by its logged pin, the port opened to this computer only and its old address closed; a task that stops; refusals
  (`AccessDenied` is `forbidden`, in AWS's words); `~/.aws` keys and SSO. No AWS account was used: a real run needs
  the owner's keys.

### How wave 3's Google Cloud provider is built

- **`wisp.sandbox-gcp`** (`plugins/sandbox-gcp/{core,host}`) calls Cloud Run v2, IAM, Service Usage and Google's
  OAuth token endpoint itself, through the kernel's `Net`: no SDK, no `gcloud` run. `onStartup`, like the others.
- **Credentials:** a pasted service account key (`service_account_json`, a secret field), traded for an hour's access
  token with `wisp-cloudsign`'s RS256 assertion; or, when the destination says `adc`, gcloud's
  `application_default_credentials.json` (`GOOGLE_APPLICATION_CREDENTIALS` first): a person's refresh token, whose
  calls carry `x-goog-user-project`. Tokens are kept in memory until a minute before they expire. `detect` offers the
  gcloud sign-in with the active configuration's project and region (`[run] region`, else `[compute] region`).
  Other credential types (workload identity federation, impersonation) are refused with words.
- **Setup**, idempotent: Cloud Run and IAM turned on when off (Service Usage's operation polled, up to 5 minutes);
  `wisp-sandbox-runtime` made with no role at all; then `testIamPermissions` checks the caller may act as it (Cloud Run
  refuses to deploy otherwise), saying which role to grant to whom when not. The APIs stay on at teardown.
- **A sandbox** is service `wisp-sb-<id>`: one instance always on (`minInstanceCount` = `maxInstanceCount` = 1,
  `cpuIdle: false`, startup CPU boost), gen2, `timeout: 3600s`, 80 concurrent requests, 2 CPU / 4 GiB unless the
  spec says (rounded to Cloud Run's 1/2/4/6/8 CPUs and their least memory), `invokerIamDisabled` (the box's bearer is
  the lock), as the runtime account, with only `CreateSpec::env()`; `PORT` is Cloud Run's own. Labels carry
  `wisp-managed`/`wisp-host`/`wisp-sandbox` (label-safe); annotations keep the host and the name as written. The host
  polls the service every 3 s until its terminal condition succeeds with a `uri`, which is the endpoint (`*.run.app`,
  the web's CAs: no pin). A failed deploy says Cloud Run's message; it and a timeout (240 s) delete the service.
- **Choices against §6.6:** no `emptyDir` disk volume (Cloud Run's in-container volumes are memory-backed, so it'd
  only move RAM around; the 4 GiB default is the disk). Org-policy checks in `status()` are not done: a policy that
  forbids public ingress or `invokerIamDisabled` fails the create with Google's own words. Past its deadline the box's
  wisp exits and Cloud Run restarts it, which exits again: it stops working but keeps billing a little until wisp
  deletes it (said in the destination's note).
- **Only wisp's own services are touched:** `remove` and `probe` take only a name under
  `projects/<p>/locations/<r>/services/wisp-sb-` of the destination's own project and region.
- **Tested** against a fake Google (a `Net` answering as each API does): setup turning Cloud Run on and making the
  account once; a sandbox made with nothing secret and the key never sent, reached at its `run.app` URI, listed as
  this computer's, deleted (twice: no error), and a foreign service refused; a failed deploy deleted and said; a missing
  `actAs` said with the role; gcloud's sign-in found and billing the project. No Google account was used.

### How wave 3's Azure provider is built

- **`wisp.sandbox-azure`** (`plugins/sandbox-azure/{core,host}`) is §6.5's **Container Instances fallback**, built
  first and alone: `Microsoft.App/sandboxGroups`' data plane (its URL and token audience) is still an open question
  above, so ACI, which ARM documents fully, is what ships now. When the sandbox groups' data plane is documented, it
  comes as a second mode of this plugin (suspend/resume, Azure's own HTTPS), not instead of it.
- **Credentials:** a service principal (`tenant`, `client_id`, `client_secret`, a secret field) traded at Entra ID
  (`login.microsoftonline.com/<tenant>/oauth2/v2.0/token`, client credentials, scope
  `https://management.azure.com/.default`); the token is kept in memory until a minute before it expires, keyed by a
  hash of the secret so a pasted new secret never gets the old one's token. `detect` reads the Azure CLI's
  `azureProfile.json` (`AZURE_CONFIG_DIR` first; it starts with a BOM) and offers its default subscription and tenant;
  the client secret is still pasted. Device-code sign-in (§6.5) and the CLI's own sign-in are left for wave 4. Only
  the public cloud (`management.azure.com`): sovereign clouds are refused by `detect` and not offered.
- **Setup**, idempotent: the subscription read (refused unless `Enabled` or `Warned`), `Microsoft.ContainerInstance`
  registered when it isn't (polled up to 5 minutes), and the resource group (`wisp-sandboxes` unless named) made with a
  `wisp-managed` tag when it isn't there. `bootstrap_state` keeps the subscription, group and region; a destination
  moved to another subscription or group must be set up again (the region may change freely: a group's location is
  its own).
- **A sandbox** is container group `wisp-sb-<id>`: Linux, `restartPolicy: Never`, one container `wisp` with only
  `CreateSpec::env()` (plain `value`s, never `secureValue`: nothing secret is there to hide), 2 CPU / 4 GB unless the
  spec says (rounded up to tenths, 1–4 CPU, 1–16 GB), a public IP with only port 4477, **no `identity`**, tags
  `wisp-managed`/`wisp-host`/`wisp-sandbox`/`wisp-name`. The host polls it every 3 s until it's provisioned and running
  with an IP, then reads the container's log through ARM (`…/containers/wisp/logs`) until the first
  `WISP_SANDBOX_TLS_PIN=` line: the endpoint is `https://<ip>:4477` with that pin. A group that fails (ACI's last
  warning event, like an image that doesn't pull) or stops says why with its log's last lines; it and a timeout
  (300 s) delete the group. Past its deadline the box's wisp exits, the group stops (`Never`) and so does its billing.
- **Choices against §6.5's fallback:** the wisp port is open to the whole internet, not to this computer's `/32` as on
  AWS: a public ACI group has no network security group (only VNet-injected ones do, and they get no public IP). The
  lock is the same as everywhere: the box serves only the pinned certificate's TLS and only to its claimed bearer.
  The default image is `public.ecr.aws/wispagents/sandbox:slim` (ACI's anonymous Docker Hub pulls are throttled).
- **Only wisp's own groups are touched:** `remove` and `probe` take only an id under the destination's own
  `/subscriptions/<s>/resourceGroups/<g>/providers/Microsoft.ContainerInstance/containerGroups/wisp-sb-` (compared
  case-insensitively, as ARM ids are); a list's `nextLink` is followed only when it is ARM's own URL. Teardown deletes
  this computer's groups, then the resource group only when no other computer's sandboxes are left, wisp made it (its
  tag) and it holds nothing but wisp's groups.
- **Tested** against a fake Azure (a `Net` answering as Entra ID and ARM do): setup registering Container Instances
  and making the group once, the token kept; a sandbox made with nothing secret and the client secret sent only to
  sign in, its pin read from its log after a first empty read, listed as this computer's, deleted (twice: no error),
  and a foreign id refused; a group that fails to pull deleted and said; teardown keeping a group that holds something
  else and deleting an empty one; the CLI's profile found. No Azure account was used.

### How wave 3's Vercel provider is built

- **`wisp.sandbox-vercel`** (`plugins/sandbox-vercel/{core,host}`) calls Vercel's REST API (`api.vercel.com`) itself,
  the same routes `@vercel/sandbox` 5.2 calls (read from its published client), through the kernel's `Net`: no SDK,
  no CLI. `onStartup`, like the others.
- **Credentials:** one access token (`token`, a secret field), sent only as the bearer. An optional `team` (its
  `team_…` id, sent as `teamId`, or its slug, sent as `slug`); the token's own account when empty. `detect` offers
  nothing: the Vercel CLI's sign-in is itself a secret, so the token is always pasted.
- **Setup**, idempotent: who the token is and the plan (`/v2/user`, or the team), and the project (`wisp-sandboxes`
  unless named: read by name, made with `POST /v11/projects` when missing). `bootstrap_state` keeps the team, project,
  its id and the plan; another team or project must be set up again. The project stays at teardown (it costs nothing
  and may hold more than wisp's).
- **A sandbox** is `POST /v3/sandboxes` named `wisp-sb-<id>`: only port 4477, `persistent: false`, vCPUs for the spec
  (1/2/4/8, 2 GB each, 2 unless it says), `env` = `CreateSpec::env()` only, tags `wisp-managed`/`wisp-host`/
  `wisp-sandbox`/`wisp-name` (Vercel takes 5 at most), and a `timeout` that ends it at its deadline (at least 5 min,
  at most the plan's cap: 45 min on Hobby, 5 h otherwise; an unknown plan gets 5 h and Vercel's refusal, said). Once
  its session runs, one detached command (`POST /v2/sandboxes/sessions/<s>/cmd`, no `wait`) runs `sh -c`: `wisp` from
  the image when it has one, else this host's exact `wisp-agents` version from npm into `$HOME/.wisp-agents` (no
  sudo; the version is filtered to `[A-Za-z0-9.+-]`), then `exec wisp serve --port 4477`. The endpoint is the route's
  `https://<sub>.vercel.run` (only that suffix is taken: an answer can't point the host elsewhere); Vercel's edge
  serves its TLS, so there is no pin. wisp.sandbox's health wait covers the install. A session that fails or ends as
  it starts says Vercel's status and reason, and the sandbox is deleted.
- **Choices against §6.3:** no image copied into Vercel's registry: the default is Vercel's own
  `vercel/sandbox/universal` (Node 24) and wisp is installed at start (about 20 s more per sandbox; a VCR image with
  `wisp` in it skips that, `image` takes one). No sleep/wake with Drive snapshots yet (`caps.sleep_wake` false). The
  plan guard is the timeout cap and the status line, not a refusal.
- **Only wisp's own sandboxes are touched:** `remove`/`probe` take only `wisp-sb-<lowercase alnum>`, the list asks for
  `namePrefix=wisp-sb-` and keeps only those tagged `wisp-managed`; a list cursor with odd characters isn't sent.
- **Tested** against a fake Vercel: setup reading the plan and making the project once; a sandbox made with nothing
  secret (the token never in a body), wisp started only once its session runs with this version, reached at its
  `vercel.run` route, listed, torn down and probed gone, a foreign name refused; a failed start deleted and said;
  Hobby's 45-minute cap; no setup or a moved team said. No Vercel account was used.

### How wave 3's Cloudflare provider is built

- **`wisp.sandbox-cloudflare`** (`plugins/sandbox-cloudflare/{core,host}`) calls Cloudflare's v4 API itself, in the
  shapes wrangler 4.171 sends (read from its published bundle), through the kernel's `Net`: no wrangler run.
  `onStartup`, like the others. Its manifest reaches only `api.cloudflare.com` and `wisp-sandbox-router.*.workers.dev`.
- **Credentials:** one API token (`api_token`, a secret field). The account is the token's only one, or the named
  `account_id` when it reaches several. `detect` offers nothing (wrangler's sign-in is itself a secret).
- **The router's control secret** (`WISP_ROUTER_SECRET`) is HMAC-SHA256 of the account under the token, made again
  whenever needed and never kept: no secret sits in `bootstrap_state`, and a new token means setting up again (the
  router answers 401, which says so).
- **Setup**, idempotent and in §6.2's order: the account; its `workers.dev` subdomain (none registered yet is said
  with where to pick one); the router Worker uploaded as wrangler does (multipart, `main_module`, two
  `durable_object_namespace` bindings, the secret as a `secret_text` binding, `containers: [{class_name: WispBox}]`,
  and the `new_sqlite_classes` migration `wisp-v1` only while the script doesn't carry that tag) and its
  `workers.dev` route on; the router's `WispBox` namespace; then the container application `wisp-sandbox`
  (`instances: 0`, `max_instances: 20`, the image and instance type, `durable_objects.namespace_id`), changed when the
  destination's image differs. `bootstrap_state` keeps the account, router address, namespace, application and image;
  a router address not of the form `https://wisp-sandbox-router.<sub>.workers.dev` is refused.
- **The router Worker** (`core/src/router.js`, embedded): each sandbox is a `WispBox` Durable Object named by its id,
  holding one container started with `ctx.container.start({env, enableInternet: true})` and a 6-hour inactivity
  timeout; an alarm every 5 minutes ends it at its deadline (with this computer off too). A `WispList` object keeps
  which sandboxes exist (Durable Objects can't be listed). `/sb/<id>/…` goes to that object's `fetch`, which passes it
  to the container's port 4477 minus the prefix; `/_wisp/{create,remove,list,state/<id>}` needs the control secret
  (compared in constant time) and reaches the objects by RPC only, so a sandbox's own traffic can't call them.
- **A sandbox:** `POST <router>/_wisp/create` with its id, host, name, deadline and `CreateSpec::env()` only; the host
  polls `state` until the router says its container runs (60 s), and the endpoint is `<router>/sb/<id>` (Cloudflare's
  TLS: no pin; wisp.sandbox's health wait covers the image pull). A container that stops as it starts is ended and
  said. **wisp.sandbox's transport keeps an endpoint's path** for this (`http::target`; `endpoint_refusal` takes only
  plain path segments: no query, fragment, `%`, `.` or `..`).
- **Choices against §6.2:** the application uses the `default` scheduling policy, which pulls a public Docker Hub image
  as §6.2 says; wrangler now calls it legacy and moves Durable Object containers to the `durable_object` policy, which
  only takes a digest-pinned image in Cloudflare's own registry. Moving there means copying the image into
  `registry.cloudflare.com` at setup (a follow-up, with `refresh_image`). The container size is the application's
  (`instance_type`, `standard-3` unless named), not per sandbox. No sleep/wake (disk is gone when a container stops).
  The default image waits on the Docker Hub push (`DOCKERHUB_USERNAME`/`DOCKERHUB_TOKEN`).
- **Only wisp's own sandboxes are touched:** ids are lowercase alphanumerics both in the host and in the router.
  Teardown ends this computer's sandboxes, then, when no other computer's are left, deletes the application and the
  router (its Durable Objects with it).
- **Tested** against a fake Cloudflare that is also the router: setup in order (router before namespace before
  application), once (no second application, the migration sent once), the router's secret made from the token and
  never kept; a sandbox started through the router only, with the token never in a body, listed, refused for a foreign
  id, removed and probed gone; a container that stops as it starts ended and said; a changed token and a forged router
  address said; teardown keeping the application while another computer's sandbox is left. `router.js` passes
  `node --check`; it hasn't run on Cloudflare yet. No Cloudflare account was used.

### How Docker Sandboxes (`wisp.sandbox-sbx`) is built

Added by the owner on 2026-12-08: a second local provider beside plain Docker (which stays, for every computer sbx
doesn't run on), built after reading sbx 0.55's real output on this Mac.

- **What it is:** [Docker Sandboxes](https://docs.docker.com/ai/sandboxes/) (`sbx`) runs each sandbox as a microVM
  with its own kernel (macOS 14+ on Apple Silicon, Windows 11, Ubuntu 24.04+), so unlike Docker Desktop's shared VM a
  sandbox is isolated from this computer and from other sandboxes. It needs a Docker sign-in (`sbx login`) and a
  global network policy chosen once (`sbx policy init balanced`, Docker's suggestion). wisp never runs either: they're
  the user's (an agreement to accept, a machine-wide policy). Status says which is missing.
- **Through the `sbx` CLI** (`Proc`, `proc:exec{bin:sbx}` and `proc:spawn{bin:sbx}`): sbx has no documented local API.
  `ls`, `inspect` and `port ls` print JSON; errors are `error: …` and `try: …` on stderr, exit 1.
- **A sandbox:** `sbx create <agent> --name wisp-<host>-<id> --publish 127.0.0.1:<port>:4477 --skills off
  --static-mcp none --no-input` (Docker's `claude` kit unless the destination names another agent kit; `-t` for an
  image of the user's). No workspace, no skills store and no MCP server of this computer's goes in. sbx has no labels,
  so the name carries `wisp-host` and `wisp-sandbox`. wisp picks the loopback port itself: sbx keeps a given port
  across a restart and changes one it picked.
- **Its wisp:** the kits have no node and no wisp, so the sandbox fetches this wisp's own release once
  (`wisp-agents@<version>-linux-<arch>` from npm, what `npm install` would fetch; the image's own `wisp` when it's the
  same version), then serves it.
- **Kept running by a session:** a Docker Sandbox runs only while an `sbx exec` session is open (about 25 s after the
  last one ends, sbx stops it, and a process left running inside stops with it). So `wisp serve` *is* that session:
  `sbx exec -e <spec env> <name> sh -c 'exec wisp serve'`, started detached from this wisp, so the sandbox outlives a
  restart of this wisp as a Docker container does. `sbx rm` ends both. At its deadline the box's wisp exits, the
  session ends and sbx stops the sandbox.
- **Stopped is gone:** the claim and bearer live only in the box wisp's memory, so a stopped sandbox (its deadline,
  this computer restarted) can't be claimed again: `probe` and `list` say gone, and wisp.sandbox offers to delete it.
  No sleep/wake.
- **Nothing secret in an argv:** the session's `-e` holds only `CreateSpec::env()` and `WISP_PORT`, as Docker's `-e`
  does. Its process list shows them.
- **Tested** against a fake `sbx` (`SimProc`): create, then fetch, then a detached session with only the spec env;
  a sandbox whose wisp can't be fetched removed and no session left; sbx's own words on a failed create; `ls` as sbx
  0.55 prints it, foreign names never listed, probed or removed; teardown only this computer's; status naming a
  missing sign-in, policy or sbx. **Run once on real sbx 0.55** on this Mac through the provider's own code: ready
  status, a `claude` kit sandbox made, the release fetched, `wisp serve` answering on its loopback port after its
  starter exited and past sbx's idle stop, listed and probed running, then torn down with its session ended. The
  released wisp in it (alpha.31) predates the sandbox gate and answers 403, so the claim waits on the next release.

### How wave 4 is built (first part: everything but the GUI)

The GUI (Settings' destinations, New task's Sandbox pill) waits on the owner's pick among the mocks in
`design/mockups/sandbox-destinations.html` (A, B, C; screenshots beside it), as every redesign does (D-0056). The rest
needs no mock and lands first:

- **`/sandbox @<dest> …` is read once, by wisp.sandbox:** `sandbox.start` and `sandbox.launch` take a prompt that
  starts with `@<name>` (a destination's name, or `grid`) as naming its destination, unless the launch names one
  already. New task, the TUI, the generated CLI and an agent's tool all reach it the same way; `@` followed by anything
  else (an address, `@` alone) stays the prompt's.
- **CLI:** `wisp sandbox dest ls | providers | add NAME PROVIDER [key=value…] | setup | refresh | test | default
  NAME|grid|- | rm NAME [--yes] [--prune]`. `add` refuses a key written as `key=value` (it would stay in the shell's
  history): each of the provider's secret fields is typed at a prompt that doesn't echo, or piped in (`KEY=value`
  lines, or the one key's value alone). What `detect` found (a profile, a project) fills in what wasn't typed. `--yes`
  on `add` sets it up at once; on `rm` it deletes its sandboxes too, and `--prune` takes away what its setup made.
- **TUI:** `/sandbox [@destination] what to do` on New task starts a launch (`sandbox.start`, a launch id of its own
  each time); the destination picker follows the GUI's pick.
- **`wisp.yml`:** the `sandbox_destination` kind (`sandbox_destinations:`): `provider`, `config` (the provider's
  non-secret fields), `secrets` (each `${secret:NAME}` only: a key written out, or one under `config`, is refused
  before anything runs), `agents`, `maxSandboxes`, `maxLifetimeHours`. Applied through `sandbox.dest.add` and
  `sandbox.dest.remove`, so agents can't apply one. The references are kept beside the config (`refs`, names only), so
  `wisp export` gives back `${secret:NAME}` and a plan of the same file is unchanged; a key dropped from `secrets` is
  taken out of secrets.json. The kind is sensitive; the plan says a new destination bills the account and names an
  image change (`wisp_apply_requires_confirmation_when_a_destinations_image_changes`). The default destination is the
  `sandbox.defaultDestination` setting, declared as any setting is.
- **Run for real** on a scratch wisp with sbx: `dest providers` (sbx found), `add`/`setup`/`test`/`default`/`ls`/`rm`;
  an AWS destination's keys piped in landed in secrets.json only (never `wisp.db`) and left with `rm`; `wisp.yml`
  plan, apply, export, re-plan unchanged, an image change named, a literal key refused; `wisp sandbox launch "@nope …"`
  refused by name and `"@mac …"` routed to the sbx destination.

### How wave 4 is built (second part: the GUI and the TUI's pick, mock A)

The owner picked mock A (2026-12-08): rows like Connectors, Add in a dialog, the Sandbox pill naming its destination.

- **Settings → Sandboxes → Destinations** (`plugins/sandbox/ui/src/Destinations.tsx`): first the switch for
  `sandbox.byoc` (*Sandboxes on your own accounts*; Settings' search sends its hit to this pane, and the server's "turn
  it on" names it), then, while it's on: the wisp Grid's row while this computer is signed in to one that makes sandboxes, then one row per destination
  (its provider's mark, its name, a Default chip, provider · where · `n of max running`), **Set up** on one not set up,
  and ⋯ for Set up again, Refresh image, Test, Make default (or stop being it) and Remove…. Make default and Remove
  show at once and come back with why when refused; what Set up, Refresh and Test answer shows on the row, never only
  in a toast. Remove asks first, says how many sandboxes go with it, and offers taking away what its setup made.
- **Add destination** (`AddDestination.tsx`): the providers as tiles (what `detect` found on this computer first,
  with what it found), then its name (the server's own rule, said before it's sent) and its fields, keys as password
  fields that go out once in `sandbox.dest.add` and are dropped from the dialog once saved; Make a key when the
  provider takes one; then Set up shows its steps. Back leaves nothing picked and nothing typed.
- **New task:** `LaunchTargetDef` gains `choices`, `choicesTitle` and `choose` (additive, `@wisp/shell`): Run on lists a
  plugin's place's choices under their own heading, and a pick picks both. wisp.sandbox lists the grid and each
  destination under "Run the sandbox on" (default, `2 of 5`, not set up, its provider off; one that can't take a
  sandbox is listed, not picked), and the pill reads "Sandbox · aws-work". The pick goes as the launch's
  `destination` unless the prompt names its own (`@name …`). Only a handle loads with the first screen (`pick.ts`); the
  rows and their words load after it (`pick-load.ts`), and so do Run on's "Run the sandbox on" rows
  (`where-choices.ts`). What is left still took the desktop first screen to 173.3 KB br on a main 55 B under its 173
  KB ratchet: ADR-0194 raises it to 174 KB until its named cut lands.
- **TUI:** Ctrl-K's `/sandbox` scope (and `/sandbox` alone on New task) lists the same rows; the pick is kept, New
  task's page names it, and `/sandbox …` sends it unless the prompt names its own.
- **Run for real** in Chrome on a scratch wisp with Docker Sandboxes: the group (dark and light, 390 px), Add →
  Docker Sandboxes → Set up's two real steps, Test's answer on the row, Remove, and a New task sent with Run on's pick
  reaching the server as `destination: "sbx"`.

### The phone starts sandboxes too (owner 2026-12-08)

The owner: the phone runs tasks in sandboxes. You set destinations up on your computer or your grid, and the phone
starts them there as you would on that machine. Setup stays where the keys are; the phone picks and starts.

- **Through a computer (this PR).** The phone reaches a computer through the grid or SSH, and New task's `/sandbox …`
  already went there: the computer made the sandbox. But the task runs on the sandbox's own peer, which the phone never
  had, so it opened on "This task isn't here" and never listed. Now:
  - `followSandboxes` (`mobile/web/src/peers.ts`) adds each computer's sandbox machines (its `machines_peer` rows with
    `data.sandbox`, read by key: the synced row's own `id` is the bare machine id, the key's prefix is the computer
    that keeps it) as peers, reached through that computer: its transport with `/api/peer/<machine>` appended
    (`bridgeTransport`'s `via`), the computer's link and token. The desktop app's `followMachines` does the same on its
    own wisp. Only sandboxes: a computer's other machines are computers the phone saves for itself. A row that goes
    lets its peer go.
  - The phone syncs only the Current computer (`watchCoreTopics`' `onlyHome`). It now also watches the sandboxes that
    computer keeps (`sandboxesOf`), and the list's one-computer filter keeps their tasks (`MachineRef.of`).
  - The task's details say Sandbox (and the desktop's too: they read only the row's own machine, which a row from
    another wisp never has; `runs-on.ts`). The TUI names a sandbox *Sandbox · sbx* in `/machine`, its sidebar and its
    status bar.
  - Run for real: an iPhone 17 simulator on a local `wisp-grid dev`, the Mac's dev wisp added to it, `/sandbox …` sent
    from the phone: made on sbx, listed under the Mac with the Sandbox pill, opened with Claude's answer from the box.
- **On the grid (its own PR).** A personal grid box ran the box set, without `wisp.machines`, so it neither made nor
  followed a sandbox. Now:
  - With `sandbox.byoc` on, a person's box (`WISP_BOX=1`, not a hub, not a BYOC sandbox) runs `HubPlugins` (ADR-0148
    §8: machines, people still denied `machines:*`), so its sandbox plugin keeps the sandboxes it makes as peers and
    the phone follows them through the box as through a computer (`crates/wisp/src/own_box.rs`). Off: the box set, as
    before.
  - Its person gets the `box:sandboxes` capability set: the box set without the `machines:*` deny, as a hub's owner
    gets `hub:owner` (the box's machines are its own sandboxes; a box never syncs a laptop). With the plain `box` set,
    the sandbox plugin's own `machines.update` on the new sandbox was refused, so no launch got past making it. The
    sets that mean "the person at wisp" (`user:full`, `box`) take it too: lifting a cap, answering a guard or a setup
    card, the browser pairing, the harness's guard.
  - A plugin set is chosen at start, so turning the switch either way in a box restarts it: its settings backend
    (`RestartOn`) sees the change, lets the reply leave (1.5 s), stops wisp cleanly and exits 75 (`EX_TEMPFAIL`).
    The grid's hostd reads that exit as "start me again now" (`asks_restart`), not as a crash: no crash mark, no
    waiting for the next request.
  - Only cloud destinations in a box: `sandbox-docker` and `sandbox-sbx` are off in both the box and hub sets (they
    need this computer's Docker). Their keys are typed in the box's Settings → Sandboxes from the desktop app or the
    browser, never on the phone.
  - The grid's own sandboxes from a personal box: the grid's sandbox routes take the `Box` credential from any
    account's box (only a hub's before), and the sandbox is the box owner's, counted against their cap. A sandbox
    still never makes one (its credential is not a `Box` one).
  - Run for real on a local `wisp-grid dev`: with the switch on the person's box starts with `wisp.machines` (no Docker
    or sbx); turning it off restarts it by itself on the box set, back on restarts it with machines again;
    `sandbox.launch` from the box makes a grid sandbox under that person (1 of their 10), kept as its machine, online.
