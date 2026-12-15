# Falcon improvement plan

**Goal:** An engineer can start at a release candidate, see why it needs attention, and follow each conclusion to evidence for the right commit, developer and observation.

This is the working backlog from the December 13, 2026 backend and frontend review. **Phases 1–5 are complete** (31/31 tasks). Cross-provider release planning is scoped; scheduling depends on the [mapping decisions](PRODUCT.md#release-planning-scope).

## Context and working rules

- [Product](PRODUCT.md): Falcon is a local, read-only delivery workspace. GitHub, Jira and Linear remain authoritative. The primary comparison is a service's release branch against its last published release.
- [Architecture](AGENTS.md): keep the Rust/Axum, SQLite and React/TypeScript stack. Adapters collect evidence; Rust core owns definitions, attribution, filtering, coverage and aggregation; application reports expose values and drilldowns; React handles formatting and interaction.
- Preserve transactional evidence/cursor commits, immutable snapshots, revision-scoped indexes, historical observations, independent state revisions and cancellable query-keyed loading.
- Falcon is pre-release. Change producers, consumers, fixtures, tests and documentation together. Remove superseded contracts. Account for persisted observations when changing stored evidence.
- Check off a task when its acceptance criteria are verified. Record unresolved product decisions and benchmark results alongside the relevant task or linked documentation.

**Review baseline:** TypeScript passed with `web/node_modules/.bin/tsc --project web/tsconfig.json --noEmit --incremental false --pretty false`. The missing commit-status case was reproduced against `checks()` in memory. Other findings come from code inspection. Rust tests, browser suites, live UX and benchmarks were not run during the review.

## 1. Correctness and trust — complete

**Verified December 13, 2026:** `FALCON_BROWSER=/sbin/chromium just check` passed formatting, Clippy, TypeScript, Vite, the server build, 165 Rust tests, 76 browser tests and 13 seeded-demo tests. The [seeded CI regression](web/demo-tests/commit-checks.spec.ts) follows `falcon-demo/auth#31` to the failed external status alongside a passing check run. The [README](README.md) documents the behavior and API contracts.

### 1.1 Bind PR evidence to its head commit

Discovery previously allowed a new `headRefOid` to inherit the last commit's checks. Checks and merge status now belong to a specific SHA. Pending, cancelled, skipped-only, empty, incomplete and unavailable CI leave delivery coverage gaps. Legacy observations without a reliable SHA binding show incomplete CI.

- [x] Invalidate head-specific checks, commit statuses, merge readiness and incompatible enrichment metadata when the head changes. Keep prior observations intact. Verify cursor versioning, retry and scheduling behavior, including a changed SHA with an unchanged update timestamp.
- [x] Represent incomplete or failed enrichment explicitly in Work, PR details, delivery and metrics. Define how missing, pending and successfully fetched empty checks affect delivery coverage. Missing evidence must never imply success.
- [x] Test passed and failed head A → head B → partial fetch, failure, retry and completion. Include a late A response, a same-head refresh and a historical view of A. Before B completes, no surface attributes A's checks to B.

See [`Catalog::merge`](crates/application/src/sync/catalog.rs), [planning](crates/application/src/sync/planning.rs), [completion](crates/application/src/sync/completion.rs), [GitHub discovery/enrichment](crates/sources/src/github/sync.rs), [delivery reports](crates/core/src/delivery/reports.rs) and [sync regressions](crates/server/src/sync/tests.rs).

### 1.2 Make the CI summary and Checks tab agree

The original Checks tab omitted external commit statuses. Rust now derives summaries and detail rows from the same head-bound evidence. Ready-to-merge time requires both passing CI and `CLEAN` on that head.

- [x] Collect both kinds of evidence with name, source kind, state, head SHA and source URL when available. Derive a typed outcome and drilldown rows from the same Rust logic. Remove failure detection by display-string prefix and browser parsing of provider check payloads.
- [x] Render the same evidence in current and historical PR details. Distinguish missing coverage from a verified empty list and link failures to the provider when possible.
- [x] Add Rust and browser cases for status-only failure, mixed pass/fail, pending, cancelled, skipped, empty and partial results. A failed summary must expose the failing evidence, including after pagination.

See [`Item::ci_summary`](crates/core/src/checks.rs), [GitHub sync](crates/sources/src/github/sync.rs), [work reports](crates/application/src/work.rs), [CheckRuns](web/src/work/CheckRuns.tsx) and [browser regressions](web/tests/commit-checks.spec.ts).

### 1.3 Resolve developer identities consistently

The [identity resolver](crates/core/src/identity.rs) credits every matching profile. Unmapped workload uses `Unmapped / unassigned`; unmapped PR activity remains inspectable by login without setting a workspace profile.

- [x] Implement a shared Rust core resolver. Match GitHub logins case-insensitively, preserve provider-specific Jira/Linear identifiers, and define unmapped-account behavior. Honor shared profiles without double-counting workspace totals.
- [x] Use it for search, filters, grouping, roles, author/reviewer metrics, Inbox, repository work and settings duplicate detection. Keep both sides of an implementation link visible when either side matches.
- [x] Verify mixed case, shared identities, reordered profiles, multiple IDs per person and unmapped accounts. For equivalent roles and scope, counts and drilldowns must agree across views.

See [PR metrics](crates/core/src/pr_metrics.rs), [workload](crates/core/src/metrics.rs), [queries](crates/core/src/query.rs), [search](crates/core/src/search.rs), [Inbox](crates/application/src/inbox.rs), [Delivery](web/src/delivery/Delivery.tsx), [Developers](web/src/settings/Developers.tsx) and [identity drilldowns](web/tests/identity.spec.ts).

### 1.4 Protect unsaved settings on every navigation path

Settings tabs share a draft. The app guards navigation away from the editor, including browser history traversal. Palette links can open a new tab while preserving the original draft.

- [x] Centralize draft lifetime and navigation handling. Preserve edits across internal navigation or offer **Save / Discard / Stay** before leaving. Handle browser reload/close while dirty. Failed saves must retain edits.
- [x] Exercise sidebar, saved views, palette, keyboard shortcuts, Back/Forward, settings tabs and reload in browser tests. Verify clean navigation remains immediate and explicit discard restores the baseline.

See [Settings](web/src/settings/Settings.tsx), [App](web/src/App.tsx), [Sidebar](web/src/app/Sidebar.tsx), [keyboard navigation](web/src/app/useWorkspace.ts), [routing](web/src/navigation.ts) and [draft regressions](web/tests/settings-draft.spec.ts).

### 1.5 Return the exact committed settings revision

`settings_put` builds its response under the writer lock. The editor uses that committed baseline even when a later preference revision has already reached the workspace.

- [x] Capture the committed settings and revision together under the writer. Reconcile the editor baseline from that result while preserving edits made during the save.
- [x] Force two interleaved settings/preference writes in a deterministic test. Verify the first response identifies its own commit, delayed responses cannot regress published state, and a stale follow-up save conflicts without overwriting the second change.

See [API handlers](crates/server/src/api.rs), [runtime publication](crates/application/src/runtime.rs), [Settings](web/src/settings/Settings.tsx), [interleaved writes](crates/server/src/tests.rs), [delayed saves](web/tests/refresh.spec.ts) and [state tests](web/tests/state.spec.ts).

## 2. Backend boundaries and reliability — complete

**Verified December 13, 2026:** `FALCON_BROWSER=/sbin/chromium just check` passed formatting, Clippy, TypeScript, Vite, the server build, 170 Rust tests, 76 browser tests and 15 seeded-demo tests.

- [x] **One writer per workspace.** [Storage](crates/storage/src/lib.rs) takes an OS lock before opening SQLite for writes and holds it through the last writable connection. [Process tests](crates/server/tests/workspace_ownership.rs) verify competing servers and `--check` are rejected, `--db-status` and other databases remain available, and restart after forced exit preserves epoch ordering. [Migration tests](crates/storage/tests/migrations.rs) verify a blocked writer leaves the database untouched. Verified December 13, 2026: Rust formatting, `just lint` and `just test` (169 tests) passed.
- [x] **Keep async handlers responsive.** [Handlers](crates/server/src/api.rs) run SQLite, credential file access and writer waits on blocking workers. [Publication](crates/application/src/runtime.rs) pins committed responses before releasing the writer for serialization. A [single-worker test](crates/server/src/tests.rs) verifies state, scope reads, credential status and SSE progress while a preference write waits.
- [x] **Enforce report contracts.** The [seeded contract check](web/demo-tests/contracts.spec.ts) compiles serialized Rust responses against the [workspace](web/src/types.ts), [operations](web/src/operations/contracts.ts) and [metrics](web/src/metrics/report.ts) types. It covers partial evidence, empty intervals, historical details and incompatible examples. It caught nullable dependency conditions and omitted rows for unselected timing measures.
- [x] **Finish moving domain decisions into Rust.** [Delivery reports](crates/core/src/delivery/reports.rs) share filtered PR and ticket membership, unconfirmed comparisons, coverage and reasons. [Work evidence](crates/core/src/query.rs) distinguishes current and historical links. [API regressions](crates/server/src/tests.rs) and a [seeded investigation](web/demo-tests/operations.spec.ts) verify agreement across the matrix, inspector and full page.
- [x] **Correct credential documentation.** [README](README.md) and [PRODUCT](PRODUCT.md) describe browser entry, loopback submission, private unencrypted Unix files and status-only retrieval. Verified against the [credential flow](web/tests/credentials.spec.ts).

## 3. Scale and responsiveness — complete

**Verified:** `FALCON_BROWSER=/sbin/chromium just check` passed formatting, Clippy, TypeScript, builds, 172 Rust tests, 78 browser tests and 15 seeded-demo tests. The opt-in `organization_load` benchmark also passed separately in release mode.

The [rich benchmark and comparisons](crates/demo/README.md#rich-organization-benchmark) cover the baseline, repository paging and job deltas on separate copies of the same offline database. The [original sparse benchmark](crates/demo/README.md#organization-benchmark) remains available for comparison.

- [x] **Establish a realistic baseline.** The [fixture](crates/application/examples/organization.rs) includes large descriptions, comments, reviews, manifests, deployment/advisory histories and high churn. [HTTP measurements](crates/application/examples/measure.py) and [Chromium](web/measure.mjs) cover 500 repositories, 250,000 PRs, 731 daily observations, two tabs and concurrent reports.
- [x] **Bound repository work.** [Indexed reports](crates/core/src/delivery/reports.rs) serve overview, paged summaries, environment histories and selected detail. [Delivery](web/src/delivery/Delivery.tsx) fetches [work](web/src/work/evidence.ts) for the candidate and opened releases. With 20,000 published PRs, Overview went from 101 evidence requests to one and usable content from 1,061 to 259 ms. [API](crates/server/src/tests.rs) and [browser tests](web/tests/scale.spec.ts) cover totals, off-page links and lazy loading.
- [x] **Bound sync updates.** [Published job summaries](crates/application/src/sync/feed.rs) and [query-scoped deltas](web/src/useJobs.ts) cut the initial jobs payload from 925,231 to 42,470 bytes. Five updates took 844 bytes combined. [Refresh tests](web/tests/refresh.spec.ts) cover skipped events, retained failures and reconnects. Component details are paged on demand.
- [x] **Publish comparisons.** The [load test](crates/server/src/benchmark.rs) simulates timeout, retry and observation publication during uncached activity queries. It verifies membership, metric totals and refreshed evidence. Results include hardware, timing, memory, payload thresholds and the extra initial matrix index cost.

## 4. Frontend maintainability — complete

**Verified:** `FALCON_BROWSER=/sbin/chromium just check` passed formatting, Clippy, TypeScript, builds, 172 Rust tests, 81 browser tests and 15 seeded-demo tests. See [frontend ownership](README.md#frontend-ownership).

- [x] [App](web/src/App.tsx) composes [routing](web/src/app/useRouter.ts), [preferences](web/src/app/usePreferences.ts), [refresh](web/src/app/useSession.ts) and the [shell](web/src/app/Shell.tsx). All state updates still cross the [same reducer](web/src/state.ts). Browser tests cover explicit links, saved views, navigation guards and query changes.
- [x] [Delivery](web/src/delivery/Delivery.tsx) delegates to [Overview](web/src/delivery/Overview.tsx), [Releases](web/src/delivery/Releases.tsx), [Deployments](web/src/delivery/Deployments.tsx), [Dependencies](web/src/delivery/Dependencies.tsx) and [Security](web/src/delivery/Security.tsx). [Seeded investigations](web/demo-tests/entities.spec.ts) verify inspector and full-page navigation.
- [x] [Palette interaction](web/src/app/palette/usePalette.ts) and [commands](web/src/app/palette/commands.ts) share [record actions](web/src/components/collection/recordActions.ts) with collections. [Settings drafts](web/src/settings/useSettingsDraft.ts) own validation, saves and pending navigation across tabs. A [regression](web/tests/command-center.spec.ts) verifies the palette shortcut during startup.
- [x] [Styles](web/src/styles.css) now load [tokens](web/src/tokens.css), shared layout and feature styles. [Resource status](web/src/components/primitives/ResourceStatus.tsx) standardizes loading, errors, retries and partial results alongside shared empty states. [Refresh tests](web/tests/refresh.spec.ts) verify retained evidence and retry. [Layout tests](web/tests/ux-regressions.spec.ts) exercise a 300 px inspector in both themes and all three densities.

## 5. Product and UX — complete

**Verified:** `FALCON_BROWSER=/sbin/chromium just check` passed formatting, Clippy, TypeScript, builds, 173 Rust tests, 81 browser tests and 19 seeded-demo tests.

- [x] **Explain conclusions.** [Delivery](crates/core/src/delivery/reports.rs) carries per-component observation states and the [security assessment](crates/core/src/security.rs)'s matching versions. [Manifest links](web/src/delivery/EvidenceStatus.tsx) use the inspected commit. The published web release with `lodash` 4.17.20 is affected by `<4.17.21`; 4.17.21 is unaffected. Package matches are distinct from explicit requirements and deployment attempts from live traffic.
- [x] **Explain metrics.** [Definitions](crates/core/src/metrics.rs), measured and eligible counts, exclusion rules and UTC comparison windows accompany the drilldowns. [PR evidence](crates/core/src/pr_metrics.rs) separates state estimates from actual event durations and retains observation times for PRs that left the cache. Verified five ready-to-merge contributors and one timed merge in the 100–499 line band (October 18–November 17). Review rounds, unique PRs and author activity are separate. Missing observations are labeled.
- [x] **Evaluate navigation by user task.** [Sidebar groups](web/src/app/sections.ts) keep Delivery first, followed by Personal work, Dependencies & security and Insights, with workspace settings pinned. In **Cross-service dependencies**, followed `api#42` → `@merged` requirement → `auth#31` → failed integration status. [Seeded regressions](web/demo-tests/investigation.spec.ts) verify the return URL, filters, selected graph node, tab, focus, vertical and horizontal scroll, and reopening the direct link.
- [x] **Run a live visual and accessibility audit.** See findings below and the [keyboard and zoom regressions](web/demo-tests/investigation.spec.ts).
- [x] **Scope cross-provider release planning.** [Product scope](PRODUCT.md#release-planning-scope) defines provider authority, explicit mapping, partial and conflicting evidence, and a proposed offline scenario. [Implementation](TODO.md) remains unscheduled.

### Seeded walkthrough — December 15, 2026

Ran `FALCON_PORT=4346 just demo --no-open --seed 42 --at 2026-11-17` in Chromium against the real loopback API. Reviewed screenshots, accessible names, keyboard interaction and computed styles. This was an engineering walkthrough, not a user study or screen-reader certification.

| Finding | Result |
| --- | --- |
| Returning to Relationships dropped focus to the document and reset scroll. Tabbing to the inspector required crossing the collection. | [Inspector](web/src/components/workspace/Inspector.tsx) remembers the originating row and pane offsets, including lazy content. F6 switches panes; Escape restores the originating record. |
| In a 1250 × 690 split view the minimap covered the selected graph card. At 200% CSS zoom the delivery heading and Save view were squeezed behind the inspector. | Hide the minimap on small canvases and overlay the inspector on narrow stages. Checked the divider by keyboard (520 → 536 px), 1440 × 900 at 200% and 720 × 450 reflow. |
| Status readability and alternatives | Sampled visible red/green delivery chips on normal and selected rows and in the inspector: minimum 5.66:1 dark, 5.45:1 light. No unnamed buttons on that surface. The trend slider announced date and four counts with ArrowLeft; [gap tests](web/tests/analytics-browser.spec.ts) distinguish missing dates. |
| Long and empty records | Expanded `auth#31`’s raw record (1,784 px tall, no horizontal overflow). An unmatched delivery search showed zero services and Clear filters. The empty review interval explained missing observations. |

## Verification and closeout

Use the [justfile](justfile) from the repository root. Add regressions with each fix, including [synthetic scenarios](crates/demo/README.md) for cross-layer behavior.

| Check | Command | Evidence to record |
| --- | --- | --- |
| Rust domain, storage, sync and API | `just test` | Relevant regression cases pass |
| Browser workflows | `just test-web` | Navigation, state ordering, evidence and scale cases pass |
| Real UI and API on seeded data | `just test-demo` | Conclusions match drilldowns without mocked API responses |
| Manual investigation | `just demo` | Findings from the visual and accessibility walkthrough |
| Integrated checks | `just check` | Formatting, lint, builds and all suites pass |

Install frontend dependencies with `just install`. For browser tests use `just install-browser` or set `FALCON_BROWSER` to an installed executable. Follow the benchmark instructions above with a fresh output directory for each run.
