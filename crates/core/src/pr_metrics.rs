use crate::{
    metrics::{DateRange, Filters},
    model::*,
    query,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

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
    #[serde(skip)]
    pub item: std::sync::Arc<Item>,
    pub author: String,
    pub opened: Option<bool>,
    pub closed: Option<bool>,
    pub merged: Option<bool>,
    pub merge_seconds: Option<f64>,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub observed_hours: BTreeMap<String, f64>,
}

#[derive(Default, Serialize)]
pub struct Report {
    pub through: Option<DateTime<Utc>>,
    #[serde(skip)]
    pub last_seen: HashMap<String, DateTime<Utc>>,
    pub state_counts: BTreeMap<&'static str, usize>,
    #[serde(skip)]
    pub reviews: super::activity::Reviews,
    pub activity: BTreeMap<String, super::activity::Person>,
    pub merge_time: super::activity::Distribution,
    pub merge_time_by_size: BTreeMap<&'static str, super::activity::Distribution>,
    #[serde(skip)]
    pub rows: Vec<Row>,
    #[serde(skip)]
    pub evidence: BTreeMap<&'static str, Vec<usize>>,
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
    aggregate(history, config, filters, range, true)
}

pub(crate) fn previous_measures(
    history: &[Observation],
    config: &Config,
    filters: &Filters,
    range: &DateRange,
) -> BTreeMap<String, Option<f64>> {
    aggregate(history, config, filters, range, false).measures()
}

