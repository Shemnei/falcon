use crate::{model::*, query};
use chrono::Datelike;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, OnceLock},
};

/// A validated inclusive date selection, represented as a half-open UTC interval.
#[derive(Clone)]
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
    /// Positions in Workload::items, in snapshot order.
    pub items: Vec<usize>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Filters {
    pub start: String,
    pub end: String,
    pub source: String,
    pub scope: String,
    pub developer: String,
    pub contributor: String,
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

#[derive(Clone, Serialize)]
pub struct Count {
    pub dimension: String,
    pub label: String,
    pub count: usize,
}
#[derive(Clone, Serialize)]
pub struct Point {
    pub at: String,
    pub counts: Vec<Count>,
}
pub struct Timeline {
    pub previous_start: String,
    pub previous_end: String,
    pub start: String,
    pub end: String,
    workload: OnceLock<Workload>,
    activity: OnceLock<Activity>,
    history: Vec<Observation>,
    range: DateRange,
    config: Config,
    filters: Filters,
}
pub struct Workload {
    pub dimensions: BTreeMap<String, Dimension>,
    pub metrics: Vec<Metric>,
    pub points: Vec<Point>,
    pub weekly: Vec<Point>,
    pub baseline: Option<Point>,
    pub observed_at: Option<String>,
    pub items: Vec<Arc<Item>>,
    pub edges: Records<Edge>,
}
pub struct Activity {
    pub trends: BTreeMap<String, Trend>,
    pub pull_requests: crate::pr_metrics::Report,
}

/// Explain the same populations used by workload, PR and review evidence.
pub fn definitions(dimension: &str) -> BTreeMap<&'static str, &'static str> {
    let entries: &[(&str, &str)] = match dimension {
        "Reviews" => &[
            (
                "Lines in reviewed PRs",
                "Additions plus deletions in the latest retained diff, once per unique reviewed PR. Both counts must be known.",
            ),
            (
                "Time to first review",
                "Ready for review to the PR’s first non-author submission while ready. Requires complete reviews and a known ready time, before filtering by reviewer.",
            ),
            (
                "Request to response",
                "Latest outstanding request for this reviewer to their submission. Excludes removed requests, requests already answered and incomplete timelines.",
            ),
            (
                "Review duration",
                "Review creation to submission for each round, including breaks. Missing or later starts are excluded.",
            ),
            (
                "Time to approval",
                "Ready for review to the first non-author approval while ready. Requires complete reviews and a known ready time.",
            ),
            (
                "Review time per line",
                "Total elapsed seconds divided by total changed lines across timed rounds. Each round uses the latest retained PR diff. Missing or zero-sized diffs are excluded.",
            ),
            (
                "Pending review requests",
                "One open PR per row at the last observation. Wait runs from its oldest known unanswered request for the selected reviewers. Unknown starts are excluded from timing.",
            ),
        ],
        "Pull requests" => &[
            (
                "Opened",
                "Authored PRs created in the UTC window, including those now closed. Missing creation times are excluded.",
            ),
            (
                "Closed (including merged)",
                "Authored PRs whose source close time falls in the UTC window, including merges. Missing event data is excluded.",
            ),
            (
                "Merged",
                "Authored PRs merged in the UTC window. A close without a merge does not count.",
            ),
            (
                "Time to merge",
                "Creation to merge for PRs merged in the UTC window, even if created earlier. Missing or reversed times are excluded. Size is additions plus deletions in the last retained diff.",
            ),
            (
                "Lines added",
                "Additions across the latest retained authored PR diffs, regardless of creation date. Both diff counts must be known.",
            ),
            (
                "Lines removed",
                "Deletions across the latest retained authored PR diffs, regardless of creation date. Both diff counts must be known.",
            ),
            ("Draft", "Estimated hours with the draft flag set."),
            (
                "Ready to merge",
                "Estimated hours on a non-draft head with passing CI and CLEAN merge status.",
            ),
            (
                "In review",
                "Estimated hours for other open non-draft PRs, including those missing checks.",
            ),
        ],
        "Summary" => &[
            (
                "All work",
                "All matching tickets and PRs, including completed work.",
            ),
            (
                "Active work",
                "Matching tickets and PRs outside Done, including backlog.",
            ),
            (
                "Blocked work",
                "Active items with at least one unmet explicit requirement, including unresolved targets. Each item counts once.",
            ),
            (
                "Review backlog",
                "Tickets and PRs in the Review stage, regardless of pending review requests.",
            ),
        ],
        "CI" => &[(
            "CI",
            "PRs grouped by head-specific check outcome. Tickets are excluded. Missing, incomplete and empty checks do not establish success.",
        )],
        "Developer" => &[(
            "Developer",
            "Matching work by participant. Shared accounts count for each mapped developer, once per item. Unmapped or unassigned work stays in a separate group.",
        )],
        "Status" => &[(
            "Status",
            "Matching tickets and PRs grouped by normalized workflow stage, not provider status text.",
        )],
        "Scope" => &[(
            "Scope",
            "Matching work by repository, Jira project or Linear team.",
        )],
        "Source" => &[(
            "Source",
            "Matching tickets and PRs grouped by authoritative provider.",
        )],
        _ => &[],
    };
    entries.iter().copied().collect()
}
impl Timeline {
    pub fn identities(&self) -> crate::identity::Identities<'_> {
        crate::identity::Identities::new(&self.config)
    }

    pub fn workload(&self) -> &Workload {
        self.workload
            .get_or_init(|| workload(&self.config, &self.history, &self.filters, &self.range))
    }

    /// A deep link into activity needs both reports. Share the scoped history
    /// and overlap the two independent scans only on the first such read.
    pub fn with_activity(&self) -> (&Workload, &Activity) {
        if self.workload.get().is_none() && self.activity.get().is_none() {
            std::thread::scope(|scope| {
                let workload = scope.spawn(|| self.workload());
                let activity = self.activity();
                (workload.join().expect("workload report"), activity)
            })
        } else {
            (self.workload(), self.activity())
        }
    }

    pub fn activity(&self) -> &Activity {
        self.activity.get_or_init(|| {
            let history = &self.history;
            let range = &self.range;
            let prior = range.previous();
            // Only the immediate predecessor and successor can extend an interval.
            let window = |r: &DateRange| {
                let first = history
                    .partition_point(|s| s.observed_at < r.start)
                    .saturating_sub(1);
                let end =
                    (history.partition_point(|s| s.observed_at < r.end) + 1).min(history.len());
                &history[first..end]
            };
            let observed = |r: &DateRange| {
                history
                    .iter()
                    .any(|s| s.observed_at >= r.start && s.observed_at < r.end)
            };
            let compare = observed(range) && observed(&prior);
            let current =
                || crate::pr_metrics::report(window(range), &self.config, &self.filters, range);
            let (pull_requests, previous) = if compare {
                std::thread::scope(|scope| {
                    let previous = scope.spawn(|| {
                        crate::pr_metrics::previous_measures(
                            window(&prior),
                            &self.config,
                            &self.filters,
                            &prior,
                        )
                    });
                    (current(), previous.join().expect("previous period"))
                })
            } else {
                (current(), BTreeMap::new())
            };
            let mut trends = BTreeMap::new();
            if compare {
                for (key, value) in pull_requests.measures() {
                    if let Some(t) = Trend::between(value, previous.get(&key).copied().flatten()) {
                        trends.insert(key, t);
                    }
                }
            }
            Activity {
                trends,
                pull_requests,
            }
        })
    }
}

