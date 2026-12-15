# Synthetic workspace seeder

`falcon-demo` builds synthetic source records in Rust, derives links with
`falcon_sources::relationships::derive`, and persists the configuration, preferences,
cache, and observations through `falcon_storage::Store`. The browser and API
use these records normally. This exercises application behavior, not provider HTTP
responses, authentication, or source normalization adapters.

## Run

From the repository root:

```sh
just demo --no-open
```

This builds the UI and starts Falcon with a fresh database. The terminal prints
the URL and data directory. Select **Cross-service dependencies** to focus on
the dependency lab; switch between ticket-first and PR-first to inspect nesting.
Use **Metrics** for synthetic history and repository pages for delivery evidence.

To seed without starting a server:

```sh
cargo run -p falcon-demo -- --seed 42 --at 2026-11-17 --output target/my-fixture-run
```

`--output` must not exist; its parent must already exist. Without it, the seeder
allocates a unique directory under `target/demo-runs/`. Both entry points refuse
to reuse an existing output directory, including an empty one. `--demo` ignores
`FALCON_DATA_DIR`, protecting your ordinary workspace.

To reopen a retained database, set `FALCON_DATA_DIR` to the printed path and run
the normal server without `--demo`. The persisted demo marker keeps provider
refresh, discovery, identity search, and connection checks disabled. Local settings,
favorites, filters, and saved views remain editable. There is no simulated Refresh;
start another seeded run to regenerate data.

Use `cargo run -p falcon-demo -- --help` for all options. Fix `--at`, `--seed`,
`--scale`, `--history-days`, and the scenario file to reproduce source records and
history. The default reference instant is the current UTC time; a date-only `--at`
means noon UTC. For an older reference date, select that range in Metrics. Every run
retains `seed-manifest.json` with its resolved scenario and options. Database paths
and server epochs are intentionally run-specific.

## Adjust scenarios

Copy or edit [`scenarios/mixed-services.json`](scenarios/mixed-services.json), then use:

```sh
just demo --scenario crates/demo/scenarios/mixed-services.json --seed 7 --scale 0
```

The scenario schema is defined by `Scenario`, `ItemSpec`, and `RepositorySpec` in
the Rust sources. Unknown scenario/item/repository fields fail deserialization.
Production models supply the config, workflow, dependency, and evidence types;
Rust compilation and fixture tests help expose model drift.

- **Scopes and developers:** configure included repositories, Jira projects, Linear
  teams, and each developer's provider identities in `config`. `person` is a
  zero-based developer index; omitted values select the first developer.
- **Work records:** set `source`, `scope`, `number`, `title`, and final `stage`.
  Authored numbers are below 10000; generated records use the reserved range above.
  GitHub keys are `owner/repo#number`; ticket keys are `SCOPE-number`. Source IDs,
  URLs, timestamps, comments, CI checks, review roles, and raw records are built in
  [`src/items.rs`](src/items.rs). Keep authored keys unambiguous across services.
- **Relationships:** put `implements:` and `depends-on:` declarations in `description` or `comments`.
  Targets can be keys, exact URLs, or canonical IDs. `native_blocked_by` creates
  Jira native link records. Ordinary references stay **Related**. Unavailable
  targets stay unresolved; nothing is fetched to resolve them.
- **Link assertions:** add `expected_links` entries with `from`, `to`, and `relation`.
  `evidence_contains` optionally distinguishes comment/native-link evidence. The
  seeder checks these against production-derived links before creating a directory.
- **Volume and history:** `generated_per_source` controls filler per service;
  `--scale 0` retains only authored work. `created_days_ago` overrides an item's
  seeded creation age. The history builder samples evolving workflows every twelve
  hours, omits records before creation, and exposes closure/merge timestamps only
  once those events have occurred. These are synthetic observations, not measured
  provider events or simulated network jobs.
- **Delivery:** repository definitions specify packages, baseline/current dependency
  inventories, and advisories. Optional failure strings retain cached evidence with
  explicit failed status. [`src/delivery.rs`](src/delivery.rs) builds releases,
  candidates, included work, and deployment attempts. Package ownership can span
  repositories; the UI still follows Falcon's existing dependency-graph limits.

The bundled lab includes shared prerequisites and fan-in, cross-repository PR stacks,
many-to-many implementation links, ticket and PR cycles, completed prerequisites,
comment-only blockers, native Jira blockers, out-of-scope targets, and plain
references that must not imply implementation. Delivery
inventories include an internal package chain, vulnerable/patched versions, an
unresolved package constraint, stale evidence, and a failed deployment.

## Organization benchmark

The separate [organization example](../application/examples/organization.rs)
creates an offline workspace with 500 repositories, 100 developers, 250,000 PRs,
25,000 dependency links, 25,000 published releases, 500 upcoming candidates,
3,500 sync jobs and 731 daily observations ending Nov 17, 2026. Each release
has a package, a dependency and included work. After the initial load, each day
updates 50 PR timestamps and eight cursors.

From the project root, choose a **new** output directory under an existing parent:

