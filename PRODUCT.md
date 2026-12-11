# Falcon

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Individual developers and engineering leads are equally primary. A developer needs to decide what to pick up, review, or unblock next. A lead needs to trace dependencies across people and services and decide where the team needs help.

## Product Purpose

Falcon is a local, read-only workspace for understanding work spread across GitHub, Jira, and Linear. A developer looking at a review request and a lead investigating a blocked ticket should be able to follow the relationship between those records and identify a next action in the source system.

## Operating Context

Users opt in to repositories, Jira projects, and Linear teams. Developer profiles connect identities across sources. Switching profiles changes the view, not the credentials. Kanban, list, and graph views share search and filters so users can move from a personal queue to a dependency investigation without rebuilding their query. Favorites and saved views keep recurring investigations close at hand.

## Capabilities and Constraints

- GitHub, Jira, and Linear remain authoritative. SQLite stores cached source records, observations, and local workspace choices.
- The browser talks to a loopback Rust server. Source access and credentials stay outside the browser.
- Source adapters collect evidence. Rust defines metrics, attribution, filtering, coverage, and aggregation; reports carry values and drilldown evidence to the UI.

## Evidence on Hand

`just demo` runs the real workspace against an isolated synthetic database without authentication. The **Cross-service dependencies** saved view exercises PR stacks, cycles, and unresolved references. Editable scenarios live in `crates/demo`; `README.md` documents the workflows.

## Product Principles

1. Give personal triage and team investigation equal weight when deciding which workflows to support.
2. Keep the scope of each conclusion visible: whose work, which sources, and what evidence supports it.
3. Keep investigation local and let users act in the authoritative source.