#[derive(Default, Serialize)]
pub struct Dimension {
    pub groups: Vec<GroupCount>,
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
            labels.extend(
                [
                    Ci::Passed,
                    Ci::Failed,
                    Ci::Pending,
                    Ci::Cancelled,
                    Ci::Skipped,
                    Ci::Empty,
                    Ci::Incomplete,
                    Ci::Unavailable,
                ]
                .map(Ci::dimension),
            );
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
        result.insert(dim.into(), Dimension { groups, total });
    }
    result
}

impl Filters {
    pub(crate) fn matches(
        &self,
        item: &Item,
        config: &Config,
        search: &crate::search::Search,
    ) -> bool {
        (self.scope.is_empty() || item.scope == self.scope)
            && (self.source.is_empty() || format!("{:?}", item.source) == self.source)
            && (self.status.is_empty() || format!("{:?}", item.stage) == self.status)
            && (self.kind.is_empty() || format!("{:?}", item.kind) == self.kind)
            && search.matches(item, config, &Default::default())
    }
}

/// Maintain counts by changing only the positions touched since the previous
/// sample. Blocking is evaluated separately: its target or deployment can change
/// even if the source item did not. Only the last sample retains drilldown IDs.
struct Aggregate<'a> {
    filters: &'a Filters,
    config: &'a Config,
    search: crate::search::Search,
    names: crate::identity::Identities<'a>,
    counts: BTreeMap<(&'static str, &'a str), usize>,
    previous: Option<&'a Records<Item>>,
    dependencies: Option<Dependencies<'a>>,
}

