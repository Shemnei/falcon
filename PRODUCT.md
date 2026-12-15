# Falcon

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Engineers and leads coordinating continuous delivery across services. They need to spot stalled changes, understand which versions and consumers are involved, and navigate to the ticket, pull request or deployment that explains the problem.

## Product Purpose

Falcon is a local, read-only delivery and dependency workspace. The unit of investigation is a service's release branch, compared with its last published release. Operators can follow included work, explicit requirements, package evidence and deployment attempts across GitHub, Jira and Linear.

## Operating Context

Users opt in to repositories, Jira projects, and Linear teams. Developer profiles connect identities across sources. Switching profiles changes the view, not the credentials. Kanban, list, and graph views share search and filters so users can move from a personal queue to a dependency investigation without rebuilding their query. Favorites and saved views keep recurring investigations close at hand.

Across delivery, work, dependencies and metrics, **Filters** determines inclusion and **Display** controls presentation. Selecting a record opens a resizable inspector beside the collection. Following related evidence keeps a trail back to the original selection. Full pages, tabs, searches, paging and graph traversal are addressable by URL. An explicit link wins over the startup view. Saved investigations, favorites and table layouts belong to the SQLite workspace; theme, density, sidebar and inspector dimensions belong to the browser.

## Entity investigations

Entity pages and inspectors put the delivery question first: what changed,
what needs attention, and where was it observed? Repository and release pages
share the matrix's conclusions. Tickets connect implementation PRs to release
and deployment evidence. Environment histories distinguish individual attempts
from confirmed successful deployments. Dependency and advisory pages show the
source evidence behind ownership and exposure conclusions.

Services, projects, teams, releases and environments retain browsable collections
below their overviews. Inspectors preserve the surrounding collection and support
following related records. Expanding work carries the selected tab and relationship
filters into the full page. Historical work remains scoped to its metrics observation.

## Capabilities and Constraints

- GitHub, Jira, and Linear remain authoritative. SQLite stores cached source records, observations, and local workspace choices.
- The browser talks to a loopback Rust server. Users can enter Jira and Linear credentials in Settings and submit them over loopback HTTP. Rust stores them in private, unencrypted files on Unix, separate from workspace settings. The browser can check saved status but cannot retrieve saved secrets. Provider calls, GitHub CLI authentication and environment credentials stay server-side.
- Source adapters collect evidence. Rust defines metrics, attribution, filtering, coverage, and aggregation; reports carry values and drilldown evidence to the UI.

## Evidence on Hand

`just demo` runs the real workspace against an isolated synthetic database without authentication. The **Cross-service dependencies** saved view exercises PR stacks, cycles, and unresolved references. Editable scenarios live in `crates/demo`; `README.md` documents the workflows.

## Release planning scope

Proposed, not scheduled. The question is **which planned work can we verify in this service’s candidate or published release?** A plan is an expectation. It cannot change inclusion, satisfy a dependency or certify a deployment.

| Source | Authoritative evidence |
| --- | --- |
| GitHub | Repository milestone ID, title, state, due date and explicit PR/issue membership describe intent. The configured branch and resolved SHA identify the candidate. A published release ID, tag, publication time and resolved commit identify an actual version. Compare each against its previous published baseline. |
| Jira | Site, project and version ID identify a plan. Preserve version name, release date, released/archived flags and issue `fixVersions` membership. A released flag is Jira’s assertion, not a GitHub publication. |
| Linear | Workspace and project ID identify a plan; retain project status, target date, team and explicit issue membership. An assigned project milestone narrows that membership by milestone ID. A cycle or label alone proves nothing about a release. |

Use an explicit local mapping from provider-scoped IDs to a service and candidate branch or publication ID. A multi-service plan has one comparison per service. Never join by title, dates or similar tag text. Keep source URLs, provider timestamps and observation times for each claim. Retain the candidate SHA on every observation, including when a branch advances. Never move a mapping to a published tag solely because its SHA matches.

Compare sets of stable work IDs. A compared PR establishes inclusion; a ticket needs an explicit implementation link to an included PR. Show every implementing PR, including partial coverage, and count a shared ticket once per service. With complete coverage distinguish **planned and included**, **planned only**, and **included only**. With missing permissions, partial pagination, stale plans, unresolved links or an unavailable comparison, mark the affected difference **unknown** and show the gap. A fresh empty result is valid only for the queried scope. Show conflicting targets or dates side by side with their sources; no provider wins by refresh order.

**Proposed offline scenario:** map a GitHub milestone, Jira fix version and Linear project to `falcon-demo/api`’s `release/1.x`. Follow `api#42` to `ENG-101` and `APP-201`. Include a second planned ticket without a PR, an unplanned included PR and conflicting target dates. Advance the branch, then publish a tag excluding the second ticket. Verify each comparison and its source links independently. Repeat with Linear unavailable: the missing membership must become unknown. No source writes or credentials are required.

Before scheduling, decide who maintains mappings, whether a Linear project or milestone is the default unit and how to confirm a candidate’s publication mapping. Keep editing and provider synchronization of plans out of scope.

## Product Principles

1. Start with rolling delivery. Personal triage, metrics and review queues support the investigation.
2. Keep the scope of each conclusion visible: whose work, which sources, and what evidence supports it.
3. Keep investigation local and let users act in the authoritative source.
4. Distinguish an observed deployment attempt from live traffic, a package identity match from a release requirement, and unavailable evidence from a successful check.
