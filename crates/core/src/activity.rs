//! Review measures use submitted rounds, except diff size (unique reviewed PRs).
use crate::{
    model::Item,
    pr_metrics::Row,
    review_metrics::{Round, waiting_since},
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Serialize)]
pub struct Distribution {
    pub measured: usize,
    pub eligible: usize,
    pub median: Option<f64>,
    pub p90: Option<f64>,
}
impl Distribution {
    pub fn new(mut values: Vec<f64>, eligible: usize) -> Self {
        values.sort_by(f64::total_cmp);
        let n = values.len();
        Self {
            measured: n,
            eligible,
            median: (n > 0).then(|| (values[(n - 1) / 2] + values[n / 2]) / 2.),
            p90: (n > 0).then(|| values[(n * 9).div_ceil(10) - 1]),
        }
    }
}
#[derive(Default, Serialize)]
pub struct Person {
    pub rounds: usize,
    pub reviewed: usize,
    pub timed: usize,
    pub seconds_per_line: Option<f64>,
    #[serde(skip)]
    seconds: f64,
    #[serde(skip)]
    lines: u64,
}
#[derive(Serialize)]
pub struct Evidence {
    pub id: String,
    pub key: String,
    pub reviewer: String,
    pub start: Option<DateTime<Utc>>,
    pub submitted: DateTime<Utc>,
    pub seconds: Option<f64>,
    pub changed_lines: Option<u64>,
    pub seconds_per_line: Option<f64>,
}
#[derive(Default, Serialize)]
pub struct Timing {
    pub rows: Vec<Evidence>,
    pub distribution: Distribution,
}
#[derive(Serialize)]
pub struct Diff {
    pub id: String,
    pub key: String,
    pub added: Option<u64>,
    pub removed: Option<u64>,
    pub files: Option<u64>,
    pub rounds: usize,
    pub reviewers: usize,
}
#[derive(Serialize)]
pub struct Pending {
    pub id: String,
    pub key: String,
    pub seconds: Option<f64>,
}
#[derive(Default, Serialize)]
pub struct Reviews {
    pub items: Vec<Item>,
    pub diffs: Vec<Diff>,
    pub changed_lines: Option<u64>,
    pub known_diffs: usize,
    pub timing: BTreeMap<&'static str, Timing>,
    pub weighted: Option<f64>,
    pub timed: usize,
    pub rounds: usize,
    pub pending: Vec<Pending>,
    pub queue_age: Distribution,
    #[serde(skip)]
    seconds: f64,
    #[serde(skip)]
    lines: u64,
}
impl Reviews {
    pub(crate) fn record(
        &mut self,
        row: &Row,
        rounds: &[Round],
        people: &mut BTreeMap<String, Person>,
        identity: impl Fn(&str) -> String,
    ) {
        if rounds.is_empty() {
            return;
        }
        self.items.push(row.item.clone());
        let lines = row.additions.zip(row.deletions).map(|(a, d)| a + d);
        if let Some(n) = lines {
            *self.changed_lines.get_or_insert(0) += n;
            self.known_diffs += 1;
        }
        let mut reviewers = BTreeSet::new();
        for r in rounds {
            let name = identity(&r.reviewer);
            let p = people.entry(name.clone()).or_default();
            if reviewers.insert(name) {
                p.reviewed += 1;
            }
            p.rounds += 1;
            self.rounds += 1;
            for (measure, eligible, start) in [
                ("Review duration", true, r.started),
                ("Time to first review", r.first, r.ready),
                ("Request to response", true, r.requested),
                ("Time to approval", r.approval, r.ready),
            ] {
                if !eligible {
                    continue;
                }
                let seconds = start.map(|s| (r.submitted - s).as_seconds_f64());
                let sample = seconds.zip(lines.filter(|n| *n > 0));
                if measure == "Review duration"
                    && let Some((s, n)) = sample
                {
                    self.seconds += s;
                    self.lines += n;
                    self.timed += 1;
                    p.seconds += s;
                    p.lines += n;
                    p.timed += 1;
                    p.seconds_per_line = Some(p.seconds / p.lines as f64);
                }
                self.timing.entry(measure).or_default().rows.push(Evidence {
                    id: row.item.id.clone(),
                    key: row.item.key.clone(),
                    reviewer: r.reviewer.clone(),
                    start,
                    submitted: r.submitted,
                    seconds,
                    changed_lines: lines,
                    seconds_per_line: sample.map(|(s, n)| s / n as f64),
                });
            }
        }
        self.diffs.push(Diff {
            id: row.item.id.clone(),
            key: row.item.key.clone(),
            added: row.additions,
            removed: row.deletions,
            files: row.item.raw["changedFiles"].as_u64(),
            rounds: rounds.len(),
            reviewers: reviewers.len(),
        });
    }
    pub(crate) fn pending(&mut self, item: &Item, logins: &[String], at: DateTime<Utc>) {
        if !self.items.iter().any(|i| i.id == item.id) {
            self.items.push(item.clone());
        }
        self.pending.push(Pending {
            id: item.id.clone(),
            key: item.key.clone(),
            seconds: waiting_since(item, Some(logins), at).map(|s| (at - s).as_seconds_f64()),
        });
    }
    pub(crate) fn finish(&mut self) {
        self.weighted = (self.lines > 0).then_some(self.seconds / self.lines as f64);
        for t in self.timing.values_mut() {
            t.rows.sort_by_key(|r| std::cmp::Reverse(r.submitted));
            t.distribution = Distribution::new(
                t.rows.iter().filter_map(|r| r.seconds).collect(),
                t.rows.len(),
            );
        }
        self.pending.sort_by(|a, b| {
            b.seconds
                .partial_cmp(&a.seconds)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        self.queue_age = Distribution::new(
            self.pending.iter().filter_map(|p| p.seconds).collect(),
            self.pending.len(),
        );
    }
}