fn aggregate(
    history: &[Observation],
    config: &Config,
    filters: &Filters,
    range: &DateRange,
    detail: bool,
) -> Report {
    // The successor is an interval boundary only. Start with the latest known
    // population and recover earlier PRs only when a slot actually lost its ID.
    let known = &history[..history.partition_point(|s| s.observed_at < range.end)];
    let Some(last) = known.last() else {
        return Report::default();
    };
    let latest = &last.snapshot.items;
    let mut report = Report {
        through: Some(last.observed_at),
        ..Default::default()
    };
    let mut removed = HashMap::new();
    for pair in known.windows(2) {
        let (old, new) = (&pair[0].snapshot.items, &pair[1].snapshot.items);
        for i in old.changes(new).take_while(|&i| i < old.len()) {
            if i >= new.len()
                || new[i].id != old[i].id
                || new[i].kind != old[i].kind
                || new[i].source != old[i].source
            {
                let item = old.handle(i);
                if item.kind == Kind::PullRequest && item.source == Source::GitHub {
                    if detail {
                        report
                            .last_seen
                            .insert(item.id.clone(), pair[0].observed_at);
                    }
                    removed.insert(item.id.as_str(), item);
                }
            }
        }
    }
    let search = crate::search::Search::parse(&filters.text);
    let mut selected = Vec::with_capacity(latest.len());
    for i in latest
        .handles()
        .filter(|i| i.kind == Kind::PullRequest && i.source == Source::GitHub)
    {
        if !removed.is_empty() {
            removed.remove(i.id.as_str());
            report.last_seen.remove(&i.id);
        }
        if filters.matches(i, config, &search) {
            selected.push((i.id.as_str(), i));
        }
    }
    let absent: HashSet<_> = removed.keys().copied().collect();
    selected.extend(
        removed
            .into_iter()
            .filter(|(_, i)| filters.matches(i, config, &search)),
    );
    let make_row = |&(_, item): &(&str, &std::sync::Arc<Item>)| {
        let event = |key: &str| match item.raw.get(key)? {
            serde_json::Value::Null if key != "createdAt" => Some(false),
            v => v
                .as_str()
                .and_then(timestamp)
                .map(|at| at >= range.start && at < range.end),
        };
        let author = if detail || !filters.developer.is_empty() || !filters.contributor.is_empty() {
            item.raw["author"]["login"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        } else {
            String::new()
        };
        Row {
            author,
            opened: event("createdAt"),
            closed: event("closedAt"),
            merged: event("mergedAt"),
            merge_seconds: None,
            additions: item.raw["additions"].as_u64(),
            deletions: item.raw["deletions"].as_u64(),
            observed_hours: BTreeMap::new(),
            item: item.clone(),
        }
    };
    let mut merge_times = Vec::new();
    let mut sizes: BTreeMap<_, (usize, Vec<f64>)> = BTreeMap::new();
    let identities = crate::identity::Identities::new(config);
    if detail {
        // Resolve durations independently of current filter membership. A PR may
        // move slots or leave the cache before the end of the selected period.
        let hours = std::thread::scope(|scope| {
            let hours = scope.spawn(|| integrate(history, range));
            selected.sort_unstable_by_key(|&(id, _)| id);
            let chunk_size = selected.len().div_ceil(4).max(16_384);
            let chunks: Vec<_> = selected
                .chunks(chunk_size)
                .map(|chunk| scope.spawn(move || chunk.iter().map(make_row).collect::<Vec<_>>()))
                .collect();
            report.rows.reserve(selected.len());
            for chunk in chunks {
                report.rows.extend(chunk.join().expect("PR events"));
            }
            hours.join().expect("PR intervals")
        });
        for (id, states) in hours {
            if let Ok(pos) = selected.binary_search_by_key(&id, |&(id, _)| id) {
                report.rows[pos].observed_hours = states;
            }
        }
    }
    let mut position = 0;
    let mut aggregate_row = |row: &mut Row| {
        let contributors =
            |login: &str| identities.contributors(login, &filters.developer, &filters.contributor);
        let rounds = crate::review_metrics::rounds(&row.item, range)
            .into_iter()
            .filter_map(|r| {
                let names = contributors(&r.reviewer);
                (!names.is_empty()).then_some((r, names))
            })
            .collect::<Vec<_>>();
        report.reviews.record(row, &rounds, &mut report.activity);
        if last.observed_at >= range.start
            && row.item.stage != Stage::Done
            && !absent.contains(row.item.id.as_str())
        {
            let reviewers: Vec<_> = row.item.raw["reviewRequests"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| r["login"].as_str())
                .filter(|id| !contributors(id).is_empty())
                .map(str::to_owned)
                .collect();
            if !reviewers.is_empty() {
                report
                    .reviews
                    .pending(&row.item, &reviewers, last.observed_at);
            }
        }
        let authors = contributors(&row.author);
        if authors.is_empty() {
            return false;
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
            row.merge_seconds = row.item.raw["createdAt"]
                .as_str()
                .and_then(timestamp)
                .zip(row.item.raw["mergedAt"].as_str().and_then(timestamp))
                .map(|(a, b)| (b - a).as_seconds_f64())
                .filter(|v| *v >= 0.);
            if let Some(seconds) = row.merge_seconds {
                merge_times.push(seconds);
                bucket.1.push(seconds);
                if detail {
                    report.evidence.entry(band).or_default().push(position);
                }
            }
        }
        report.total.add(row);
        if !detail {
            return false;
        }
        for state in ["Draft", "In review", "Ready to merge"] {
            if row.observed_hours.contains_key(state) {
                report.evidence.entry(state).or_default().push(position);
                *report.state_counts.entry(state).or_default() += 1;
            }
        }
        for (measure, included) in [
            ("Opened", row.opened == Some(true)),
            ("Closed (including merged)", row.closed == Some(true)),
            ("Merged", row.merged == Some(true)),
            ("Time to merge", row.merge_seconds.is_some()),
            ("Diff size", row.additions.zip(row.deletions).is_some()),
        ] {
            if included {
                report.evidence.entry(measure).or_default().push(position);
            }
        }
        if let Some(total) = report.repositories.get_mut(&row.item.scope) {
            total.add(row);
        } else {
            report
                .repositories
                .entry(row.item.scope.clone())
                .or_default()
                .add(row);
        }
        for name in authors {
            report.developers.entry(name).or_default().add(row);
        }
        position += 1;
        true
    };
    if detail {
        report.rows.retain_mut(&mut aggregate_row);
        for name in report.developers.keys() {
            report.activity.entry(name.clone()).or_default();
        }
        for (name, person) in &mut report.activity {
            person.unmapped = !identities.is_profile(name);
        }
    } else {
        for mut row in selected.iter().map(make_row) {
            aggregate_row(&mut row);
        }
    }
    report.merge_time = super::activity::Distribution::new(merge_times, report.total.merged);
    report.merge_time_by_size = sizes
        .into_iter()
        .map(|(band, (n, s))| (band, super::activity::Distribution::new(s, n)))
        .collect();
    report.reviews.finish();
    report
}

/// A shared slot has the same state throughout its run. Close it once on
/// replacement/removal, changes in source coverage, or the last known boundary.
fn integrate<'a>(
    history: &'a [Observation],
    range: &DateRange,
) -> HashMap<&'a str, BTreeMap<String, f64>> {
    let mut hours = HashMap::<_, BTreeMap<_, f64>>::new();
    let Some(first) = history.first() else {
        return hours;
    };
    let mut starts = vec![first.observed_at; first.snapshot.items.len()];
    let mut failed = first.snapshot.failed_scopes();
    for (n, pair) in history.windows(2).enumerate() {
        let s = &pair[0].snapshot;
        let next = &pair[1].snapshot;
        let next_failed = next.failed_scopes();
        let until = pair[1].observed_at.min(range.end);
        let mut close = |i: usize| {
            let start = std::mem::replace(&mut starts[i], until).max(range.start);
            let item = &s.items[i];
            if start >= until
                || item.kind != Kind::PullRequest
                || item.stage == Stage::Done
                || failed.contains(&(item.source, item.scope.as_str()))
            {
                return;
            }
            *hours
                .entry(item.id.as_str())
                .or_default()
                .entry(query::pr_state(item).into())
                .or_default() += (until - start).as_seconds_f64() / 3600.;
        };
        if n + 2 == history.len() || failed != next_failed || until == range.end {
            (0..s.items.len()).for_each(close);
        } else {
            next.items
                .changes(&s.items)
                .take_while(|&i| i < s.items.len())
                .for_each(&mut close);
        }
        if until == range.end {
            break;
        }
        starts.resize(next.items.len(), until);
        failed = next_failed;
    }
    hours
}