```sh
bun install --cwd web
bun run --cwd web build
cargo build --release -p falcon -p falcon-application --bin falcon --example organization
target/release/examples/organization target/org-run
FALCON_DATA_DIR=target/org-run FALCON_PORT=4398 target/release/falcon --no-open
```

In another terminal, before opening the browser, run the [HTTP measurements](../application/examples/measure.py)
with Python 3 (standard library only):

```sh
python3 crates/application/examples/measure.py 4398
```

Restart the server to clear in-process indexes before repeating. The client
reads the full response over loopback. Each row gives the byte count and elapsed
milliseconds for the first request and warm p50/p95 over three repeats. Endpoints share
indexes: the item and collection follow global Work, repository detail follows
the matrix, and the first activity query reuses the summary's timeline. The
runner then varies the date range to measure uncached activity independently.

### Original sparse reference run (before paging)

Linux, Intel Core i9-9900K, release build, sequential requests. These are sample
timings, not latency guarantees. First request excludes server startup. Warm
ranges are the minimum and maximum of three repeats.

| Request | First (ms) | Warm (ms) | Bytes |
| --- | ---: | ---: | ---: |
| State | 6.92 | 0.46–0.52 | 14,802 |
| Global Work, including done | 268.84 | 0.47–0.56 | 42,418 |
| Work for `org/repo-0` | 0.63 | 0.50–0.54 | 43,282 |
| Item `org/repo-0#451` | 0.30 | 0.27–0.35 | 987 |
| Delivery matrix | 80.65 | 0.44–0.54 | 29,128 |
| Repository history | 0.61 | 0.43–0.54 | 59,130 |
| 30-day summary, Oct 19–Nov 17 | 331.99 | 1.57–3.58 | 108,425 |
| Inbox | 157.06 | 21.95–24.19 | 31,844 |
| PR activity after summary | 296.13 | 2.78–4.70 | 263,873 |
| Palette, `integration` | 187.59 | 24.12–25.23 | 33,459 |
| Scope jobs | 3.03 | 2.77–2.96 | 925,231 |
| Scope counts | 4.62 | 4.29–4.51 | 39,391 |
| Service dependencies | 417.31 | 10.25–10.76 | 27,383 |

Across six different 30-day windows, direct uncached PR activity took
452.55–465.74 ms with all 250,000 PRs in scope. Sorting the lines-added
evidence took 7.53–8.26 ms on the cached timeline.

The example's storage loop took 9.41 s. Across 730 incremental writes,
checkpoints took 0.743 ms p50 / 1.062 ms p95. The subsequent observation commits
took 6.057 ms p50 / 7.948 ms p95, including reconciliation of the full job list.
These are storage calls, excluding provider reads, relationship extraction and
publication. The SQLite file was 402,231,296 bytes. Server resident memory
reached 1,237,472 KiB (1.18 GiB) after the full sequence including graph exploration.

This fixture stresses record count and sparse history. PR payloads are small,
creation dates precede the measured windows, and there are no realistic review
rounds, deployments, advisory histories or provider delays. Use the smaller
scenario seeder for workflow coverage. Large manifests, high churn, simultaneous
requests and live synchronization can have different costs.

### Rich organization benchmark

Run from the root after `just install`. Choose a fresh fixture directory. The
[ignored server test](../server/src/benchmark.rs) takes a private copy under
`target/` for every run. Only use a finished, closed fixture. The test starts
the production router on an ephemeral loopback port, runs the [Python client](../application/examples/measure.py)
and [two-tab Chromium client](../../web/measure.mjs), then removes its copy.
It requires Python 3, Node, Chromium and several GiB of free disk and memory.

```sh
just build-web
cargo run --release -p falcon-application --example organization -- target/rich-org --rich
FALCON_FIXTURE=target/rich-org FALCON_BROWSER=/sbin/chromium cargo test --release -p falcon --bin falcon organization_load -- --ignored --nocapture
```

The rich profile keeps 500 repositories, 250,000 PRs, 3,500 jobs and 731 days.
`org/repo-0` has 200 published versions with 100 distinct PRs each, ten candidate
PRs, 257 dependencies per inventory, 4,000 deployment attempts across two
environments and 32 advisory ranges spanning affected and patched versions.
Its PRs and every fifth PR elsewhere have ~4 KiB descriptions, comments and
reviews. The last 60 days change 1,000 active PRs per day including review and
diff data. Releases, deployments and advisories are historical inventories held
constant across observations. Seeding took 36.35 s, checkpoint p50/p95
4.78/29.46 ms, observation commit 11.88/78.15 ms; SQLite was 1,613,389,824 bytes.

Three release-build runs used separate copies of that database on Linux x86-64,
Intel Core i9-9900K (16 logical CPUs), 31 GiB RAM, Chromium 156.0.8078.79.
Each starts a fresh process. Times below are first / warm p50 / warm p95 in
ms (one first request then 20 repeats, nearest rank, full HTTP body). First
excludes startup; Work precedes matrix, which precedes repository reports, so
indexes are shared. Before paging the same page URLs returned the entire history.

