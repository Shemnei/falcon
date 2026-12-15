use crate::{metrics::DateRange, model::Item};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

type At = DateTime<Utc>;
fn at(v: &Value) -> Option<At> {
    v.as_str()?.parse().ok()
}
fn login(v: &Value) -> Option<&str> {
    v["author"]["login"].as_str()
}

#[derive(Serialize)]
pub struct Round {
    pub reviewer: String,
    pub submitted: At,
    pub started: Option<At>,
    pub requested: Option<At>,
    pub ready: Option<At>,
    pub first: bool,
    pub approval: bool,
    pub state: String,
}
fn events(raw: &Value) -> Option<Vec<(At, &Value)>> {
    if raw["completeTimeline"] == false {
        return None;
    }
    let mut list = raw["reviewTimeline"]
        .as_array()?
        .iter()
        .map(|e| Some((at(&e["createdAt"])?, e)))
        .collect::<Option<Vec<_>>>()?;
    list.sort_by_key(|e| e.0);
    Some(list)
}
fn ready(raw: &Value, events: &[(At, &Value)], until: At) -> Option<At> {
    let first = events
        .iter()
        .find_map(|(_, e)| match e["__typename"].as_str() {
            Some("ReadyForReviewEvent") => Some(false),
            Some("ConvertToDraftEvent") => Some(true),
            _ => None,
        });
    let mut start = if first.or_else(|| raw["isDraft"].as_bool().map(|d| !d)) == Some(true) {
        at(&raw["createdAt"])
    } else {
        None
    };
    for (t, e) in events.iter().filter(|(t, _)| *t <= until) {
        match e["__typename"].as_str() {
            Some("ReadyForReviewEvent") => start = Some(*t),
            Some("ConvertToDraftEvent") => start = None,
            _ => {}
        }
    }
    start.filter(|t| *t <= until)
}
fn request(events: &[(At, &Value)], login: &str, until: At) -> Option<At> {
    events
        .iter()
        .rev()
        .find(|(t, e)| {
            *t <= until
                && e["requestedReviewer"]["login"]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(login))
        })
        .and_then(|(t, e)| (e["__typename"] == "ReviewRequestedEvent").then_some(*t))
}
fn submitted(raw: &Value) -> Vec<(At, &Value)> {
    let mut reviews = raw
        .get("reviewEvents")
        .unwrap_or_else(|| &raw["reviews"])
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| Some((at(&r["submittedAt"])?, r)))
        .filter(|(_, r)| r["state"] != "PENDING")
        .collect::<Vec<_>>();
    reviews.sort_by_key(|r| r.0);
    reviews
}

pub fn rounds(item: &Item, range: &DateRange) -> Vec<Round> {
    let raw = &item.raw;
    let reviews = submitted(raw);
    if !reviews
        .iter()
        .any(|(t, _)| *t >= range.start && *t < range.end)
    {
        return vec![];
    }
    let Some(author) = login(raw) else {
        return vec![];
    };
    let timeline = events(raw);
    let complete = raw["completeReviews"] == true;
    let mut prev = std::collections::BTreeMap::new();
    let mut first = true;
    let mut approval = true;
    let mut result = vec![];
    for (end, r) in reviews {
        let Some(who) = login(r) else { continue };
        if author.eq_ignore_ascii_case(who) {
            continue;
        }
        let last = prev.insert(who.to_ascii_lowercase(), end);
        let approved = r["state"] == "APPROVED";
        let start = timeline.as_deref().and_then(|ev| ready(raw, ev, end));
        if end >= range.start && end < range.end {
            result.push(Round {
                reviewer: who.into(),
                submitted: end,
                state: r["state"].as_str().unwrap_or("Unknown").into(),
                started: at(&r["createdAt"]).filter(|s| *s <= end),
                requested: timeline
                    .as_deref()
                    .and_then(|ev| request(ev, who, end))
                    .filter(|s| complete && last.is_none_or(|p| p < *s)),
                ready: start,
                first: complete && first && start.is_some(),
                approval: complete && approved && approval && start.is_some(),
            });
        }
        if start.is_some() || timeline.is_none() {
            first = false;
            if approved {
                approval = false;
            }
        }
    }
    result
}

pub fn waiting_since(item: &Item, reviewers: Option<&[String]>, now: At) -> Option<At> {
    let raw = &item.raw;
    let ev = events(raw)?;
    let reviews = submitted(raw);
    let pending = raw["reviewRequests"]
        .as_array()?
        .iter()
        .filter_map(|r| r["login"].as_str())
        .filter(|who| reviewers.is_none_or(|ids| ids.iter().any(|id| id.eq_ignore_ascii_case(who))))
        .filter_map(|who| {
            request(&ev, who, now).filter(|since| {
                !reviews.iter().any(|(t, r)| {
                    *t >= *since && login(r).is_some_and(|s| s.eq_ignore_ascii_case(who))
                })
            })
        })
        .min();
    if pending.is_some() || reviewers.is_some() || raw["completeReviews"] != true {
        return pending;
    }
    let since = ready(raw, &ev, now)?;
    let author = login(raw)?;
    (!reviews
        .iter()
        .any(|(t, r)| *t >= since && login(r).is_some_and(|s| !s.eq_ignore_ascii_case(author))))
    .then_some(since)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn review_rounds_use_distinct_clocks_and_ignore_self_reviews() {
        let day = "2026-11-10";
        let ts = |time: &str| format!("{day}T{time}:00Z");
        let mut item:Item=serde_json::from_value(json!({"id":"1","key":"PR1","title":"Test","url":"","scope":"org/api","stage":"Review","kind":"PullRequest","source":"GitHub","source_status":"OPEN","people":[],"description":"","updated_at":ts("12:00"),"raw":{
            "author":{"login":"author"},"createdAt":ts("06:00"),"isDraft":false,"completeReviews":true,"reviewTimeline":[{"__typename":"ReadyForReviewEvent","createdAt":ts("09:00")},{"__typename":"ReviewRequestedEvent","createdAt":ts("09:30"),"requestedReviewer":{"login":"sam"}}],
            "reviews":[{"author":{"login":"AUTHOR"},"submittedAt":ts("09:40"),"state":"COMMENTED"},{"author":{"login":"sam"},"createdAt":ts("10:00"),"submittedAt":ts("10:25"),"state":"COMMENTED"},{"author":{"login":"sam"},"submittedAt":ts("11:00"),"state":"APPROVED"}]}})).unwrap();
        let range = DateRange {
            start: ts("00:00").parse().unwrap(),
            end: ts("23:59").parse().unwrap(),
        };
        let rs = rounds(&item, &range);
        assert_eq!(rs.len(), 2);
        let r = &rs[0];
        assert!(r.first);
        assert_eq!((r.submitted - r.ready.unwrap()).num_minutes(), 85);
        assert_eq!((r.submitted - r.started.unwrap()).num_minutes(), 25);
        assert_eq!((r.submitted - r.requested.unwrap()).num_minutes(), 55);
        assert!(rs[1].approval);
        assert!(rs[1].started.is_none() && rs[1].requested.is_none());
        item.raw["completeReviews"] = false.into();
        item.raw["reviewTimeline"] = Value::Null;
        let r = &rounds(&item, &range)[0];
        assert!(!r.first && r.ready.is_none() && r.requested.is_none());
        assert!(r.started.is_some());
    }
}
