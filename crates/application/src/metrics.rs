//! One report per revision and filter selection. Paging and selection never
//! replay history, and raw evidence is sent only for the selected item.
use super::{runtime::Shared, work::Summary};
use falcon_core::{
    metrics::{self, DateRange, Filters, Timeline},
    model::Item,
};
use serde_json::{Value, json};
use std::{
    cmp::Ordering,
    collections::HashMap,
    sync::{Arc, Mutex},
};

pub(super) type Cache = Mutex<Option<(Filters, Arc<Timeline>)>>;
type Params = HashMap<String, String>;
impl Shared {
    pub fn report(&self, mut filters: Filters) -> anyhow::Result<Arc<Timeline>> {
        let range = filters.range()?;
        filters.start = range.start.date_naive().to_string();
        filters.end = range.end.date_naive().pred_opt().unwrap().to_string();
        loop {
            let view = self.read();
            let workspace = &view.workspace;
            let mut cache = workspace.metrics.lock().unwrap();
            if let Some((key, value)) = &*cache
                && *key == filters
            {
                return Ok(value.clone());
            }
            // Bound retained history even while building a replacement.
            cache.take();
            let Some(history) = self.history(
                workspace,
                &DateRange {
                    start: range.previous().start,
                    end: range.end,
                },
            )?
            else {
                continue;
            };
            let report = Arc::new(metrics::timeline(
                &workspace.config,
                history,
                &filters,
                &range,
            ));
            *cache = Some((filters, report.clone()));
            return Ok(report);
        }
    }
}

fn compare<T: PartialOrd>(a: Option<T>, b: Option<T>, descending: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => {
            let ord = a.partial_cmp(&b).unwrap_or(Ordering::Equal);
            if descending { ord.reverse() } else { ord }
        }
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        _ => Ordering::Equal,
    }
}
fn page<'a, T>(
    params: &Params,
    name: &str,
    rows: impl ExactSizeIterator<Item = &'a T>,
    cmp: impl Fn(&T, &T, &str, bool) -> Ordering,
) -> (usize, Vec<&'a T>) {
    const SIZE: usize = 50;
    let total = rows.len();
    let page = params
        .get(&format!("{name}.page"))
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or_default()
        .min(total.saturating_sub(1) / SIZE);
    let start = page * SIZE;
    let Some(key) = params.get(&format!("{name}.sort")) else {
        return (total, rows.skip(start).take(SIZE).collect());
    };
    let desc = params.contains_key(&format!("{name}.desc"));
    // Break ties by the canonical order so adjacent pages never overlap.
    let mut ranked: Vec<_> = rows.enumerate().collect();
    let order = |(i, a): &(usize, &T), (j, b): &(usize, &T)| cmp(a, b, key, desc).then(i.cmp(j));
    if start > 0 {
        ranked.select_nth_unstable_by(start, order);
    }
    let tail = &mut ranked[start..];
    if tail.len() > SIZE {
        tail.select_nth_unstable_by(SIZE, order);
    }
    let rows = &mut tail[..SIZE.min(total - start)];
    rows.sort_unstable_by(order);
    (total, rows.iter().map(|(_, r)| *r).collect())
}

