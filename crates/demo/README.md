# Synthetic workspace seeder

`falcon-demo` builds synthetic source records in Rust, derives links with
`falcon_sources::relationships::derive`, and persists the configuration, preferences,
cache, and observations through `falcon_core::store::Store`. The browser and API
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