/// Resolve edges once per topology. Positions remain valid when only evidence
/// changes; states and deployment conditions are still checked on every sample.
struct Dependencies<'a> {
    edges: &'a Records<Edge>,
    positions: Vec<(usize, Option<usize>, Option<&'a str>)>,
}
impl<'a> Dependencies<'a> {
    fn new(snapshot: &'a Snapshot) -> Self {
        let edges = &snapshot.edges;
        let mut positions = Vec::new();
        if edges.iter().any(|e| e.relation == Relation::DependsOn) {
            let ids: HashMap<_, _> = snapshot
                .items
                .iter()
                .enumerate()
                .map(|(n, i)| (i.id.as_str(), n))
                .collect();
            for e in edges.iter().filter(|e| e.relation == Relation::DependsOn) {
                if let Some(&from) = ids.get(e.from.as_str()) {
                    positions.push((
                        from,
                        ids.get(e.to.as_str()).copied(),
                        e.condition.as_deref(),
                    ));
                }
            }
        }
        Self { edges, positions }
    }
}
impl<'a> Aggregate<'a> {
    fn new(config: &'a Config, filters: &'a Filters) -> Self {
        Self {
            filters,
            config,
            search: crate::search::Search::parse(&filters.text),
            names: crate::identity::Identities::new(config),
            counts: Default::default(),
            previous: None,
            dependencies: None,
        }
    }
    fn visit(&self, item: &'a Item, mut add: impl FnMut(&'static str, &'a str)) -> bool {
        if !self.filters.matches(item, self.config, &self.search) {
            return false;
        }
        let mut names = self.names.participants(item);
        if names.is_empty() {
            names.push(crate::identity::UNMAPPED);
        }
        if !self.filters.developer.is_empty() && !names.contains(&self.filters.developer.as_str()) {
            return false;
        }
        add("Summary", "All work");
        add(
            "Source",
            match item.source {
                Source::GitHub => "GitHub",
                Source::Linear => "Linear",
                Source::Jira => "Jira",
            },
        );
        add("Scope", &item.scope);
        add("Status", item.stage.label());
        if item.stage != Stage::Done {
            add("Summary", "Active work");
        }
        if item.stage == Stage::Review {
            add("Summary", "Review backlog");
        }
        if let Some(ci) = item.ci() {
            add("CI", ci.dimension());
        }
        for name in names {
            add("Developer", name);
        }
        true
    }
    fn sample(
        &mut self,
        obs: &'a Observation,
        detail: bool,
    ) -> (Point, Vec<Arc<Item>>, Vec<Metric>) {
        let s = &obs.snapshot;
        let mut counts = std::mem::take(&mut self.counts);
        for name in ["All work", "Active work", "Blocked work", "Review backlog"] {
            counts.entry(("Summary", name)).or_default();
        }
        if let Some(old) = self.previous {
            for n in s.items.changes(old) {
                if n >= old.len() || n >= s.items.len() || old[n].id != s.items[n].id {
                    self.dependencies = None;
                }
                if n < old.len() {
                    self.visit(&old[n], |d, l| *counts.entry((d, l)).or_default() -= 1);
                }
                if n < s.items.len() {
                    self.visit(&s.items[n], |d, l| *counts.entry((d, l)).or_default() += 1);
                }
            }
        } else if !detail {
            for item in &s.items {
                self.visit(item, |d, l| *counts.entry((d, l)).or_default() += 1);
            }
        }
        self.previous = Some(&s.items);
        let mut blocked = HashSet::new();
        if self
            .dependencies
            .as_ref()
            .is_none_or(|d| !s.edges.shared_with(d.edges))
        {
            self.dependencies = Some(Dependencies::new(s));
        }
        for &(from, to, condition) in &self.dependencies.as_ref().unwrap().positions {
            let item = &s.items[from];
            if item.stage != Stage::Done
                && !query::dependency_result(s, to.map(|n| &s.items[n]), condition).0
                && self.visit(item, |_, _| {})
            {
                blocked.insert(from);
            }
        }
        counts.insert(("Summary", "Blocked work"), blocked.len());
        let mut items = Vec::new();
        let mut metrics = Vec::new();
        let mut buckets: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        if detail {
            for (pos, i) in s.items.handles().enumerate() {
                if self.visit(i, |d, l| {
                    buckets.entry((d, l)).or_default().push(items.len())
                }) {
                    if blocked.contains(&pos) {
                        buckets
                            .entry(("Summary", "Blocked work"))
                            .or_default()
                            .push(items.len());
                    }
                    items.push(i.clone());
                }
            }
            counts.extend(buckets.iter().map(|(&key, v)| (key, v.len())));
        }
        let point = Point {
            at: obs
                .observed_at
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
            counts: counts
                .iter()
                .filter(|((d, _), n)| **n > 0 || *d == "Summary")
                .map(|(&(d, l), &count)| Count {
                    dimension: d.into(),
                    label: l.into(),
                    count,
                })
                .collect(),
        };
        self.counts = counts;
        if detail {
            for c in &point.counts {
                let ids = buckets
                    .remove(&(c.dimension.as_str(), c.label.as_str()))
                    .unwrap_or_default();
                metrics.push(Metric {
                    dimension: c.dimension.clone(),
                    label: c.label.clone(),
                    items: ids,
                });
            }
        }
        (point, items, metrics)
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
    draft.scope_history(&mut history);
    let prior = range.previous();
    Timeline {
        previous_start: prior.start.date_naive().to_string(),
        previous_end: (prior.end.date_naive() - chrono::Duration::days(1)).to_string(),
        start: range.start.date_naive().to_string(),
        end: (range.end.date_naive() - chrono::Duration::days(1)).to_string(),
        workload: OnceLock::new(),
        activity: OnceLock::new(),
        range: range.clone(),
        filters: filters.clone(),
        config: draft.config,
        history,
    }
}

fn workload(
    config: &Config,
    history: &[Observation],
    filters: &Filters,
    range: &DateRange,
) -> Workload {
    let mut aggregate = Aggregate::new(config, filters);
    let mut daily = BTreeMap::new();
    for observation in history {
        if observation.observed_at >= range.start && observation.observed_at < range.end {
            daily.insert(observation.observed_at.date_naive(), observation);
        }
    }
    let latest = daily.values().next_back().copied();
    let mut points = Vec::new();
    let mut items = Vec::new();
    let mut metrics = Vec::new();
    // Start from the drilldown: its membership lengths are the initial counts.
    for (n, obs) in daily.values().rev().enumerate() {
        let (point, selected, groups) = aggregate.sample(obs, n == 0);
        points.push(point);
        if n == 0 {
            items = selected;
            metrics = groups;
        }
    }
    points.reverse();
    let baseline = history
        .iter()
        .rev()
        .find(|s| s.observed_at < range.start)
        .map(|s| aggregate.sample(s, false).0);
    // Sample the final recorded UTC snapshot in each ISO week, including partial weeks.
    let mut weeks = BTreeMap::new();
    for (date, point) in daily.keys().zip(&points) {
        weeks.insert(date.iso_week(), point);
    }
    let weekly = weeks.into_values().cloned().collect();
    let edges = latest.map(|s| s.snapshot.edges.clone()).unwrap_or_default();
    let prior = range.previous();
    let prior_point = baseline.as_ref().filter(|_| {
        history
            .iter()
            .any(|s| s.observed_at >= prior.start && s.observed_at < prior.end)
    });
    Workload {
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
        metrics,
        points,
        weekly,
        baseline,
        observed_at: latest.map(|s| {
            s.observed_at
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
        }),
        items,
        edges,
    }
}