pub fn project(timeline: &Timeline, params: &Params) -> Value {
    let get = |key: &str| params.get(key).map_or("", String::as_str);
    let dimension = match get("dimension") {
        "" => "Summary",
        d => d,
    };
    let (t, activity) = if matches!(dimension, "Reviews" | "Pull requests" | "Developer") {
        let (workload, activity) = timeline.with_activity();
        (workload, Some(activity))
    } else {
        (timeline.workload(), None)
    };
    let point = |p: &metrics::Point| json!({"at":p.at,"counts":p.counts.iter().filter(|c|c.dimension==dimension).collect::<Vec<_>>()});
    let mut result = json!({
        "definitions": metrics::definitions(dimension),
        "points":t.points.iter().map(point).collect::<Vec<_>>(),
        "weekly":t.weekly.iter().map(point).collect::<Vec<_>>(),
        "baseline":t.baseline.as_ref().map(point),
        "start":timeline.start, "end":timeline.end,
        "previous_start":timeline.previous_start, "previous_end":timeline.previous_end,
        "observed_at":t.observed_at, "dimensions":t.dimensions
    });
    if let Some(activity) = activity {
        result["trends"] = json!(activity.trends);
        let pr = &activity.pull_requests;
        let reviews = &pr.reviews;
        let mut pulls = json!(pr);
        if dimension == "Pull requests" {
            let measure = match get("prMeasure") {
                s if s.starts_with("Lines") => "Diff size",
                s => s,
            };
            let members = pr.evidence.get(measure).map_or(&[][..], Vec::as_slice);
            let selected: Box<dyn ExactSizeIterator<Item = &falcon_core::pr_metrics::Row>> =
                if measure.is_empty() {
                    Box::new(pr.rows.iter())
                } else {
                    Box::new(members.iter().map(|&n| &pr.rows[n]))
                };
            let (total, rows) = page(params, "pulls", selected, |a, b, key, d| match key {
                "name" => compare(Some(&a.item.key), Some(&b.item.key), d),
                "duration" => compare(a.merge_seconds, b.merge_seconds, d),
                "opened" => compare(a.opened, b.opened, d),
                "closed" => compare(a.closed, b.closed, d),
                "merged" => compare(a.merged, b.merged, d),
                "added" => compare(a.additions, b.additions, d),
                "removed" => compare(a.deletions, b.deletions, d),
                _ => compare(a.observed_hours.get(key), b.observed_hours.get(key), d),
            });
            pulls["matching"] = json!(total);
            pulls["rows"] = Value::Array(
                rows.into_iter()
                    .map(|r| {
                        let mut row = json!(r);
                        row["item"] = json!(Summary::from(r.item.as_ref()));
                        row
                    })
                    .collect(),
            );
        }
        if dimension == "Reviews" {
            let mut review = json!(reviews);
            let (total, diffs) =
                page(
                    params,
                    "diffs",
                    reviews.diffs.iter(),
                    |a, b, key, d| match key {
                        "pr" => compare(Some(&a.key), Some(&b.key), d),
                        "added" => compare(a.added, b.added, d),
                        "removed" => compare(a.removed, b.removed, d),
                        "files" => compare(a.files, b.files, d),
                        "rounds" => compare(Some(a.rounds), Some(b.rounds), d),
                        "reviewers" => compare(Some(a.reviewers), Some(b.reviewers), d),
                        _ => Ordering::Equal,
                    },
                );
            review["diff_count"] = json!(total);
            review["diffs"] = json!(diffs);
            let (_, pending) =
                page(
                    params,
                    "pending",
                    reviews.pending.iter(),
                    |a, b, key, d| match key {
                        "pr" => compare(Some(&a.key), Some(&b.key), d),
                        "wait" => compare(a.seconds, b.seconds, d),
                        _ => Ordering::Equal,
                    },
                );
            review["pending"] = json!(pending);
            review["max_wait"] = json!(
                reviews
                    .pending
                    .iter()
                    .filter_map(|p| p.seconds)
                    .fold(1., f64::max)
            );
            let timing = match get("measure") {
                "" | "Review time per line" => "Review duration",
                s => s,
            };
            if let Some(t) = reviews.timing.get(timing) {
                let (_, rounds) = page(params, "timing", t.rows.iter(), |a, b, key, d| match key {
                    "pr" => compare(Some(&a.key), Some(&b.key), d),
                    "reviewer" => compare(Some(&a.reviewer), Some(&b.reviewer), d),
                    "start" => compare(a.start, b.start, d),
                    "end" => compare(Some(a.submitted), Some(b.submitted), d),
                    "elapsed" => compare(a.seconds, b.seconds, d),
                    "size" => compare(a.changed_lines, b.changed_lines, d),
                    "rate" => compare(a.seconds_per_line, b.seconds_per_line, d),
                    _ => Ordering::Equal,
                });
                review["timing"][timing]["rows"] = json!(rounds);
            }
            pulls["reviews"] = review;
        }
        result["pull_requests"] = pulls;
    }
    let label = get("label");
    let members = t
        .metrics
        .iter()
        .find(|m| m.dimension == dimension && m.label == label)
        .map_or(&[][..], |m| m.items.as_slice());
    let selected: Box<dyn ExactSizeIterator<Item = &Item>> = if label.is_empty() {
        Box::new(t.items.iter().map(Arc::as_ref))
    } else {
        Box::new(members.iter().map(|&n| t.items[n].as_ref()))
    };
    let (total, items) = page(params, "drill", selected, |a, b, key, d| match key {
        "work" => compare(Some(&a.title), Some(&b.title), d),
        "scope" => compare(Some(&a.scope), Some(&b.scope), d),
        "status" => compare(Some(&a.source_status), Some(&b.source_status), d),
        _ => Ordering::Equal,
    });
    result["matching"] = json!(total);
    result["items"] = json!(items.into_iter().map(Summary::from).collect::<Vec<_>>());
    let id = get("item");
    let selected: Option<&Item> = if id.is_empty() {
        None
    } else {
        match get("dimension") {
            "Pull requests" => timeline
                .activity()
                .pull_requests
                .rows
                .iter()
                .map(|r| r.item.as_ref())
                .find(|i| i.id == id),
            "Reviews" => timeline
                .activity()
                .pull_requests
                .reviews
                .items
                .iter()
                .map(Arc::as_ref)
                .find(|i| i.id == id),
            _ => t.items.iter().map(Arc::as_ref).find(|i| i.id == id),
        }
    };
    if let Some(item) = selected {
        if matches!(dimension, "Reviews" | "Pull requests") {
            let pr = &timeline.activity().pull_requests;
            result["detail_observed_at"] = json!(pr.last_seen.get(id).copied().or(pr.through));
        }
        let edges: Vec<_> = t
            .edges
            .iter()
            .filter(|e| e.from == id || e.to == id)
            .take(1000)
            .collect();
        let ids: std::collections::HashSet<_> =
            edges.iter().flat_map(|e| [&e.from, &e.to]).collect();
        let mut items = vec![json!(super::work::ItemDetail::new(
            item,
            &timeline.identities()
        ))];
        items[0]["work_evidence"] = json!(falcon_core::query::historical_evidence(item, &edges));
        items.extend(
            t.items
                .iter()
                .filter(|i| i.id != id && ids.contains(&i.id))
                .map(|i| json!(Summary::from(i.as_ref()))),
        );
        result["detail"] = json!({"items":items,"edges":edges});
    }
    result
}
