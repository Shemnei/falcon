# Falcon

A local, read-only delivery and dependency workspace with a React/TypeScript web UI and a Rust
HTTP server. Jira, Linear, and GitHub stay authoritative; SQLite holds cached
source data, observations, configuration, favorites, and saved views.

## Run

Falcon [migrates the SQLite workspace](#workspace-database) on startup. If you
still have an unversioned (v0) preview database, back it up before opening it:
that version's cache, sync jobs and observation history are reset.

Requires a recent Rust toolchain, Bun, a browser, and GitHub CLI (`gh`).

```sh
gh auth login
bun install --cwd web
bun run --cwd web build
cargo run -p falcon
```

Falcon serves the built UI at **http://127.0.0.1:4317** and opens your browser.
Use `cargo run -p falcon -- --no-open` to start without opening a tab.
The server binds only to loopback. Rust handles provider access, including `gh`.
You can enter new Jira and Linear credentials in the browser or use environment variables.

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
Use `just seed` to create a database without starting the server. For performance
testing, see the [500-repository fixture](crates/demo/README.md#organization-benchmark).

### Connect live sources

Open **Settings** and use the GitHub, Jira, and Linear sections to opt in to
repositories (`owner/repository`), Jira project keys, and Linear team keys.
Use **Check connection** to verify authentication and **Add repositories/projects/teams** to
pick accessible repositories/projects/teams, or enter their keys directly.
Discovery only reads metadata; nothing is included until you select it and apply.
Empty lists fetch nothing. In Settings, enable Jira or Linear and enter your API
token directly (Jira also needs the site URL and Atlassian email). **Save credentials**
sends the form values to `PUT /api/settings/credential` over loopback HTTP. It
takes effect immediately, independently of Apply. The browser clears the token
and email fields on success. **Check connection** verifies access separately.
The status request (`POST /api/settings/credential`) and successful changes
return only a saved/not-saved boolean, never the saved email or token.
On Unix, credentials are stored as unencrypted JSON in owner-only files in the local data directory's
`credentials/` folder, outside the database and settings exports. Jira credentials
are used only for the saved site. **Forget credentials** removes the local copy;
configured environment variables are used when no matching local token exists.
Environment variables also work on platforms without private credential file support.
Tokens are not stored in configuration. GitHub uses the existing CLI identity.

Developer mappings accept GitHub logins, Jira account IDs, and Linear user UUIDs.
Switching developers only filters the view; it never switches credentials.

### Settings

Settings groups tabs under **Sources**, **Workspace**, and **System**. On narrow
screens, scroll the tabs horizontally. Each tab has a direct link (for example,
`#/settings/github`). A dot marks each section with unsaved edits. Switching tabs
keeps one shared draft; **Apply changes** or **Discard changes** affects the whole
draft. Credentials and automatic update preferences take effect immediately.
Leaving Settings with edits offers **Save**, **Discard** or **Stay**. A failed
save keeps the draft open. Edits made while saving remain unsaved against the
returned revision. Reloading or closing the tab with edits or a save in progress
requests a browser confirmation. Palette links that open a new tab leave the
draft in the original tab.
Use **Cmd/Ctrl+K** to find settings by task (for example, `database path` or
`release branch`). **Add GitHub repository** accepts `owner/name` or a GitHub
URL; **Remove GitHub repository** searches tracked repositories. These commands
save directly from workspace pages and edit the current draft inside Settings.

- **GitHub / Jira / Linear:** searchable scope tables with 25 rows per page,
  Included/Available/Failed filters, GitHub organization filtering, and bulk
  include/exclude across matching loaded results. Paste newline/comma-separated
  identifiers to add many scopes. Edit release branches inline, use the row menu
  to refresh or remove a scope, or retry a failed sync directly from its row.
  **Find repositories/projects/teams** scans successive pages automatically.
  Search or select while it runs; **Resume scan** retries an interrupted page
  without clearing earlier results or draft selections.
- **Developers:** searchable, paginated profiles with bulk removal and JSON-array
  import (`name`, `github`, `jira`, `linear`). Identity searches are bounded;
  Linear offers further pages. GitHub logins match regardless of case; Jira
  account IDs and Linear IDs match exactly within their provider. Settings
  highlights accounts shared by multiple profiles. Rename and removal update
  saved-view references, including bulk removal.
- **Saved views:** create, rename, delete, and choose a startup default. Choose
  **Delivery overview** to open the service matrix. An explicit link always
  takes precedence over the startup view.
- **Storage & sync:** searchable per-scope jobs, last success, errors, targeted
  refresh, full refresh, and retry-failed actions across all three providers.
  **Automatic GitHub updates** is enabled by default and saved immediately,
  outside the settings draft. Every five minutes while idle, starting five minutes
  after launch, Falcon rotates through up to eight eligible GitHub repositories.
  New repositories join this rotation on Apply. Use **Refresh** to start immediately.
  Resumable jobs backfill PRs, stable releases and deployments without a fixed
  record-count cap, and fetch the upcoming candidate and advisories. PR comments, reviews, review
  timelines, and checks are fetched separately from discovery; release inspection
  yields between trees, blobs, and comparison/commit pages. Component progress and
  errors are expandable in Storage & sync. Retry resumes incomplete components. If a failed
  detail job has no eligible cached PR or release, retry restarts just that list's discovery.
  A retry with no work does not record an observation. Footer counts are for the current run.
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
  **Gradual Jira / Linear refresh** is opt-in. It rotates independently through
  one ticket scope per idle tick, even during GitHub cooldowns. Both switches
  survive restart. Demo workspaces never contact live providers.
- **Logs:** inspect recent server events by severity, including refresh run IDs and cache write failures.
  Daily JSON-lines files are stored under `logs/` in the workspace data directory; Falcon retains
  seven files. Use `FALCON_LOG` to override the default `falcon=info` tracing filter.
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
`settings` (config, preferences, database, environment), `data` (snapshot metadata),
`delivery` (derived-report invalidation), and `refresh` (job count, status, syncing,
automatic update switches). Each domain carries a persisted server `epoch` and
its own `revision`; compare the pair lexicographically. Restart advances the epoch,
so reconnects accept reset revisions and reject delayed pre-restart responses.
Settings drafts submit both `settings.epoch` and `settings.revision`; refresh
progress does not invalidate drafts.
Preference saves return only `settings`. SSE `progress` events contain complete
changed domains in the same shape as GET `/api/state`, not unversioned field
patches. The UI reconciles every response/event at one reducer boundary, accepting
newer domains independently of request order and preserving early SSE updates
until the initial GET supplies the remaining domains.

### Workspace database

Falcon stores `falcon.sqlite` in the OS application data directory. Set
`FALCON_DATA_DIR` to select another workspace. Cached source data is unencrypted.
Stop Falcon and copy the data directory before upgrading if you need to return
to an older build. Upgrades are forward-only.

Only one Falcon server or `db-check` can own a workspace at a time, even on
different ports. Stop the running server before `db-check`, or use a different
`FALCON_DATA_DIR` and port for a second server. `db-status` works while Falcon
is running. The OS releases the lock on exit, including after a crash. Leave
`falcon.sqlite.lock` in place; its presence alone doesn’t mean Falcon is running.

```sh
just db-status  # cargo run -p falcon -- --db-status
just db-check   # cargo run -p falcon -- --check
```

`db-status` opens an existing file read-only and reports its schema and the
build's target version. `db-check` opens or creates the workspace, applies pending
migrations, runs SQLite `quick_check`, validates settings, and reads the current
cache and sync jobs. Neither command starts the server or contacts providers.

Schema v3 preserves existing v2 evidence. The v1 upgrade converts full observations
in commit order and restores the separate current checkpoint, jobs, GitHub cache
and workspace settings. Older filter-only saved views become Work views. Only
the unversioned preview resets evidence; it keeps configuration and preferences.
If any migration fails, SQLite rolls back the entire upgrade. Newer schema
versions are rejected. For external inspection, open the file read-only with
`sqlite3 -readonly /path/to/falcon.sqlite 'PRAGMA user_version;'`.

## Coordinating rolling delivery

Falcon defaults to **Delivery → Overview** (`#/delivery`). Each row compares a configured
repository's release branch to its latest stable release. Select a row to inspect
included work, requirements, package changes, downstream candidate consumers,
advisories and deployment attempts. Drag the inspector divider to resize it.
`J`/`K` move through the matrix, Space toggles inspection, Enter opens the detail
page, and Escape closes the inspector. F6 switches focus between a selected
record and the inspector. **Previous inspection** returns to the originating
relationship with its filters, tab and scroll position. Use `/` to search, `?` for shortcuts,
`G D` for delivery, `G R` for releases and `G X` for dependencies.

The sidebar groups **Delivery**, **Personal work**, **Dependencies & security**
and **Insights**, with workspace settings at the bottom. In the seeded demo,
open **Cross-service dependencies**, select `api#42` and follow **Relationships**
→ `auth#31` → **Checks**. The failing integration status links to GitHub.

Delivery reports carry component observations in `coverage` (`release`,
`inventory`, `work`, `advisories`, `deployments`), plus the inspected
`inventory_commit`. Fresh evidence has an observation time; a successful
empty collection is verified empty. Pending means not fetched. Failed refreshes
show stale evidence with its last success, or unavailable when there is none.
Advisory `matches` identify the declarations and resolutions used to assess
exposure. Inventory links open the manifest at its recorded commit. A package
match alone never blocks a release; deployment attempts do not prove live traffic.

- **Releases** shows candidates and published history. Each comparison uses the
  adjacent earlier published release. A dash means no comparable evidence.
- **Deployments** shows the newest reported attempt per environment, including
  failures. Release tags require matching resolved SHAs. Open the service's
  Environments tab for the attempt history.
- **Dependencies** offers Services, Packages, Work and All relationships in
  graph and table form. Select a node, focus it, change depth or direction,
  then select another node and choose **Show path**. The path follows the selected
  direction and relationship filter. Service arrows point from a candidate consumer
  to a possible package owner. Inspect edges for the version and manifest evidence.
- **Blockers** shows unsatisfied explicit work requirements, including unresolved,
  stale and unknown evidence. **Security** shows advisory exposure per release.
- Matrix search accepts terms like `repo:api env:staging`, `deployment:failed`,
  `is:blocked`, `-is:deployed`, `depends-on:lodash` and `has:dependency-change`.
  Space combines terms.

## Following delivery evidence

- Open a repository to compare the latest published release with its branch
  candidate. **Needs attention** lists unmet requirements, failed checks and
  gaps in the source data. The overview also shows the latest attempt in each
  environment, dependency changes and downstream consumers.
- For an included PR, failed CI or a `DIRTY` merge state flags a check failure.
  Pending, cancelled, skipped/neutral-only, empty, incomplete or unavailable CI
  leaves a coverage gap. A gap prevents **Clear**; the result is **Unknown**
  unless stronger evidence identifies a problem.
- Open a ticket's **Implementation** section to follow a linked PR. A merged
  PR's **Delivery history** links to confirmed releases and environments.
  **Last confirmed** means Falcon observed a successful deployment in the past
  but cannot establish that the latest successful deployment includes the PR.
- Open a release to see attempts at its resolved commit, then follow an
  environment to its attempt history. The deployment page shows the exact
  commit and any matching published release. A matching ref name or inventory
  commit alone is insufficient. A successful attempt does not verify live traffic.
- Open a dependency for its manifest, version and possible owners, or an
  advisory for the vulnerable range, upstream patch and exposure by release.
  Services, projects, teams, releases and environments keep their Kanban, list
  and graph collections below the overview.

## Workspace controls

- **Filters** changes which records qualify. Remove an active chip or use
  **Clear filters**. **Display** controls grouping, ordering, visible columns,
  and density. Switching views keeps the current search and filters.
- Click a record to inspect it alongside the collection. Double-click or press
  Enter to open its detail page, middle-click to open a tab, or right-click for
  record actions. Use J/K to move, Space to toggle inspection, and Escape to
  close the current layer. **Previous inspection** returns to the preceding
  record. Drag the divider or focus it and use the arrow keys to resize.
  On a ticket or PR, **Open full page** keeps the selected tab and relationship
  filters. **Back to investigation** restores the inspector in its collection.
  The Deployments inspector leads with the latest attempts, and Security leads
  with advisories. Expand **Evidence** on a requirement to see its source text,
  or use **Show more** to review additional items that need attention.
- Click a sortable column heading to change the order. Drag a heading to move
  it or its divider to resize. With a divider focused, use Left/Right to resize
  or Shift+Left/Right to reorder. **Reset columns** restores the table defaults.
- The URL carries searches, filters, tabs, pages, selections and graph traversal.
  **Save view** stores the investigation in the workspace SQLite database, along
  with favorites and per-table column layouts. A view stores `{path, params,
  filter}`; `filter` holds scoped work/developer preferences and is `null` for
  unscoped views. The browser remembers the theme, sidebar, inspector width and
  density. **Standard** (default) uses 44 px rows, **Compact** uses 32 px,
  and **Comfortable** uses 52 px. Density also adjusts typography, controls,
  navigation and spacing throughout the workspace.

## Work and metrics

- Kanban, list, and graph share search, developer, scope, favorites, and completion filters.
- The work toolbar puts developer, scope, favorites, and completion under **Filters**;
  **Display** also controls the ticket/PR perspective.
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
- Falcon starts with graphite surfaces and blue accents. Object chips
  open the corresponding record or source; known issue keys in descriptions and
  comments link to work details. The sun/moon control switches brightness
  and remembers the choice in this browser, including existing preferences.
  Palette tokens in `web/src/themes.css` are shared by controls, charts and
  graph canvases. Workspace geometry is independent of the selected palette.
- Work queries return pages of 100 entries; **Previous/Next work page** navigates
  them. Summary totals cover all matches, while columns and graphs show the current
  page. Hierarchy entries and work share the same 100-entry page budget.
  Current item descriptions, comments, and raw records load only when opened.
- **Refresh this item** in the current detail header fetches just that GitHub PR,
  Jira issue, or Linear issue in the background. The open detail updates when it
  completes. Item jobs have their own status and never advance the scope's
  incremental cursor. Missing, moved, or inaccessible items retain their cached
  record and show an error; refresh the scope to reconcile. Historical details
  remain fixed. Refresh controls wait for any running refresh to finish.
  If discovery finds a new PR head but fetching details fails, the refresh is
  partial: the new head is visible with unavailable checks.
- **Checks** shows GitHub check runs and commit statuses for the displayed PR
  head, including links to the provider when available. A new head invalidates
  the old checks and merge state. Results are incomplete until both lists finish
  loading; **No checks** means both finished with no rows. Historical details
  use the head and results recorded in that observation.
- Ticket-first / PR-first perspectives nest explicitly linked implementation work.
  A developer match on either side keeps the pair together, including in
  repository work lists. Other relationships do not confer participation.
- Click an entry for its rendered Markdown/HTML description, comments, checks,
  source record, relationships, and evidence. **Open full page** expands the
  preview into a shareable detail route; PRs link to their repository page.
- Pages stay within the viewport. Kanban columns scroll independently; list,
  graph, detail, and delivery content use their own bounded areas.
- **Cmd/Ctrl+K** opens global search. Start from recent destinations, favorites,
  suggested actions and saved views, or paste a work key or source URL. Recent
  IDs are stored on this device per workspace. Run `> clear recent history` to
  clear them. Detail panels support shareable hash URLs and browser navigation.
  Graph views support pan, zoom, and a minimap.
- Search by category with Tab / Shift+Tab or type `work:`, `pr:`, `ticket:`,
  `repo:`, `person:`, `release:`, `deploy:`, `dep:`, `security:`, `view:`,
  `metrics:` or `settings:`. Use `>` for commands. Try `pr: ci:failed -is:draft`,
  `work: status:"In progress"`, `repo:api env:staging`, or `metrics: time to
  first review`. Structured searches can also open the full Work or Delivery page.
- ↑/↓ select a result, Page Up/Down scroll the desktop preview, and Enter runs
  the primary action. At the end of the search text, → opens more actions, such
  as favorite, inspect, copy identifier, or set a saved view as startup. Shift+Enter
  opens the source; Cmd/Ctrl+C copies a Falcon link when no text is selected.
  Escape goes back one step or closes the palette. On mobile, tap a record to
  preview it, then choose **Open** or **Actions**.
- While Settings has unsaved edits, palette links to workspace pages open in a
  new tab. Repository and startup-view changes go into the open Settings draft.
- **Favorites only** is a quick work filter;
  favorites never write to source systems.
- Saving a view captures the displayed view mode, including URL overrides.
  A failed save keeps the dialog and name available for retry. Palette work
  searches always open current items; metric drilldowns retain their historical
  observation context.
- **Issues & PRs** brings work from all services into one queue. Select **Active
  work**, **In progress**, **In review**, or **Blocked** to narrow the results.
  Select it again to clear it. Counts cover all pages matching the other filters,
  and the selected shortcut is included in links and saved views.
- **Browse services** opens the hierarchy of repositories, projects, and teams.
  Use the breadcrumbs to change levels, or select a scope on a work card to
  open it directly. GitHub scopes also expose releases, environments,
  deployment attempts, and security advisories; releases drill into included
  work and dependency versions. Every level shares Kanban, List, and Graph.
  Work keeps its favorites, developer filters, grouping, sorting, ticket/PR
  perspective, and source-backed blocker calculations within the selected level.
  Repository previews and full detail pages remain available.
  Developer, favorites, completion, grouping, and ordering controls apply to
  work items. Other hierarchy entries remain visible, grouped by category and ordered
  by name; text and kind filters apply to the current hierarchy level.
- **Metrics** opens on **Overview** with workload cards, trends and a snapshot of
  each breakdown. **Breakdowns** compares Source, Scope, Status and CI. Select a
  card, bar or comparison row to inspect the matching historical work. Toggle
  series in the legend; hover or focus the chart and use the arrow keys to
  inspect a date. Filter by date range (up to 366 days),
  service, scope, status, work type, and text using compact dropdowns
  and inline search, styled like Overview. The date menu offers quick presets
  and a custom-range dialog. Page filters and tabs are shareable in the URL.
  Developer selection follows you across Work, Inbox, Metrics, and repository
  work lists. Clearing page filters keeps that selection; remove its chip or choose
  **All developers** in Filters or the sidebar to clear it. Repository release and
  deployment evidence stays complete; developer selection filters included work.
  Only content below the tabs and filter bar scrolls.
- **Metrics → Pull requests** shows source-timestamp opened, closed (including
  merged), and merged counts; additions/deletions by PR, author/developer, and
  repository; and observed draft, in-review, and ready-to-merge hours. **Ready to
  merge** requires a non-draft PR with passing CI and GitHub's `CLEAN` merge
  state for the same head. Durations integrate all
  retained refreshes, including intraday observations, and are clipped to the
  date range. They are estimates, with no inference before the first or after
  the last observation. Failed repository observations contribute no durations.
  Counts cover retained fetched PRs, not all source activity. Line counts are
  latest observed diff sizes, not cumulative committed lines or productivity.
  Records missing timestamps, reviews or diff sizes show incomplete coverage
  until the corresponding discovery and detail jobs succeed.
  Select a card, diff-size band or state for its PR evidence. Time to merge
  compares median and P90 elapsed times across diff sizes. **How to read these
  metrics** explains each view. Reports include `definitions`, the current and
  prior UTC windows, and per-state contributing PR counts (`state_counts`).
  Historical PR and review details identify the retained PR's own observation
  (`detail_observed_at`), even if it left the cache before the window ended.
- **Reviews** compares response, first review, duration and approval clocks.
  Select a measure for submitted rounds or reviewed diffs. The pending queue
  shows wait times as of the last observation. **Developers** links author and
  reviewer activity to those reports and shows overlapping workload snapshots.
  Each matching profile gets credit once per item or review round. Workspace
  totals count each record once, so profile counts need not add up to the total.
  Workload groups records with no matching profile under **Unmapped / unassigned**
  (a reserved name). PR activity retains unmapped GitHub logins in lowercase,
  prefixed with `@` if needed to distinguish a profile name. Opening that
  account's PRs or reviews filters only that report.
- Trends use the last retained refresh per UTC day or ISO week (Monday–Sunday),
  including partial weeks within the selection. Comparisons use the last
  observation before the range, or the first in-range observation when two or
  more exist. Missing history stays unavailable; it is never treated as zero.
  Counts describe fetched work, not throughput or complete source activity.
  Current opted-in scopes and developer mappings apply to all historical points;
  developer groups can overlap. Drill-downs show the actual selected observation,
  including in full-page work details. Blockers use the work board's rules.
- Detail routes (`#/items/<encoded-id>`, `#/repos/<encoded-name>?tab=Releases`)
  and metric selections support reload and browser back/forward navigation.
  `#/work` opens the merged work queue. `#/work?level=services` and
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
targets remain unresolved.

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
In **Settings → GitHub**, edit the branch field in a repository row to override
the default branch for upcoming releases. Clear it to restore the default, then
choose **Apply changes**. The corresponding JSON field is `release_branches`, such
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
inventories and collection baselines. Detail reads do not refresh the published
release list. Included work is relative to the preceding published release (the
latest release for a candidate). A changed or removed baseline invalidates that
comparison and its continuation. Without a baseline, included work is unavailable.
If release discovery fails, repository details retain the comparison and its own
read status. `investigation.membership_status` marks membership unverified until
discovery succeeds. Work, the delivery matrix and the graph omit those claims.

GitHub tracks PR discovery, PR details, releases, release details, the upcoming
candidate, deployments and advisories independently. A failed delivery read does
not invalidate successful work coverage. Retry resumes failed or partial jobs.
An item-only failure appears on that item's job and does not mark its scope stale.

## Current boundaries

- GitHub backfill advances in bounded steps. One run can finish while older pages
  and detail work remain. At 500 continuously eligible repositories a full automatic
  rotation needs at least 63 idle ticks (5 hours 15 minutes). Quotas and busy ticks
  can extend that time. Inspect component progress before assuming full coverage.
- Up to four jobs run concurrently. The receiver batches at most 32 start/finish
  updates or waits up to 500 ms from the first update. Completed evidence and
  changed job cursors commit together before publication. A failed checkpoint
  stops the run and restores the last persisted data. Interrupted jobs can be retried.
- A completed manual scope run commits an observation atomically with cache and
  job state, including scope failures. Metrics use only committed observations.
  Interrupted runs, item refreshes and automatic updates change the cache only.
  Their evidence can appear in the next manual scope observation.
- Provider requests have bounded retries; HTTP 429 responses respect Retry-After,
  and GitHub CLI rate-limit failures establish a shared 60-second cooldown. Long
  quota waits surface as failed jobs for later retry. Ctrl+C cancels further requests
  and GitHub children; GitHub calls retain their 120-second timeout.
- The server holds current records in memory. Large raw payloads, broad alias
  changes that require re-extracting relationships, and high historical churn
  cost more than sparse updates. Observation history has no automatic retention limit.
- Jira Cloud v3 is supported. Jira comment coverage follows search responses;
  Linear comments are limited to the first 100 per ticket. Arbitrary custom-field
  extraction, Linear native relations, and configurable workflow mapping remain.
- CI includes all reported checks, without distinguishing required checks.
  With complete evidence, failure takes precedence over pending, then cancelled,
  then success. Skipped and neutral results alone do not establish a pass.
  Older observations without a reliable commit binding show incomplete CI.
- Binary `bun.lockb` is reported as unsupported. Internal packages are linked by
  ecosystem/name across opted-in repositories; ambiguous ownership is shown.
  Transitive dependency edges, submodule advisory propagation, and conditional
  Python environment evaluation are not implemented yet.
- Work graphs show the current page. Open **Dependency graph** on a current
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

Falcon runs as one local Rust process with a SQLite database per workspace.

- `crates/sources` reads GitHub, Jira and Linear, parses manifests and extracts
  source references. It returns evidence and resumable cursors.
- `crates/core` defines work filters, dependencies, delivery and security rules,
  metric attribution, coverage and aggregation. `Records<T>` shares pages of 256
  record handles across revisions. Editing a record copies only affected pages
  and records, so readers can keep using a consistent older revision.
- `crates/application` owns the workspace, sync planner, reconciliation and read
  models. It serializes writers and publishes immutable revisions. Queries pin a
  revision and build indexes on demand. Work topology and unaffected sort orders
  can survive enrichment. Delivery builds candidate rows first, then repository
  histories and the full exploration graph only when requested.
- `crates/storage` writes changed cache records, repository components and job
  cursors transactionally. Dirty slots accumulate between observations. At each
  observation, changed records get new validity intervals in commit order.
  Historical reads pin a SQLite WAL snapshot with its matching workspace, undo
  unobserved changes and replay deltas backwards, then order results by time.
  The workspace writer runs the [migration registry](crates/storage/src/migrations/mod.rs)
  under `BEGIN IMMEDIATE`. SQLite `user_version` is the number of completed steps;
  `application_id` identifies Falcon (`FALC`) from v3 onward. Append a step for
  each schema or persisted JSON change, embedding numbered SQL from
  `crates/storage/migrations/` where appropriate. Keep shipped steps in order,
  leave transaction and version updates to the runner, and add an upgrade fixture
  in `crates/storage/tests/migrations.rs`. Secondary connections only open
  existing, current databases.
- `crates/server` hosts the Axum API, refresh timer, event stream and built UI.
  `web/src` uses React and TypeScript for navigation, presentation and interaction.

### Frontend ownership

- [App](web/src/App.tsx) composes the [session](web/src/app/useSession.ts),
  [router](web/src/app/useRouter.ts) and [preferences](web/src/app/usePreferences.ts).
  Initial reads, SSE updates and writes go through [one reducer](web/src/state.ts).
  An explicit hash wins over the startup view. The [shell](web/src/app/Shell.tsx)
  owns workspace controls; [WorkspacePage](web/src/app/WorkspacePage.tsx) mounts
  the route and shared inspectors.
- [Settings drafts](web/src/settings/useSettingsDraft.ts) span tabs and own
  validation, the committed baseline and pending navigation. Palette [interaction](web/src/app/palette/usePalette.ts)
  is separate from [commands](web/src/app/palette/commands.ts) and [result loading](web/src/app/palette/useCatalog.ts).
  Palette and collection menus share [record actions](web/src/components/collection/recordActions.ts).
- [Delivery](web/src/delivery/Delivery.tsx) selects repository sections. Use the
  [history queries](web/src/delivery/history.tsx) for paged and selected reports.
  [Resources](web/src/useResource.ts) cancel obsolete requests and retain data
  only for the same query. Render [resource status](web/src/components/primitives/ResourceStatus.tsx)
  beside retained results so retry and partial coverage stay visible.
- [styles.css](web/src/styles.css) orders styles. Put palette colors in
  [themes.css](web/src/themes.css), density and geometry in [tokens.css](web/src/tokens.css),
  shared controls and layout in `components/`, and feature rules beside their views.

## HTTP API

Use JSON and `X-Falcon-Request: 1` for POST and PUT requests. The server checks
the local host and request origin. Pages are zero-based.

### Workspace and work

- `GET /api/state` returns the four versioned domains. `data.snapshot` contains
  `synced_at`, `item_count`, `edge_count`, `repository_count` and work-list
  `errors` shaped as `{source, scope, message}`. `GET /api/events` streams
  `progress` domain updates and `change` notifications to reload state.
- `GET /api/scopes` gives total, active and review counts by configured scope.
  `POST /api/query` accepts work filters, optional `collection: {source, scope}`
  or `item_ids`, `offset` and `limit` (default 100, maximum 200). It returns
  summary rows, page-local edges, `total`, `counts`, `offset` and `limit`.
- `GET /api/item?id=…` returns the full current item, delivery and work evidence,
  and its neighborhood. PR summaries include `ci: {outcome, total, failures}`
  and nullable `merge_status`; tickets have `ci: null`. Outcomes are `Passed`,
  `Failed`, `Pending`, `Cancelled`, `Skipped`, `Empty`, `Incomplete` or
  `Unavailable`. Current and historical details include `head`, `check_error`
  and `checks` rows with `source` (`CheckRun` or `CommitStatus`), `name`,
  `status`, `outcome` and nullable `url`. `author_profiles` lists matching PR
  author profiles; `account_profiles` maps ticket account IDs to profile names.
- `POST /api/evidence` accepts up to 200 `ids` and optional `implementations_only`.
  It returns summaries, up to 1,000 edges, dependency results (including a
  nullable `condition`) and `truncated`. `POST /api/palette` takes `text`,
  optional `kind` and `pinned` IDs and returns up to 100 work suggestions with
  matching participant `profiles`.
- `GET /api/inbox` filters and orders the queue by `developer`, `queue`, `q`,
  `sort` and `desc`, with facets and 50 entries per `page`. The current developer's
  queue is cached for up to one minute within a workspace revision.

### Reports

- `GET /api/delivery/matrix` accepts `kind`, `repo`, `env`, `status`, `sort`,
  `desc`, `group`, `q` and `page` (50 rows). `GET /api/delivery/repositories`
  requires `repo` and defaults to Overview: candidate, latest published release,
  latest attempts and repository totals. `release_count`, `deployment_count`
  and `environment_counts` cover the collection, independently of array length.
  `kind=releases` and `kind=security` return a `published` summary page; Security
  includes first verified `fixes` across all pages. `kind=release&tag=…` selects a
  published release (omit `tag` for the candidate) and pages its exact-commit
  attempts. `kind=environments` includes releases matching the latest attempts.
  `kind=deployments&environment=…` pages one environment; `deployment` pins a
  specific attempt and its release even outside the page. Both attempt reports
  count only matching attempts in `deployment_count`. `kind=browse` pages full
  release entries for the Work hierarchy. History `page` is zero-based, clamped
  to the last page, with `pages` and `page_size` (10) in the result. `releases`
  contains only detail records needed by that query, `investigation.attempts`
  only IDs from the returned attempts. `kind=palette&q=…` selects up to eight
  repositories with up to ten matching published releases and ten deployments each.
  Matrix rows and repository `investigation` objects
  use the same Rust projection. `prs: null` means unknown membership;
  `cached_prs` shows unconfirmed evidence separately. The optional `developer`
  filter keeps both ends of a matching PR–ticket link. `filtered_out` distinguishes
  a nonmatching comparison from a verified empty one. Release-wide `status`,
  `coverage`, `requirements`, `checks`, `gaps` and nullable dependency `changes`
  are independent of this work filter. Deployment `outcome` accounts for stale
  observations; `state` preserves the reported value in repository details.
- `GET /api/dependencies` accepts `q`, `page` (50 links), `root`, `perspective`,
  `relation`, `direction`, `depth` (1–12) and optional shortest-path `target`.
- `GET /api/metrics` takes inclusive UTC `start` and `end` dates, filters and a
  `dimension`. The server caches one timeline per historical revision for the
  most recent filter selection. Summary requests compute workload alone. PR,
  review and developer dimensions also compute activity. Cache-only sync updates
  preserve the timeline; new observations and configuration changes invalidate it.
  `drill`, `pulls`, `timing`, `diffs` and `pending` each support `.sort`, `.desc`
  and `.page`. Sorting precedes paging (50 rows); totals cover all matches.
  `item` requests historical detail for the selected record. Only the selected
  review timing measure includes `rows`; the others contain distributions.
  Use `developer` for a configured profile. For an `activity` entry with
  `unmapped: true`, pass its label as `contributor` instead to filter PR or
  review activity without changing workspace developer selection.

### Settings and refresh

- `POST /api/settings/validate` returns `valid`, `draft` and `overlaps` on success.
  Each `overlaps` entry corresponds to the same index in `config.users` and lists
  other profile names under `GitHub`, `Jira` and `Linear`. `PUT /api/settings`
  takes `{epoch, revision, draft}` and commits settings, filtered evidence and
  reconciled cursors together. It returns the state at that exact commit, including
  its settings revision. A stale epoch or revision returns HTTP 409.
  `PUT /api/preferences` returns the settings domain; duplicate
  saved-view names return a conflict. `POST /api/discover` accepts an optional
  `cursor` and returns `next_cursor`.
- `POST /api/sync` accepts optional `scopes` (each `{source, scope}`; defaults to
  all applied scopes) and either `full` or `retry_failed`. For an item refresh,
  send `item_id` alone. `PUT /api/sync/github` and `PUT /api/sync/background`
  take JSON booleans for automatic GitHub and ticket refresh respectively.
- `refresh.job_count` counts persisted records. `GET /api/sync/jobs` returns
  compact `scopes` (source, scope, failed flag and status description), optionally
  filtered by `source`. Supply `scope`, `details=true` or `item_id` to page `jobs`
  instead (five components per zero-based `page`, with `total` and `pages`).
  Repeat the **same query** with `epoch` and `since` set to the last response's
  epoch and revision. Merge changed scopes by source and name and changed jobs
  by `slot`. On `reset: true`, replace the page, including empty results. Missing
  or incompatible cursors, server restarts and removed rows force a reset.
  Summaries exclude superseded records and
  omit internal identities, reconciliation ID sets and continuation payloads.
  The planner rechecks scope membership and source identity before publication.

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

`just test-demo contracts.spec.ts` checks real Rust response bodies against
the TypeScript types used by the UI. It compiles the JSON as strict typed
literals, including partial delivery evidence and historical details. Additional
server fields are allowed. Missing required fields, incompatible types and
unexpected nulls fail the check. Negative examples guard against weakening the
types. This check runs during verification, not on every browser request.

### Metrics: evidence, calculation, presentation

Source adapters collect source facts. Rust core (`metrics`, `pr_metrics`, `review_metrics`, `activity`) interprets the evidence at query time using the selected UTC dates, scope and current identity mappings. The API returns report models including counts, coverage, distributions and drilldown evidence. React formats units and dates, renders charts, and handles selection and navigation. Add or change a metric in core rather than reproducing its arithmetic or filters in a tab.

| Measure | Population and clock |
| --- | --- |
| Snapshot groups | Latest refresh per observed UTC day or ISO week; compare against the pre-range baseline or first selected daily point. CI shares use only CI items; other shares use all matching work. Missing observations are not zeros. |
| PR events and time to merge | Attribute by author. Open/close/merge use each source event's own date. Merge latency is creation to merge for PRs merged in range, also grouped by latest diff size. |
| PR state hours | Integrate between consecutive refreshes, clipped to the range. No extrapolation beyond known boundaries. |
| Submitted reviews | Attribute by submitting reviewer, independently of authorship, current requests, and snapshot participants. Use submission date. First review and approval run from readiness; response from a request; round duration from review creation. Exclude self-reviews. |
| Lines and iterations | Count latest additions + deletions once per reviewed PR. Distinct reviewers and round counts describe the selected submissions. Weighted seconds/line is total elapsed seconds divided by total changed lines across eligible rounds (positive known diff and known start); neither active effort nor historical diff size is inferred. |
| Review queue | Open PRs with a matching requested reviewer at the last observation inside the range. Age uses the oldest outstanding matching request with known evidence, measured at that observation, not today. |

Timing summaries use the median and nearest-rank P90 of measured samples. Coverage distinguishes known values (including zero) from unknown evidence. Developer activity combines author and reviewer measures without requiring a reviewed PR to be authored by the selected person. GitHub logins match case-insensitively.

Metric panels compare like-for-like values against the immediately preceding UTC date range of equal length, using the same scope and role filters. Snapshot counts compare the last observation inside each period. Event counts and timing summaries are calculated separately for each period. A missing observation or measure suppresses the trend; a zero previous value permits an absolute delta but not a percentage. Volume colors indicate direction, while shorter wait times and fewer failures are favorable. The observation comparison table also retains its separate refresh-baseline change.
