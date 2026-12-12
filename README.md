# Falcon

A local, read-only developer workspace with a React/TypeScript web UI and a Rust
HTTP server. Jira, Linear, and GitHub stay authoritative; SQLite holds cached
source data, observations, configuration, favorites, and saved views.

## Run

Requires a recent Rust toolchain, Bun, a browser, and GitHub CLI (`gh`).

```sh
gh auth login
bun install --cwd web
bun run --cwd web build
cargo run -p falcon
```

Falcon serves the built UI at **http://127.0.0.1:4317** and opens your browser.
Use `cargo run -p falcon -- --no-open` to start without opening a tab.
The server binds only to loopback. All source access, including `gh`, happens
in Rust; credential values never enter the browser.

`FALCON_PORT` changes the local port. `FALCON_WEB_DIR` overrides the static asset
directory (defaults to this checkout's `web/dist`). To distribute a release,
ship `target/release/falcon` with the built `web/dist` directory and set
`FALCON_WEB_DIR` to its location.

### Frontend development

The root `justfile` provides shortcuts: `just install`, `just run`, `just build`,
`just fmt`, and `just check`. Run `just` to list all recipes. For hot reload,
run `just run --no-open` and `just dev` in separate terminals. Before running
browser tests, use `just install-browser` or set `FALCON_BROWSER` to an installed
Chromium executable. `just test` runs Rust tests; `just test-web` builds the app
and runs browser tests.

After the initial build, run the Rust server with `--no-open` in one terminal and
`bun run --cwd web dev` in another. Vite serves **http://127.0.0.1:5173** and proxies
`/api` to the local server. Hot reload applies to frontend changes.

### Synthetic workspaces

```sh
just demo
```

Each invocation creates a fresh SQLite database under `target/demo-runs/` and
starts the real server/UI with GitHub, Jira, and Linear data. No authentication
is needed. The demo ignores `FALCON_DATA_DIR`; it never seeds your normal database.
The **DEMO** badge identifies synthetic workspaces. Live refresh, connection checks,
and discovery are blocked, including after reopening the same database.

The bundled scenario includes cross-service ticket/PR dependencies, PR stacks,
cycles, unresolved references, CI failures, releases, package ownership, and
synthetic observation history for Metrics. Open the **Cross-service dependencies**
saved view to focus on the hand-authored dependency lab without generated filler.

Use `just demo --scale 0` for only the dependency lab, or
`just demo --seed 7 --scale 3 --at 2026-11-17` for a repeatable larger dataset.
For hot reload, run `just demo --no-open` alongside `just dev`. `FALCON_PORT`
selects another port for concurrent servers; Vite's default proxy targets 4317.
Databases are retained for inspection; restarting `just demo` always creates a new one.

The Rust seeder and editable scenario definitions live in [`crates/demo`](crates/demo/README.md).
Use `just seed` to create a database without starting the server.

### Connect live sources

Open **Settings** and use the GitHub, Jira, and Linear sections to opt in to
repositories (`owner/repository`), Jira project keys, and Linear team keys.
Use **Check connection** to verify authentication and **Add repositories/projects/teams** to
pick accessible repositories/projects/teams, or enter their keys directly.
Discovery only reads metadata; nothing is included until you select it and apply.
Empty lists fetch nothing. In Settings, enable Jira or Linear and enter your API
token directly (Jira also needs the site URL and Atlassian email). **Save credentials**
takes effect immediately, independently of Apply; **Check connection** verifies it.
On Unix, credentials are stored in owner-only files in the local data directory's
`credentials/` folder, outside the database and settings exports. Jira credentials
are used only for the saved site. **Forget credentials** removes the local copy;
configured environment variables are used when no matching local token exists.
Environment variables also work on platforms without private credential file support.
Tokens are not stored in configuration. GitHub uses the existing CLI identity.

Developer mappings accept GitHub logins, Jira account IDs, and Linear user UUIDs.
Switching developers only filters the view; it never switches credentials.

### Settings

Settings is a workspace page. Each tab has a direct link (for example,
`#/settings/github`); switching tabs keeps your draft until you apply or discard it.
Use **Cmd/Ctrl+K** to find settings by task (for example, `database path` or
`release branch`). **Add GitHub repository** accepts `owner/name` or a GitHub
URL; **Remove GitHub repository** searches tracked repositories. These commands
save directly from workspace pages and edit the current draft inside Settings.

- **GitHub / Jira / Linear:** searchable scope tables with 25 rows per page,
  Included/Available/Failed filters, GitHub organization filtering, and bulk
  include/exclude across matching loaded results. Paste newline/comma-separated
  identifiers to add many scopes. Release-branch overrides live in repository
  rows. **Find repositories/projects/teams** scans successive pages automatically.
  Search or select while it runs; **Resume scan** retries an interrupted page
  without clearing earlier results or draft selections.
- **Developers:** searchable, paginated profiles with bulk removal and JSON-array
  import (`name`, `github`, `jira`, `linear`). Identity searches are bounded;
  Linear offers further pages. Shared identity mappings are highlighted. Rename
  and removal update saved-view references, including bulk removal.
- **Saved views:** create, rename, delete, and choose a startup default. Choose
  “Resume last view” to preserve the previous session's active filters.
- **Storage & sync:** searchable per-scope jobs, last success, errors, targeted
  refresh, full refresh, and retry-failed actions across all three providers.
  **Automatic GitHub updates** is enabled by default and saved immediately,
  outside the settings draft. Startup and newly applied repositories automatically
  queue missing PRs, stable releases, the upcoming candidate, deployments, and
  advisories. History has no record-count cap: small, independently checkpointed
  jobs backfill older data and resume after restart. PR comments, reviews, review
  timelines, and checks are fetched separately from discovery; release inspection
  yields between trees, blobs, and comparison/commit pages. Component progress and
  errors are expandable in Storage & sync. Retry resumes incomplete components;
  Full refresh restarts reconciliation without clearing cached evidence first.
  Completed reconciliation removes records no longer returned by the source.
  PR deltas use a five-minute overlap and open PR details are repolled independently;
  releases/deployments/candidates run every five minutes and advisories every fifteen
  minutes when due. Daily list reconciliation catches older edits and deletions;
  release refs are re-resolved during hourly detail checks. Intervals are minimums,
  subject to queue load and GitHub quotas. Conditional requests reuse unchanged
  responses; immutable trees/blobs are cached by object SHA. Transient 5xx requests
  retry with backoff/jitter; failed list batches shrink and quotas pause retries.
  Turning automatic updates off pauses future GitHub jobs; the current batch finishes.
  **Gradual Jira / Linear refresh** remains opt-in: one incremental ticket scope
  every 30 seconds while idle. Both switches survive restart and demo workspaces
  never contact live providers.
- **Advanced:** paste/import configuration JSON or export/copy the current draft.
  `config.example.json` remains available as an import example.

Edits stay in an isolated draft. **Apply** validates and atomically saves settings,
preferences, and the scope-filtered cache. **Discard changes** resets unapplied edits.
Removing a scope immediately removes its items from the current view/cache;
historical observations remain stored. Apply remains available during refresh:
results for removed scopes or changed source connections are discarded, and
completed jobs are merged into current settings rather than restoring an old draft.
Changing only a release branch retains PRs, their incremental cursor, published
release inventories, advisories, and deployments. Only the upcoming candidate is
reset to **Not fetched**, including its included-work, inventory and dependent
calculations. A running old-branch job may still publish PRs and independent
delivery components, but its candidate patch is discarded and the job is
  **Partial** for that run. Automatic updates queue the current candidate;
  Refresh also starts it immediately.
Restoring the original branch does not restore a running job's revoked candidate
publication; only a newly started job can publish the candidate again.
Connection/discovery requests run in the background against the draft settings.
Use Cmd/Ctrl+K and search **Settings:** to open any section directly.
Drafts carry a revision; concurrent changes from another tab produce a conflict
instead of silently overwriting newer settings.

The state API publishes four complete, independently versioned domains:
`settings` (config, preferences, database, environment), `data` (snapshot),
`delivery` (derived-report invalidation), and `refresh` (jobs, status, syncing,
background-refresh switch). Each domain carries a persisted server `epoch` and
its own `revision`; compare the pair lexicographically. Restart advances the epoch,
so reconnects accept reset revisions and reject delayed pre-restart responses.
Settings drafts submit both `settings.epoch` and `settings.revision`; refresh
progress does not invalidate drafts.
Preference saves return only `settings`. SSE `progress` events contain complete
changed domains in the same shape as GET `/api/state`, not unversioned field
patches. The UI reconciles every response/event at one reducer boundary, accepting
newer domains independently of request order and preserving early SSE updates
until the initial GET supplies the remaining domains.

The SQLite database uses the OS application data directory. Override it with
`FALCON_DATA_DIR`. `cargo run -p falcon -- --check` checks storage and configuration
without starting the server. Source data in the cache is unencrypted local data.

## Interaction

- Kanban, list, and graph share search, developer, scope, favorites, and completion filters.
- The work toolbar puts developer, scope, favorites, and completion under **Filters**;
  **Display** controls grouping, ordering, ticket/PR perspective, and a compact layout
  remembered in this browser and shared by tables across the workspace. Other tables
  use the shared toolbar and expose the same compact layout through **Display**,
  alongside grouping and ordering where supported. Settings collection filters
  also use the shared **Filters** menu. Active filters
  remain visible and can be cleared together.
  Related work starts collapsed in cards and lists; expand it to inspect individual items.
- Press `/` outside an input or dialog to focus work filtering. `Ctrl/Cmd+K` opens
  the global command palette. A compact summary and matching-item count keep the
  queue's scope visible without dashboard panels above the work.
- Work search supports `source:GitHub`, `scope:"owner/repo"` (or `repo:`),
  `status:Review`, `kind:pr`, `dev:"Alex Morgan"`, `author:login`,
  `reviewer:login`, `requested:login`, `ci:failed`, and
  `is:draft|ready|open|closed|favorite` (choose one value per term).
  Terms combine with AND; uppercase `OR` separates alternatives; `-` excludes
  a term and double quotes preserve phrases. Suggestions complete fields and
  configured scopes/developers; removable chips show active terms and filters.
  Structured search applies to work records; hierarchy entries use plain text.
  Toolbar filters still apply, including **Show completed** for closed PRs.
- Developer avatars show up to five profiles, keeping the selection visible;
  **More** opens a searchable picker. Large scope/developer dropdowns also have
  search and bounded results. With a developer selected, GitHub cards
  identify author, reviewer, and review-requested roles. Service-colored edges
  distinguish GitHub, Jira, and Linear; clicking a card's surface opens it.
- Falcon starts with neutral graphite surfaces and Gruvbox accents. Object chips
  open the corresponding record or source; known issue keys in descriptions and
  comments link to work details. The sun/moon control switches brightness
  and remembers the choice in this browser, including existing preferences.
  Palette tokens in `web/src/themes.css` are shared by controls, charts and
  graph canvases. Workspace geometry is independent of the selected palette.
- Work queries return pages of 100 entries; **Previous/Next work page** navigates
  them. Summary totals cover all matches, while columns and graphs show the current
  page. Hierarchy entries remain incrementally rendered with **Show 100 more**.
  Current item descriptions, comments, and raw records load only when opened.
- **Refresh this item** in the current detail header fetches just that GitHub PR,
  Jira issue, or Linear issue in the background. The open detail updates when it
  completes. Item jobs have their own status and never advance the scope's
  incremental cursor. Missing, moved, or inaccessible items retain their cached
  record and show an error; refresh the scope to reconcile. Historical details
  remain fixed. Refresh controls wait for any running refresh to finish.
- Ticket-first / PR-first perspectives nest explicitly linked implementation work.
- Click an entry for its rendered Markdown/HTML description, comments, checks,
  source record, relationships, and evidence. **Open full page** expands the
  preview into a shareable detail route; PRs link to their repository page.
- Pages stay within the viewport. Kanban columns scroll independently; list,
  graph, detail, and delivery content use their own bounded areas.
- Cmd/Ctrl+K searches work and exposes view, developer, refresh, configuration,
  perspective, completion, favorites, and hierarchy commands. Arrow keys select;
  Enter executes; Escape closes dialogs. Detail panels have shareable hash URLs
  and browser back/forward support. Graph views support pan, zoom, and a minimap.
- Saved views persist locally. **Favorites only** is a quick work filter;
  favorites never write to source systems.
- Saving a view captures the displayed view mode, including URL overrides.
  A failed save keeps the dialog and name available for retry. Palette work
  searches always open current items; metric drilldowns retain their historical
  observation context.
- **Overview** combines the dashboard and Items browser in one workspace. It
  opens at merged work across services. Use **Services → All scopes → All items**
  breadcrumbs to move up or down, or click a work card's scope to browse its
  repository/project/team. GitHub scopes also expose releases, environments,
  deployment attempts, and security advisories; releases drill into included
  work and dependency versions. Every level shares Kanban, List, and Graph.
  Work keeps its favorites, developer filters, grouping, sorting, ticket/PR
  perspective, and source-backed blocker calculations within the selected level.
  Repository previews and full detail pages remain available.
  Developer, favorites, completion, grouping, and ordering controls apply to
  work items. Other hierarchy entries remain visible, grouped by category and ordered
  by name; text and kind filters apply to the current hierarchy level.
- **Metrics** has Overview, Developer, Source, Scope, Status, and CI tabs with
  trend charts and observation comparisons. Filter by date range (up to 366 days),
  service, scope, status, work type, and text using compact dropdowns
  and inline search, styled like Overview. The date menu offers quick presets
  and a custom-range dialog. Page filters and tabs are shareable in the URL.
  The sidebar developer selection follows you across Work, Metrics, and repository
  work lists. Clearing page filters keeps that selection; choose **All developers**
  in the sidebar to clear it. Repository release and deployment evidence stays complete.
  Only content below the tabs and filter bar scrolls.
- **Metrics → Pull requests** shows source-timestamp opened, closed (including
  merged), and merged counts; additions/deletions by PR, author/developer, and
  repository; and observed draft, in-review, and ready-to-merge hours. GitHub's
  `CLEAN` merge state identifies ready-to-merge work. Durations integrate all
  retained refreshes, including intraday observations, and are clipped to the
  date range. They are estimates, with no inference before the first or after
  the last observation. Failed repository observations contribute no durations.
  Counts cover retained fetched PRs, not all source activity. Line counts are
  latest observed diff sizes, not cumulative committed lines or productivity.
  Old records without new source fields show missing coverage; refresh to obtain
  timestamps, reviews, and diff sizes. No database migration is required.
- Trends use the last retained refresh per UTC day. Comparisons use the last
  observation before the range, or the first in-range observation when two or
  more exist. Missing history stays unavailable; it is never treated as zero.
  Counts describe fetched work, not throughput or complete source activity.
  Current opted-in scopes and developer mappings apply to all historical points;
  developer groups can overlap. Drill-downs show the actual selected observation,
  including in full-page work details. Blockers use the work board's rules.
- Detail routes (`#/items/<encoded-id>`, `#/repos/<encoded-name>?tab=Releases`)
  and metric selections support reload and browser back/forward navigation.
  `#/work` is the merged landing page. `#/work?level=services` and
  `#/work?level=scopes` open the aggregate hierarchy levels; deeper trails and
  view selections are URL-backed. The separate `#/browse` page has been removed.
- Deployment and dependency links use stable identities rather than result-list
  positions. Older index-based hierarchy links must be reopened from their parent
  level. Existing cached deployments without source IDs remain readable, using
  their immutable fields as identity until refreshed.
- Each release/candidate inspection resolves its head and baseline refs once,
  before inventory and included-work reads. The frozen SHAs are checkpointed with
  continuation state and survive restart. Comparisons use those immutable SHAs,
  including the adjacent published-release baseline. Ref resolution is separate
  from inventory evidence: an inventory failure retains its original commit and
  dependencies while comparisons can still use the newly resolved commit. A
  resolution failure never falls back to a cached commit for comparisons.
  Release records now include `resolved_commit` evidence; API consumers must
  distinguish this from `inventory.value.commit`, which describes that inventory.

## Relationship declarations

Use one declaration per line in descriptions or fetched comments:

```text
implements: ENG-123
depends-on: ENG-456
depends-on: owner/repository#42
depends-on: owner/repository#43 @merged
depends-on: owner/repository#44 @merged(default)
depends-on: owner/repository#45 @deployed(staging)
```

`@merged` accepts a PR merged into any branch; `@merged(default)` also checks
the PR base against the repository default branch observed during PR refresh.
`@deployed(name)` checks successful GitHub deployments in the PR's repository
for that environment (case-insensitive). The deployed SHA must equal or have
the PR head or merged commit among its latest 100 observed commits. All deployment
history is backfilled; if ancestry is unavailable, only exact SHA
matches count. Missing evidence and unknown `@` conditions stay blocked.
Repeat the declaration on separate lines to require multiple conditions.

Targets may be known keys, URLs, or canonical IDs. Unresolved targets remain
visible references and are never fetched automatically. Ordinary references
mean **related**, not blocked or implemented. Explicit `implements` connects
tickets and PRs for nesting. Jira native blocking links are also imported.
Dependency constraints are shown separately from workflow status; unknown
targets remain unresolved. On the first start with this relationship format,
Falcon discards the previous snapshot, sync jobs, and observation history.
Configuration and preferences are retained; automatic GitHub updates rebuild its
cache, while ticket sources can be refreshed manually or through their opt-in switch.

Ordinary HTTP(S) references use complete URL tokens, including Markdown links
and autolinks. Paths, queries, percent encoding, and case must match a known
alias exactly; fragments identify the same item. A longer ID, extra path segment,
different query, or different host does not identify the shorter URL. Keys inside
URL tokens are not separate references. Textual keys retain case-sensitive word
boundaries. Bare URLs exclude terminal prose punctuation (`.,;:!?`); use a
Markdown link, autolink, or percent encoding when that punctuation is part of the
URL. Declaration targets remain exact, whitespace-delimited aliases.
Apostrophes inside URLs are literal unless the URL is enclosed in single quotes.

## Delivery and security

GitHub PR entries show check summaries and GitHub's merge state. Release
inspection reads Git trees/blobs through `gh`, never checks out or executes
repository code. Published, non-prerelease releases are compared to their
adjacent predecessor; the default branch is the upcoming candidate. There is
no version prediction and no Dependabot update-PR-specific functionality.
Use **Settings → GitHub → Release branches** to override the default branch used
for upcoming releases. The corresponding JSON field is `release_branches`, such
as `{"owner/repo": "release"}`.

Dependency evidence supports:

- Bun/TypeScript: `package.json`, text `bun.lock` (JSONC/JSON5).
- Rust: `Cargo.toml`, `Cargo.lock`.
- Python: `pyproject.toml`, `uv.lock`, `poetry.lock`, `requirements.txt`.
- Git submodules: `.gitmodules` identity hints and gitlink pinned commits.

Dependabot alert collection follows GitHub’s `after` cursor. It requires alerts
to be enabled and readable on that repository. A denied or disabled feed is
unavailable evidence, not an empty list. Falcon does not use repository webhooks
or require `admin:repo_hook` for its other GitHub reads.

Dependabot security advisories are matched against resolved package versions
at release commits. Advisory matching, internal ownership, and dependency changes
share ecosystem-scoped package identities. Python (`pip`) names follow PEP 503:
case is ignored and each run of `-`, `_`, or `.` becomes one `-`. Other ecosystem
names retain their exact spelling; source names remain visible in evidence.
Equivalent Python spellings do not produce added/removed dependencies, and every
observed version of the same identity is considered for exposure.
Dismissal is not a fix. Missing packages, unsupported ranges,
and unresolved constraints produce **Unknown**. “Unaffected” means observed
versions do not match that advisory, not that the whole release is secure.
Unresolved declarations are covered only by resolutions in the same package
directory; unmatched declarations retain unknown coverage. The UI distinguishes upstream patches from the first verified
unaffected repository release after a known affected release in fetched history.
Deployment matching requires an exact release commit and displays the latest
reported attempt, not a claim about what is currently serving traffic.

Delivery reads are independent typed observations for advisories, deployments,
published releases, and the upcoming candidate. A failed component retains its
last successful value with an explicit error and last-success timestamp. A
successful empty read clears that component; a component not requested is left
unchanged. Never-fetched and first-fetch failures are unavailable, not fresh empty
results. Repository pages and hierarchy entries expose these states, including
cached evidence and its provenance.

Each release also has independent inventory and included-work evidence. Inventories
contain their resolved commit, dependencies, and package identities. Commit/tree/blob
errors, parse failures, truncation, unsupported binary lockfiles, and inspection
limits fail the inventory as a unit; prior evidence is retained, never replaced by
an authoritative empty inventory. Only fresh successful inventories are reusable,
and only after resolving the same commit SHA. Failed/stale inventory or advisory
reads cannot claim verified unaffected exposure or a fix. Dependency changes are
unavailable (`null`), rather than an empty successful comparison, without fresh
inventories and collection baselines. A missing comparison baseline is not requested;
its included-work evidence stays unchanged (initially not fetched).

Scope jobs report **Partial** when work succeeds but delivery evidence has errors.
Their work cursor advances, and successful work observations remain usable by
metrics. Ordinary work-only refreshes do not erase delivery errors; **Retry incomplete
(full)** retries delivery as well as work. Item-only jobs report their own read outcome.

## Current boundaries

This is an initial working implementation, with explicit coverage limits:

- Latest 200 PRs, latest 20 stable published releases, latest 50 deployments;
  release comparisons may be truncated by GitHub. Notes expose partial data.
- Refresh uses a fair, bounded queue with at most four repository/project/team
  jobs in flight. Normal refresh updates work incrementally from the last successful
  run, with an overlap window; GitHub also re-reads its open-PR window for CI changes.
  Jira overlaps the preceding UTC date to tolerate source timezone differences.
  Failed scopes retain their cache and cursor. An incremental GitHub result reaching
  200 PRs fails explicitly and requires a full refresh rather than advancing its cursor.
- **Full refresh** reconciles each selected scope from its source window (including
  deleted/moved tickets) and, for GitHub, updates delivery/security. Normal refresh
  retains existing delivery data; it does not fetch it initially. Successful dependency
  inventories are reused only when the resolved commit SHA matches. Full refreshes
  can still be expensive on release-heavy repositories. One exception to work-only
  incremental sync: if a cached `@deployed(...)` dependency targets a known PR in
  the selected repository, its scope refresh also checks deployments. It reads one
  page (latest 50), rechecks statuses even for unchanged SHAs, and reuses known
  commit history by SHA. This does not fetch releases, inventories, or advisories.
  Background rotation checks deployments at most once per five minutes after a
  successful deployment read; manual scope refresh bypasses that delay. A newly
  discovered declaration is picked up on the next refresh of its target repository.
- Job progress uses small SSE messages. Completed work is published and checkpointed
  after each job and at completion; interrupted queued/running jobs are retryable
  after restart. Settings and source-connection identity are checked before publishing.
  Snapshot history is committed atomically with cache and job state at manual
  scope-run completion. Metrics read only these timestamped observations, never
  the mutable cache or partial checkpoints, including after restart. Interrupted
  runs, item refreshes, and gradual background refreshes update only the cache.
- Provider requests have bounded retries; HTTP 429 responses respect Retry-After,
  and GitHub CLI rate-limit failures establish a shared 60-second cooldown. Long
  quota waits surface as failed jobs for later retry. Ctrl+C cancels further requests
  and GitHub children; GitHub calls retain their 120-second timeout.
- Work, metrics, and delivery analysis run off the async request workers. Work links
  use indexes; source-reference discovery uses a shared literal-pattern matcher
  instead of compiling a regex for every pair of items. The workspace still loads
  lightweight metadata for all cached items to support navigation and hierarchy;
  retained snapshot history has no automatic size or retention limit.
- Jira Cloud v3 is supported. Jira comment coverage follows search responses;
  Linear comments are limited to the first 100 per ticket. Arbitrary custom-field
  extraction, Linear native relations, and configurable workflow mapping remain.
- CI summaries include available checks; required-check classification is not
  yet separated. Source details retain the returned check records.
- Binary `bun.lockb` is reported as unsupported. Internal packages are linked by
  ecosystem/name across opted-in repositories; ambiguous ownership is shown.
  Transitive dependency edges, submodule advisory propagation, and conditional
  Python environment evaluation are not implemented yet.
- Overview graphs show the current page. Open **Dependency graph** on a current
  ticket or PR to explore both directions across the entire cache. Select nodes
  to expand them; the URL preserves the trail. Satisfied environment conditions
  link to the matching deployment and commit. Browsing does not refresh sources.
- In a release's **Dependency evidence**, open **Package dependency graph** to
  inspect inventory entries. Expansion requires an unambiguous exact version and
  fresh inventory for its own manifest. Lockfile membership alone does not imply
  that one package depends on another.
- Custom release baselines and deployment-provider mappings remain to be
  implemented. Metrics query retained observations; retention management and
  exact source-event workflow transition/cycle-time analytics are not implemented.
- No source writes, source-system status dragging, automatic scope expansion,
  natural-language dependency inference, or version predictions.

## Architecture

- `crates/core`: source-independent model, filtering, derivation, security
  exposure, settings validation, and SQLite persistence.
- `crates/sources`: read-only GitHub/Jira/Linear sync, discovery, and dependency parsers.
- `crates/server`: Axum API, serialized state mutations, background sync, SSE,
  and static frontend hosting. The previous native UI has been removed.
- `web/src`: React, TypeScript, Tailwind, accessible Radix dialogs/menus, cmdk,
  and a lazy-loaded React Flow graph. No frontend source credentials.

The API exposes `GET /api/state`, `GET /api/item?id=…`, `POST /api/query`, `PUT /api/settings`,
`POST /api/settings/validate`, `PUT /api/preferences`, `POST /api/discover`,
`POST /api/sync`, `GET /api/delivery`, `GET /api/metrics`, and `GET /api/events`
(server-sent events).
Mutations use JSON and `X-Falcon-Request: 1`; the server rejects nonlocal hosts
and foreign mutation origins. The browser uses server-derived query rows and
release-exposure reports rather than implementing a second analysis engine.
State uses the nested versioned domains described above. Preference responses
contain only the complete `settings` domain, without snapshots or other domains.
State and query items omit descriptions/raw records; `/api/item` returns the full
current record. Query accepts `offset` and `limit` (default 100, maximum 200) and
returns `total`, `counts`, `offset`, and `limit`. Discovery accepts an optional
`cursor` and returns `next_cursor`. Sync accepts optional `scopes` (objects with
`source` and `scope`) and `full`; omitted scopes means all applied scopes.
Item refresh instead supplies `item_id` alone to `POST /api/sync`. Job status
includes nullable `item_id`; scope cursors come only from jobs without an item ID.
Jobs persist a typed `identity`: `work` is tagged by `provider` (GitHub, Jira
with `base_url`/`email_env`/`token_env`, or Linear with `token_env`); `delivery`
is `{release_branch: string|null}` for GitHub and null otherwise. The same work
identity governs cursor reuse, settings retention, restart reconciliation, and
in-flight publication. Scope membership is checked separately. Credential values
are never serialized. Delivery identity owns only upcoming-candidate evidence.
Jobs also persist `delivery_revoked`, which prevents a superseded candidate from
publishing even if its original branch is selected again during the same run.
`PUT /api/sync/background` accepts a JSON boolean; state exposes
`refresh.background_refresh`. Existing databases default it to false. SSE
`progress` payloads contain complete changed domains; `change` invalidates cached state. Preference changes
do not invalidate delivery or metrics; favorites invalidate work queries because
both filters and structured search can depend on them. Workspace and repository
previews share a delivery resource. Failed loads expose **Retry loading**, distinct from refreshing
sources; same-query background refreshes retain their existing content.
Deployment records include a nullable source `id` (null for older cached records).
Saving an already-named view through `/api/preferences` returns a conflict rather
than overwriting it.

The pre-release delivery contract is intentionally breaking: cached repository
components are `{value,status}` evidence, not bare collections. Releases replace
`inventory_complete`, `commit`, `dependencies`, and `packages` with `inventory`
evidence; `pull_requests` is evidence too. `/api/delivery` keeps derived report
collections and adds `components` statuses; `changes` is nullable. There is no
legacy reader or compatibility API. The cache format reset described under
[Relationship declarations](#relationship-declarations) is automatic. To keep
a copy of old observation history, back up `FALCON_DATA_DIR` before starting
the new version. The SQLite location is unchanged.

The sync-job contract also intentionally breaks: the old JSON-encoded string
`connection` is removed in favor of typed `identity`, and `delivery_revoked` is
required. The reset clears old sync jobs along with the snapshot. Settings commits atomically
persist reconciled job cursors together with settings and cache.

## Verify

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
bun run --cwd web build
bun run --cwd web format:check
cargo build -p falcon
cd web
bunx playwright install chromium
bun run test
```

Browser tests start an isolated server on port 4318 with a temporary database.
Settings persistence is tested against the real API; populated work/delivery
screens use explicit synthetic fixtures. Set `FALCON_BROWSER` to an existing
Chromium executable to use it instead of Playwright's downloaded browser.
`just test-demo` additionally runs the UI against a real Rust-seeded SQLite
workspace on port 4319, without browser API mocks. It creates a new database on
each run and is included in `just check`.
### Metrics: evidence, calculation, presentation

Source adapters collect source facts. Rust core (`metrics`, `pr_metrics`, `review_metrics`, `activity`) interprets the evidence at query time using the selected UTC dates, scope and current identity mappings. The API returns report models including counts, coverage, distributions and drilldown evidence. React formats units and dates, renders charts, and handles selection and navigation. Add or change a metric in core rather than reproducing its arithmetic or filters in a tab.

| Measure | Population and clock |
| --- | --- |
| Snapshot groups | Latest refresh per observed day; compare against the pre-range baseline or first selected point. CI shares use only CI items; other shares use all matching work. Missing observations are not zeros. |
| PR events and time to merge | Attribute by author. Open/close/merge use each source event's own date. Merge latency is creation to merge for PRs merged in range, also grouped by latest diff size. |
| PR state hours | Integrate between consecutive refreshes, clipped to the range. No extrapolation beyond known boundaries. |
| Submitted reviews | Attribute by submitting reviewer, independently of authorship, current requests, and snapshot participants. Use submission date. First review and approval run from readiness; response from a request; round duration from review creation. Exclude self-reviews. |
| Lines and iterations | Count latest additions + deletions once per reviewed PR. Distinct reviewers and round counts describe the selected submissions. Weighted seconds/line is total elapsed seconds divided by total changed lines across eligible rounds (positive known diff and known start); neither active effort nor historical diff size is inferred. |
| Review queue | Open PRs with a matching requested reviewer at the last observation inside the range. Age uses the oldest outstanding matching request with known evidence, measured at that observation, not today. |

Timing summaries use the median and nearest-rank P90 of measured samples. Coverage distinguishes known values (including zero) from unknown evidence. Developer activity combines author and reviewer measures without requiring a reviewed PR to be authored by the selected person. GitHub logins match case-insensitively.

Metric panels compare like-for-like values against the immediately preceding UTC date range of equal length, using the same scope and role filters. Snapshot counts compare the last observation inside each period. Event counts and timing summaries are calculated separately for each period. A missing observation or measure suppresses the trend; a zero previous value permits an absolute delta but not a percentage. Volume colors indicate direction, while shorter wait times and fewer failures are favorable. The observation comparison table also retains its separate refresh-baseline change.
