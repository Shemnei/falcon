use crate::{
    metrics::{DateRange, Filters, filtered},
    model::*,
    query,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Default, Serialize)]
pub struct Totals {
    pub prs: usize,
    pub opened: usize,
    pub closed: usize,
    pub merged: usize,
    pub opened_coverage: usize,
    pub closed_coverage: usize,
    pub merged_coverage: usize,
    pub additions: u64,
    pub deletions: u64,
    pub lines_coverage: usize,
    pub observed_hours: BTreeMap<String, f64>,
}

#[derive(Serialize)]
pub struct Row {
    pub item: Item,
    pub author: String,
    pub opened: Option<bool>,
    pub closed: Option<bool>,
    pub merged: Option<bool>,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub observed_hours: BTreeMap<String, f64>,
}

#[derive(Default, Serialize)]
pub struct Report {
    pub reviews: super::activity::Reviews,
    pub activity: BTreeMap<String, super::activity::Person>,
    pub merge_time: super::activity::Distribution,
    pub merge_time_by_size: BTreeMap<&'static str, super::activity::Distribution>,
    pub rows: Vec<Row>,
    pub total: Totals,
    pub developers: BTreeMap<String, Totals>,
    pub repositories: BTreeMap<String, Totals>,
}

fn timestamp(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|at| at.with_timezone(&Utc))
}