| Endpoint | Baseline ms | Repository paging ms | Paging + job deltas ms | Bytes before → final |
| --- | ---: | ---: | ---: | ---: |
| Work | 277.09 / .44 / .46 | 279.64 / .43 / .50 | 281.87 / .45 / .50 | 46,986 |
| Matrix | 103.96 / .62 / .83 | 119.82 / .61 / .73 | 121.77 / .60 / .63 | 117,596 |
| Overview | 187.81 / 39.13 / 43.11 | 1.39 / .57 / .60 | 1.31 / .55 / .83 | 11,144,311 → 98,262 |
| Releases, second page | 39.28 / 39.32 / 40.28 | 7.65 / .58 / 1.00 | 7.24 / .56 / .58 | 11,144,311 → 104,141 |
| Production attempts, second page | 38.72 / 39.77 / 40.39 | .47 / .43 / .45 | .33 / .26 / .34 | 11,144,311 → 9,833 |
| Scope jobs | 2.97 / 2.61 / 2.94 | 3.29 / 2.70 / 3.00 | .64 / .60 / .71 | 925,231 → 42,470 |
| 30-day PR activity | 1084 / 2.91 / 3.42 | 1081 / 2.70 / 3.67 | 1103 / 2.78 / 3.51 | 271,410 |
| Service dependencies | 898 / 18.59 / 19.61 | 920 / 18.79 / 19.79 | 916 / 18.90 / 19.74 | 27,383 |

Two tabs then open concurrently. Usable means the first included-work button
or scope status is visible. The test simulates five sync publications 450 ms
apart (queued, running, timeout, retry, success), including a real SQLite
observation commit and a changed candidate PR title. Each tab consumes SSE.
Three parallel clients each make ten requests: matrix, overview and PR activity
with changing date ranges. Timings are p50/p95 in ms (p95 is the slowest of ten).
The test checks the baseline tag, membership, activity totals against repository
counts and the visible failure, recovery and refreshed title. It uses no providers.

| Measure | Baseline | Repository paging | Final |
| --- | ---: | ---: | ---: |
| Overview / Storage usable ms | 1,061 / 208 | 227 / 213 | 259 / 203 |
| Initial evidence requests / bytes | 101 / 7,782,830 | 1 / 3,954 | 1 / 3,954 |
| Refresh evidence requests / bytes | 101 / 7,782,813 | 1 / 3,937 | 1 / 3,937 |
| Refresh jobs requests / bytes | 5 / 4,626,160 | 5 / 4,626,160 | 5 / 844 |
| Concurrent overview ms | 55 / 97 | 2 / 12 | 3 / 12 |
| Concurrent matrix ms | 2 / 33 | 3 / 14 | 3 / 14 |
| Uncached activity ms | 1,089 / 1,649 | 1,075 / 1,639 | 1,348 / 2,214 |
| Server peak RSS KiB | 3,902,276 | 3,894,844 | 3,513,828 |
| Overview / Storage JS heap MiB | 59.9 / 21.8 | 8.5 / 18.8 | 8.4 / 11.9 |

The tabs also made four initial and ten refresh state requests, one initial and
one refresh repository request, one initial jobs request and one settings validation.
Bytes are response bodies excluding headers and the open event streams. Heap is
CDP used JS heap at the end, sensitive to GC. RSS includes test harness and
overlapping immutable snapshots. These are individual runs, not memory guarantees.

**Costs and regression checks.** Previously 200 releases × 4,000 deployments
meant 800,000 candidate pairs per full pass, plus reverse tag searches and a
second scan to serialize attempts. Revision-local SHA and environment indexes
move work to the first matrix request (~18 ms extra); release rows, deployment ID
lookups and verified fixes are lazy. Opening a release or component now adds a
request. A very large individual release still costs proportionally to its own
inventory and membership. Job publication compares compact projections once per
refresh revision; a removal can require a fresh scope summary. The final run
also omits unrelated candidate payloads from attempt pages. Uncached metrics
remain expensive and sensitive to competing CPU and memory loads.

The browser runner fails above one evidence request on Overview or revalidation,
at 128 KiB for Overview, 64 KiB for initial job summaries or 4 KiB total for
the five job updates. On comparable hardware investigate repeated warm p95
above 2 ms for either endpoint, Overview usability above 500 ms, uncached
activity p95 above 2.5 s, server peak above 4.5 GiB or either tab above 32 MiB.
Repeat on an idle host before attributing a timing or heap regression.

## Verify

```sh
cargo test -p falcon-demo -p falcon
just test-demo
```

Seeder tests cover reproducibility, edited scenarios, history, links, and output
isolation. Server tests exercise the seeded model through real query/detail,
delivery, and metrics APIs and reject all provider-access paths in demo mode.
`just test-demo` starts a separate server on port 4319 with a newly seeded database
and tests the browser without intercepting API responses. Install Chromium with
`just install-browser` first, or set `FALCON_BROWSER` to an installed executable.
The default demo retains 180 days of observations. Generated work spans both the selected and preceding 7-, 30-, and 90-day windows, including submitted reviews and merges. Use `--history-days` for a shorter or longer fixture.
