use crate::{model::*, query};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A validated inclusive date selection, represented as a half-open UTC interval.
pub struct DateRange {
    pub start: chrono::DateTime<chrono::Utc>,
    pub end: chrono::DateTime<chrono::Utc>,
}
impl DateRange {
    pub fn previous(&self) -> Self {
        Self {
            start: self.start - (self.end - self.start),
            end: self.start,
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Trend {
    pub delta: f64,
    pub percent: Option<f64>,
}
impl Trend {
    fn between(current: Option<f64>, previous: Option<f64>) -> Option<Self> {
        let (a, b) = current.zip(previous)?;
        Some(Self {
            delta: a - b,
            percent: if b == 0. {
                None
            } else {
                Some(100. * (a - b) / b)
            },
        })
    }
}

#[derive(Serialize)]
pub struct Metric {
    pub dimension: String,
    pub label: String,
    pub items: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Filters {
    pub start: String,
    pub end: String,
    pub source: String,
    pub scope: String,
    pub developer: String,
    pub status: String,
    pub kind: String,
    pub text: String,
}

impl Filters {
    pub fn range(&self) -> anyhow::Result<DateRange> {
        let today = chrono::Utc::now().date_naive();
        let end = if self.end.is_empty() {
            today
        } else {
            chrono::NaiveDate::parse_from_str(&self.end, "%Y-%m-%d")?
        };
        let start = if self.start.is_empty() {
            end.checked_sub_signed(chrono::Duration::days(29))
                .ok_or_else(|| anyhow::anyhow!("Invalid start date"))?
        } else {
            chrono::NaiveDate::parse_from_str(&self.start, "%Y-%m-%d")?
        };
        anyhow::ensure!(
            start <= end && (end - start).num_days() <= 365,
            "Choose a date range of at most 366 days with start before end"
        );
        let exclusive_end = end
            .succ_opt()
            .ok_or_else(|| anyhow::anyhow!("Invalid end date"))?;
        Ok(DateRange {
            start: start.and_hms_opt(0, 0, 0).unwrap().and_utc(),
            end: exclusive_end.and_hms_opt(0, 0, 0).unwrap().and_utc(),
        })
    }
}

#[derive(Serialize)]
pub struct Count {
    pub dimension: String,
    pub label: String,
    pub count: usize,
}
#[derive(Serialize)]
pub struct Point {
    pub at: String,
    pub counts: Vec<Count>,
}
#[derive(Serialize)]
pub struct Timeline {
    pub previous_start: String,
    pub previous_end: String,
    pub trends: BTreeMap<String, Trend>,
    pub dimensions: BTreeMap<String, Dimension>,
    pub pull_requests: crate::pr_metrics::Report,
    pub metrics: Vec<Metric>,
    pub points: Vec<Point>,
    pub baseline: Option<Point>,
    pub observed_at: Option<String>,
    pub start: String,
    pub end: String,
    pub items: Vec<Item>,
    pub edges: Vec<Edge>,
}

#[derive(Default, Serialize)]
pub struct Dimension {
    pub groups: Vec<GroupCount>,
    pub highlights: Vec<GroupCount>,
    pub total: usize,
}
#[derive(Clone, Serialize)]
pub struct GroupCount {
    pub trend: Option<Trend>,
    pub dimension: String,
    pub label: String,
    pub current: Option<usize>,
    pub previous: Option<usize>,
    pub delta: Option<i64>,
    pub share: Option<f64>,
}
fn dimensions(
    points: &[Point],
    baseline: Option<&Point>,
    prior: Option<&Point>,
) -> BTreeMap<String, Dimension> {
    let latest = points.last();
    let mut result = BTreeMap::new();
    let all = latest
        .and_then(|p| {
            p.counts
                .iter()
                .find(|c| c.dimension == "Summary" && c.label == "All work")
        })
        .map_or(0, |c| c.count);
    let mut overview = Vec::new();
    for dim in ["Source", "Scope", "Status", "CI", "Developer", "Summary"] {
        let total = if dim == "CI" {
            latest
                .into_iter()
                .flat_map(|p| &p.counts)
                .filter(|c| c.dimension == dim)
                .map(|c| c.count)
                .sum()
        } else {
            all
        };
        let mut labels: std::collections::BTreeSet<&str> = points
            .iter()
            .chain(baseline)
            .flat_map(|p| &p.counts)
            .filter(|c| c.dimension == dim)
            .map(|c| c.label.as_str())
            .collect();
        if dim == "CI" && total > 0 {
            labels.extend(["Passing", "Failing", "Pending / other", "Unknown"]);
        }
        let mut groups = Vec::new();
        for label in labels {
            let count = |p: &Point| {
                p.counts
                    .iter()
                    .find(|c| c.dimension == dim && c.label == label)
                    .map_or(0, |c| c.count)
            };
            let current = latest.map(count);
            let previous = baseline.map(count);
            groups.push(GroupCount {
                trend: Trend::between(
                    current.map(|v| v as f64),
                    prior.map(count).map(|v| v as f64),
                ),
                dimension: dim.into(),
                label: label.into(),
                current,
                previous,
                delta: current.zip(previous).map(|(a, b)| a as i64 - b as i64),
                share: current
                    .filter(|_| total > 0)
                    .map(|n| 100. * n as f64 / total as f64),
            });
        }
        groups.sort_by(|a, b| b.current.cmp(&a.current).then(a.label.cmp(&b.label)));
        let highlights = match dim {
            "Summary" => overview.clone(),
            "Developer" => vec![],
            _ => {
                if let Some(g) = groups.first().filter(|g| g.current.unwrap_or_default() > 0) {
                    overview.push(g.clone());
                }
                groups
                    .iter()
                    .filter(|g| g.current.unwrap_or_default() > 0 || (dim == "CI" && total > 0))
                    .take(4)
                    .cloned()
                    .collect()
            }
        };
        result.insert(
            dim.into(),
            Dimension {
                groups,
                highlights,
                total,
            },
        );
    }
    result
}

pub(crate) fn filtered(snapshot: &Snapshot, config: &Config, filters: &Filters) -> Vec<Item> {
    let search = crate::search::Search::parse(&filters.text);
    let index = query::WorkIndex::new(snapshot);
    snapshot
        .items
        .iter()
        .filter(|item| {
            (filters.source.is_empty() || format!("{:?}", item.source) == filters.source)
                && (filters.scope.is_empty() || item.scope == filters.scope)
                && (filters.status.is_empty() || format!("{:?}", item.stage) == filters.status)
                && (filters.kind.is_empty() || format!("{:?}", item.kind) == filters.kind)
                && search.matches(item, config, &Default::default())
                && (filters.developer.is_empty()
                    || query::groups(&index, config, item, Group::Developer)
                        .contains(&filters.developer))
        })
        .cloned()
        .collect()
}

fn point(observation: &Observation, config: &Config, filters: &Filters) -> Point {
    let snapshot = &observation.snapshot;
    let selected = filtered(snapshot, config, filters);
    // Resolve blockers against the whole scoped snapshot, not only the filtered subset.
    let metrics = report_selected(snapshot, config, &selected);
    Point {
        at: observation
            .observed_at
            .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
        counts: metrics
            .into_iter()
            .map(|m| Count {
                dimension: m.dimension,
                label: m.label,
                count: m.items.len(),
            })
            .collect(),
    }
}

pub fn timeline(
    config: &Config,
    mut history: Vec<Observation>,
    filters: &Filters,
    range: &DateRange,
) -> Timeline {
    history.sort_by_key(|observation| observation.observed_at);
    let draft = crate::settings::SettingsDraft {
        config: config.clone(),
        preferences: Preferences::default(),
    };
    for observation in &mut history {
        observation.snapshot = draft.scoped_snapshot(&observation.snapshot);
    }
    let baseline = history
        .iter()
        .rev()
        .find(|s| s.observed_at < range.start)
        .map(|s| point(s, config, filters));
    let mut daily = BTreeMap::new();
    for observation in &history {
        if observation.observed_at >= range.start && observation.observed_at < range.end {
            daily.insert(observation.observed_at.date_naive(), observation);
        }
    }
    let latest = daily.values().next_back().copied();
    let items = latest
        .map(|s| filtered(&s.snapshot, config, filters))
        .unwrap_or_default();
    let metrics = latest
        .map(|s| report_selected(&s.snapshot, config, &items))
        .unwrap_or_default();
    let points: Vec<_> = daily.values().map(|s| point(s, config, filters)).collect();
    let edges = latest.map(|s| s.snapshot.edges.clone()).unwrap_or_default();
    let prior = range.previous();
    // Both reports get exactly one predecessor, their own observations, and one successor.
    let window = |r: &DateRange| {
        let first = history
            .partition_point(|s| s.observed_at < r.start)
            .saturating_sub(1);
        let end = (history.partition_point(|s| s.observed_at < r.end) + 1).min(history.len());
        &history[first..end]
    };
    let pull_requests = crate::pr_metrics::report(window(range), config, filters, range);
    let prior_point = baseline.as_ref().filter(|_| {
        history
            .iter()
            .any(|s| s.observed_at >= prior.start && s.observed_at < prior.end)
    });
    let mut trends = BTreeMap::new();
    if latest.is_some() && prior_point.is_some() {
        let previous =
            crate::pr_metrics::report(window(&prior), config, filters, &prior).measures();
        for (key, value) in pull_requests.measures() {
            if let Some(t) = Trend::between(value, previous.get(&key).copied().flatten()) {
                trends.insert(key, t);
            }
        }
    }
    Timeline {
        previous_start: prior.start.date_naive().to_string(),
        previous_end: (prior.end.date_naive() - chrono::Duration::days(1)).to_string(),
        trends,
        dimensions: dimensions(
            &points,
            baseline.as_ref().or_else(|| {
                if points.len() > 1 {
                    points.first()
                } else {
                    None
                }
            }),
            prior_point,
        ),
        pull_requests,
        metrics,
        points,
        baseline,
        observed_at: latest.map(|s| {
            s.observed_at
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
        }),
        start: range.start.date_naive().to_string(),
        end: (range.end.date_naive() - chrono::Duration::days(1)).to_string(),
        items,
        edges,
    }
}

/// Counts unique cached items, independently of ticket/PR nesting in work views.
fn report_selected(snapshot: &Snapshot, config: &Config, items: &[Item]) -> Vec<Metric> {
    let index = query::WorkIndex::new(snapshot);
    let mut buckets: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for item in items {
        let mut dimensions = vec![
            ("Summary", "All work".to_owned()),
            ("Source", format!("{:?}", item.source)),
            ("Scope", item.scope.clone()),
            ("Status", item.stage.label().to_owned()),
        ];
        if item.stage != Stage::Done {
            dimensions.push(("Summary", "Active work".into()));
            if !index.blockers(&item.id).is_empty() {
                dimensions.push(("Summary", "Blocked work".into()));
            }
            if item.stage == Stage::Review {
                dimensions.push(("Summary", "Review backlog".into()));
            }
        }
        if let Some(ci) = &item.ci {
            let status = if ci.starts_with("Failed") {
                "Failing"
            } else if ci.ends_with("checks passed") {
                "Passing"
            } else {
                "Pending / other"
            };
            dimensions.push(("CI", status.into()));
        } else if item.kind == Kind::PullRequest {
            dimensions.push(("CI", "Unknown".into()));
        }
        for name in query::groups(&index, config, item, Group::Developer) {
            dimensions.push(("Developer", name));
        }
        for (dimension, label) in dimensions {
            buckets
                .entry((dimension.into(), label))
                .or_default()
                .push(item.id.clone());
        }
    }
    for label in ["All work", "Active work", "Blocked work", "Review backlog"] {
        buckets.entry(("Summary".into(), label.into())).or_default();
    }
    buckets
        .into_iter()
        .map(|((dimension, label), mut items)| {
            items.sort();
            items.dedup();
            Metric {
                dimension,
                label,
                items,
            }
        })
        .collect()
}