impl Report {
    pub(crate) fn measures(&self) -> BTreeMap<String, Option<f64>> {
        let t = &self.total;
        let r = &self.reviews;
        let mut m: BTreeMap<String, _> = [
            ("Opened", (t.opened_coverage > 0).then_some(t.opened as f64)),
            (
                "Closed (including merged)",
                (t.closed_coverage > 0).then_some(t.closed as f64),
            ),
            ("Merged", (t.merged_coverage > 0).then_some(t.merged as f64)),
            (
                "Lines added",
                (t.lines_coverage > 0).then_some(t.additions as f64),
            ),
            (
                "Lines removed",
                (t.lines_coverage > 0).then_some(t.deletions as f64),
            ),
            ("Time to merge", self.merge_time.median),
            ("Lines in reviewed PRs", r.changed_lines.map(|n| n as f64)),
            ("Review time per line", r.weighted),
            ("Pending review requests", Some(r.pending.len() as f64)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        m.extend(
            r.timing
                .iter()
                .map(|(k, t)| (k.to_string(), t.distribution.median)),
        );
        m
    }
}

impl Totals {
    fn add(&mut self, row: &Row) {
        self.prs += 1;
        self.opened += usize::from(row.opened == Some(true));
        self.closed += usize::from(row.closed == Some(true));
        self.merged += usize::from(row.merged == Some(true));
        self.opened_coverage += usize::from(row.opened.is_some());
        self.closed_coverage += usize::from(row.closed.is_some());
        self.merged_coverage += usize::from(row.merged.is_some());
        if let (Some(additions), Some(deletions)) = (row.additions, row.deletions) {
            self.lines_coverage += 1;
            self.additions += additions;
            self.deletions += deletions;
        }
        for (state, hours) in &row.observed_hours {
            *self.observed_hours.entry(state.clone()).or_default() += hours;
        }
    }
}

/// Source timestamps count events. Durations integrate consecutive observations;
/// they never infer the state before the first or after the last observation.
/// History is chronological and includes available range-bracketing observations.
pub fn report(
    history: &[Observation],
    config: &Config,
    filters: &Filters,
    range: &DateRange,
) -> Report {
    // Metadata and source events are known only from observations before the end.
    // The successor is exclusively an interval boundary, never an item source.
    let mut latest = BTreeMap::new();
    for observation in history.iter().filter(|s| s.observed_at < range.end) {
        for item in &observation.snapshot.items {
            if item.kind == Kind::PullRequest && item.source == Source::GitHub {
                latest.insert(item.id.clone(), item.clone());
            }
        }
    }
    let selected = filtered(
        &Snapshot {
            items: latest.into_values().collect(),
            ..Default::default()
        },
        config,
        &Filters {
            developer: String::new(),
            ..filters.clone()
        },
    );
    let mut rows: BTreeMap<_, _> = selected
        .into_iter()
        .map(|item| {
            let event = |key: &str| match item.raw.get(key)? {
                serde_json::Value::Null if key != "createdAt" => Some(false),
                v => v
                    .as_str()
                    .and_then(timestamp)
                    .map(|at| at >= range.start && at < range.end),
            };
            let author = item.raw["author"]["login"]
                .as_str()
                .unwrap_or("Unknown")
                .to_owned();
            let row = Row {
                author,
                opened: event("createdAt"),
                closed: event("closedAt"),
                merged: event("mergedAt"),
                additions: item.raw["additions"].as_u64(),
                deletions: item.raw["deletions"].as_u64(),
                observed_hours: BTreeMap::new(),
                item,
            };
            (row.item.id.clone(), row)
        })
        .collect();
    for pair in history.windows(2) {
        // Construct consecutive observed intervals before intersecting the range.
        let snapshot = &pair[0].snapshot;
        let at = pair[0].observed_at.max(range.start);
        let until = pair[1].observed_at.min(range.end);
        if until <= at {
            continue;
        }
        let hours = (until - at).as_seconds_f64() / 3600.0;
        for item in &snapshot.items {
            // Failed sources retain stale records and cannot establish residence time.
            if snapshot
                .errors
                .iter()
                .any(|e| e.contains(&format!("GitHub {}:", item.scope)))
            {
                continue;
            }
            if let Some(row) = rows.get_mut(&item.id) {
                let state = query::pr_state(item);
                if state != "Closed" {
                    *row.observed_hours.entry(state.into()).or_default() += hours;
                }
            }
        }
    }
    let mut report = Report::default();
    let mut merge_times = Vec::new();
    let mut sizes: BTreeMap<_, (usize, Vec<f64>)> = BTreeMap::new();
    let observed = history
        .iter()
        .rev()
        .find(|s| s.observed_at < range.end && s.observed_at >= range.start);
    let observed_ids: std::collections::BTreeSet<_> = observed
        .into_iter()
        .flat_map(|s| &s.snapshot.items)
        .map(|i| &i.id)
        .collect();
    for row in rows.into_values() {
        let identity = |login: &str| {
            config
                .users
                .iter()
                .find(|u| u.github.iter().any(|id| id.eq_ignore_ascii_case(login)))
                .map(|u| u.name.clone())
                .unwrap_or_else(|| login.to_ascii_lowercase())
        };
        let matches = |name: &str| filters.developer.is_empty() || filters.developer == name;
        let rounds = crate::review_metrics::rounds(&row.item, range)
            .into_iter()
            .filter(|r| matches(&identity(&r.reviewer)))
            .collect::<Vec<_>>();
        report
            .reviews
            .record(&row, &rounds, &mut report.activity, identity);
        if let Some(obs) = observed
            .filter(|_| observed_ids.contains(&row.item.id) && row.item.stage != Stage::Done)
        {
            let reviewers: Vec<_> = row.item.raw["reviewRequests"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| r["login"].as_str())
                .filter(|id| matches(&identity(id)))
                .map(str::to_owned)
                .collect();
            if !reviewers.is_empty() {
                report
                    .reviews
                    .pending(&row.item, &reviewers, obs.observed_at);
            }
        }
        let name = identity(&row.author);
        if !matches(&name) {
            continue;
        }
        if row.merged == Some(true) {
            let band = match row.additions.zip(row.deletions).map(|(a, d)| a + d) {
                Some(0..=99) => "Under 100",
                Some(100..=499) => "100–499",
                Some(_) => "500 or more",
                None => "Unknown",
            };
            let bucket = sizes.entry(band).or_default();
            bucket.0 += 1;
            if let Some(seconds) = row.item.raw["createdAt"]
                .as_str()
                .and_then(timestamp)
                .zip(row.item.raw["mergedAt"].as_str().and_then(timestamp))
                .map(|(a, b)| (b - a).as_seconds_f64())
                .filter(|v| *v >= 0.)
            {
                merge_times.push(seconds);
                bucket.1.push(seconds);
            }
        }
        report.total.add(&row);
        report
            .repositories
            .entry(row.item.scope.clone())
            .or_default()
            .add(&row);
        report.activity.entry(name.clone()).or_default();
        report.developers.entry(name).or_default().add(&row);
        report.rows.push(row);
    }
    report.merge_time = super::activity::Distribution::new(merge_times, report.total.merged);
    report.merge_time_by_size = sizes
        .into_iter()
        .map(|(band, (n, s))| (band, super::activity::Distribution::new(s, n)))
        .collect();
    report.reviews.finish();
    report
}
