use falcon_core::store::Store;
use falcon_core::{
    metrics::{self, Filters},
    model::*,
};
use serde_json::json;

fn pr(id: &str, draft: bool) -> Item {
    serde_json::from_value(json!({
        "id":id, "key":id, "title":"Known in range", "url":"https://example.com",
        "source":"GitHub", "kind":"PullRequest", "scope":"org/repo",
        "stage":if draft { "InProgress" } else { "Review" }, "source_status":"OPEN",
        "people":["alex"], "description":"Original description", "updated_at":"",
        "ci":null, "merge_status":"BLOCKED",
        "raw":{"isDraft":draft, "author":{"login":"alex"}, "additions":2, "deletions":1,
            "createdAt":"2026-11-01T00:00:00Z", "closedAt":null, "mergedAt":null}
    }))
    .unwrap()
}

fn observation(at: &str, items: Vec<Item>) -> Observation {
    Observation {
        observed_at: at.parse().unwrap(),
        snapshot: Snapshot {
            items,
            ..Default::default()
        },
    }
}

fn timeline(history: Vec<Observation>) -> metrics::Timeline {
    let filters = Filters {
        start: "2026-11-01".into(),
        end: "2026-11-01".into(),
        ..Default::default()
    };
    metrics::timeline(
        &Config {
            repositories: vec!["org/repo".into()],
            ..Default::default()
        },
        history,
        &filters,
        &filters.range().unwrap(),
    )
}

#[test]
fn previous_period_uses_its_own_observations_and_diff_coverage() {
    let mut before = pr("a", false);
    before.raw["additions"] = json!(0);
    before.raw["deletions"] = json!(1);
    let mut after = before.clone();
    after.raw["additions"] = json!(8);
    after.raw["deletions"] = json!(3);
    let r = timeline(vec![
        observation("2026-10-31T12:00:00Z", vec![before]),
        observation("2026-11-01T12:00:00Z", vec![after]),
    ]);
    assert_eq!(r.previous_start, "2026-10-31");
    assert_eq!(r.previous_end, "2026-10-31");
    assert_eq!(r.trends["Lines added"].delta, 8.);
    assert_eq!(r.trends["Lines added"].percent, None);
    assert_eq!(r.trends["Lines removed"].percent, Some(200.));
    let r = timeline(vec![
        observation("2026-10-30T12:00:00Z", vec![pr("a", false)]),
        observation("2026-11-01T12:00:00Z", vec![pr("a", false)]),
    ]);
    assert!(r.trends.is_empty());
    assert!(
        r.dimensions["Summary"]
            .groups
            .iter()
            .all(|g| g.trend.is_none())
    );
}

#[test]
fn reviewer_attribution_is_independent_of_pr_participants_and_request_state() {
    let mut item = pr("reviewed", false);
    item.raw["reviewEvents"] = json!([{"author":{"login":"SaM"},"createdAt":"2026-11-01T04:00:00Z","submittedAt":"2026-11-01T05:00:00Z","state":"APPROVED"}]);
    let mut pending = pr("waiting", false);
    pending.raw["reviewRequests"] = json!([{"login":"SAM"}]);
    pending.raw["reviewTimeline"] = json!([{"__typename":"ReviewRequestedEvent","requestedReviewer":{"login":"sam"},"createdAt":"2026-11-01T10:00:00Z"}]);
    let config = Config {
        repositories: vec!["org/repo".into()],
        users: vec![Developer {
            name: "Sam Jones".into(),
            github: vec!["sam".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let filters = Filters {
        developer: "Sam Jones".into(),
        start: "2026-11-01".into(),
        end: "2026-11-01".into(),
        ..Default::default()
    };
    let r = metrics::timeline(
        &config,
        vec![observation("2026-11-01T12:00:00Z", vec![item, pending])],
        &filters,
        &filters.range().unwrap(),
    )
    .pull_requests;
    assert!(r.rows.is_empty());
    assert_eq!(r.reviews.rounds, 1);
    assert_eq!(r.activity["Sam Jones"].rounds, 1);
    assert_eq!(r.reviews.weighted, Some(1200.));
    assert_eq!(r.activity["Sam Jones"].seconds_per_line, r.reviews.weighted);
    assert_eq!(r.reviews.queue_age.median, Some(7200.));
    assert_eq!(r.reviews.items.len(), 2);
}

#[test]
fn snapshot_ci_shares_and_merge_size_bands_use_their_own_populations() {
    let mut a = pr("a", false);
    a.ci = Some("2 checks passed".into());
    a.raw["mergedAt"] = json!("2026-11-01T01:00:00Z");
    let b = pr("b", false);
    let mut ticket = pr("ticket", false);
    ticket.kind = Kind::Ticket;
    let r = timeline(vec![observation(
        "2026-11-01T12:00:00Z",
        vec![a, b, ticket],
    )]);
    assert_eq!(r.dimensions["CI"].total, 2);
    assert_eq!(r.dimensions["Summary"].total, 3);
    assert_eq!(
        r.dimensions["CI"]
            .groups
            .iter()
            .find(|g| g.label == "Passing")
            .unwrap()
            .share,
        Some(50.)
    );
    assert_eq!(
        r.pull_requests.merge_time_by_size["Under 100"].median,
        Some(3600.)
    );
}

#[test]
fn exact_and_later_successors_close_intervals_without_leaking_items_events_or_metadata() {
    for end in ["2026-11-02T00:00:00Z", "2026-11-04T12:00:00Z"] {
        let original = pr("pr", true);
        let mut future = pr("pr", false);
        future.title = "Post-range title".into();
        future.description = "Post-range description".into();
        future.people = vec!["future".into()];
        // Even a retrospectively discovered in-range event must not leak from
        // the successor, which exists only to establish an interval endpoint.
        future.raw = json!({"isDraft":false, "author":{"login":"future"},
            "createdAt":"2026-10-31T00:00:00Z", "closedAt":"2026-11-01T18:00:00Z",
            "mergedAt":"2026-11-01T18:00:00Z", "additions":999, "deletions":999});
        let mut successor = observation(end, vec![future, pr("post-range-only", false)]);
        successor.snapshot.edges.push(Edge {
            condition: Some("@merged".into()),
            from: "pr".into(),
            to: "post-range-only".into(),
            relation: Relation::DependsOn,
            evidence: "future".into(),
        });
        let report = timeline(vec![
            successor,
            observation("2026-11-01T00:00:00Z", vec![original]),
        ]);
        let row = &report.pull_requests.rows[0];
        assert_eq!(row.observed_hours, [("Draft".into(), 24.0)].into());
        assert_eq!(row.item.title, "Known in range");
        assert_eq!(row.item.description, "Original description");
        assert_eq!(row.author, "alex");
        assert_eq!(row.additions, Some(2));
        assert_eq!(row.deletions, Some(1));
        assert_eq!(row.opened, Some(true));
        assert_eq!(row.closed, Some(false));
        assert_eq!(row.merged, Some(false));
        assert_eq!(report.pull_requests.total.prs, 1);
        assert_eq!(report.pull_requests.total.opened, 1);
        assert_eq!(report.pull_requests.total.closed, 0);
        assert_eq!(report.pull_requests.total.merged, 0);
        assert!(!report.pull_requests.developers.contains_key("future"));
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0].title, "Known in range");
        assert!(report.edges.is_empty());
        assert!(
            report
                .metrics
                .iter()
                .all(|m| !m.items.contains(&"post-range-only".into()))
        );
        assert!(report.baseline.is_none());
        assert_eq!(report.points.len(), 1);
        assert_eq!(report.points[0].at, "2026-11-01T00:00:00Z");
        assert_eq!(report.observed_at.as_deref(), Some("2026-11-01T00:00:00Z"));
    }
}

#[test]
fn predecessor_and_successor_can_bracket_the_whole_range_without_inventing_daily_samples() {
    let report = timeline(vec![
        observation("2026-10-31T12:00:00Z", vec![pr("pr", true)]),
        observation("2026-11-03T12:00:00Z", vec![pr("pr", false)]),
    ]);
    assert_eq!(
        report.pull_requests.total.observed_hours,
        [("Draft".into(), 24.0)].into()
    );
    assert_eq!(report.baseline.unwrap().at, "2026-10-31T12:00:00Z");
    assert!(report.points.is_empty());
    assert!(report.items.is_empty());
    assert!(report.edges.is_empty());
    assert!(report.metrics.is_empty());
    assert!(report.observed_at.is_none());
}

#[test]
fn missing_boundaries_never_extrapolate_before_first_or_after_last_observation() {
    let report = timeline(vec![
        observation("2026-11-01T06:00:00Z", vec![pr("pr", true)]),
        observation("2026-11-01T12:00:00Z", vec![pr("pr", false)]),
    ]);
    assert_eq!(
        report.pull_requests.total.observed_hours,
        [("Draft".into(), 6.0)].into()
    );
    for at in ["2026-10-31T12:00:00Z", "2026-11-01T12:00:00Z"] {
        let report = timeline(vec![observation(at, vec![pr("pr", true)])]);
        assert_eq!(report.pull_requests.rows.len(), 1);
        // No measured interval is unavailable, not a fabricated zero-hour state.
        assert!(report.pull_requests.rows[0].observed_hours.is_empty());
        assert!(report.pull_requests.total.observed_hours.is_empty());
    }
    for history in [
        vec![],
        vec![observation(
            "2026-11-02T00:00:00Z",
            vec![pr("future", true)],
        )],
    ] {
        let report = timeline(history);
        assert!(report.pull_requests.rows.is_empty());
        assert!(report.pull_requests.total.observed_hours.is_empty());
        assert!(report.points.is_empty());
        assert!(report.items.is_empty());
        assert!(report.observed_at.is_none());
    }
}

#[test]
fn failed_scope_intervals_are_skipped_without_affecting_other_scopes_or_terminal_boundaries() {
    let mut failed = observation("2026-11-01T00:00:00Z", vec![pr("pr", true)]);
    failed.snapshot.errors = vec!["GitHub org/repo: unavailable".into()];
    let successful = observation("2026-11-01T06:00:00Z", vec![pr("pr", false)]);
    let mut unrelated_failure = observation("2026-11-01T12:00:00Z", vec![pr("pr", true)]);
    unrelated_failure.snapshot.errors = vec!["GitHub org/other: unavailable".into()];
    let mut terminal_failure = observation("2026-11-02T00:00:00Z", vec![pr("pr", false)]);
    terminal_failure.snapshot.errors = vec!["GitHub org/repo: unavailable".into()];
    let report = timeline(vec![
        failed,
        successful,
        unrelated_failure,
        terminal_failure,
    ]);
    assert_eq!(
        report.pull_requests.total.observed_hours,
        [("In review".into(), 6.0), ("Draft".into(), 12.0)].into()
    );
}

#[test]
fn utc_day_grouping_and_subsecond_intersection_keep_the_last_in_range_sample() {
    let report = timeline(vec![
        observation("2026-11-01T01:00:00+02:00", vec![pr("pr", true)]),
        observation("2026-11-01T23:59:59.500000000Z", vec![pr("pr", false)]),
        observation("2026-11-02T02:00:00+02:00", vec![pr("pr", true)]),
    ]);
    let hours = &report.pull_requests.total.observed_hours;
    assert!((hours["Draft"] - (24.0 - 0.5 / 3600.0)).abs() < 1e-12);
    assert!((hours["In review"] - 0.5 / 3600.0).abs() < 1e-12);
    assert_eq!(report.baseline.unwrap().at, "2026-10-31T23:00:00Z");
    assert_eq!(report.points.len(), 1);
    assert_eq!(report.points[0].at, "2026-11-01T23:59:59.500Z");
    assert_eq!(report.items[0].stage, Stage::Review);
}

#[test]
fn successor_cannot_change_filter_membership_or_supply_source_events_at_the_exclusive_end() {
    let mut original = pr("pr", true);
    original.raw["mergedAt"] = json!("2026-11-02T01:00:00+01:00");
    let history = vec![
        observation("2026-11-01T00:00:00Z", vec![original]),
        observation("2026-11-03T00:00:00Z", vec![pr("pr", false)]),
    ];
    let report = timeline(history.clone());
    assert_eq!(report.pull_requests.total.merged, 0);
    let filters = Filters {
        start: "2026-11-01".into(),
        end: "2026-11-01".into(),
        status: "Review".into(),
        ..Default::default()
    };
    let report = metrics::timeline(
        &Config {
            repositories: vec!["org/repo".into()],
            ..Default::default()
        },
        history,
        &filters,
        &filters.range().unwrap(),
    );
    assert!(report.pull_requests.rows.is_empty());
    assert!(report.items.is_empty());
}

#[test]
fn persisted_selection_keeps_only_nearest_brackets_with_exact_utc_nanosecond_ordering() {
    let path = std::env::temp_dir().join(format!(
        "falcon-history-brackets-{}-{}.sqlite",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ));
    let mut store = Store::open(&path).unwrap();
    // Deliberately insert out of timestamp order, including tied brackets and
    // a value one nanosecond before the exclusive end (Julian days round it up).
    for (at, label) in [
        ("2026-11-03T00:00:00Z", "too late"),
        ("2026-10-31T23:59:59.999999999Z", "tied predecessor first"),
        ("2026-11-01T00:00:00Z", "first in range"),
        ("2026-10-29T00:00:00Z", "too early"),
        ("2026-11-02T02:00:00+02:00", "successor first"),
        ("2026-11-02T01:59:59.999999999+02:00", "last in range"),
        ("2026-10-31T23:59:59.999999999Z", "predecessor last"),
        ("2026-11-02T00:00:00Z", "tied successor last"),
    ] {
        let mut sample = observation(at, vec![pr("pr", true)]);
        sample.snapshot.synced_at = label.into();
        store
            .commit_observation(&sample, &Vec::<String>::new())
            .unwrap();
    }
    // A mutable cache checkpoint must not act as either bracket.
    store
        .checkpoint(&Snapshot::default(), &Vec::<String>::new())
        .unwrap();
    drop(store);
    let store = Store::open(&path).unwrap();
    let filters = Filters {
        start: "2026-11-01".into(),
        end: "2026-11-01".into(),
        ..Default::default()
    };
    let history = store.observations(&filters.range().unwrap()).unwrap();
    assert_eq!(
        history
            .iter()
            .map(|s| s.snapshot.synced_at.as_str())
            .collect::<Vec<_>>(),
        vec![
            "predecessor last",
            "first in range",
            "last in range",
            "successor first"
        ]
    );
    assert_eq!(
        history[2].observed_at.to_rfc3339(),
        "2026-11-01T23:59:59.999999999+00:00"
    );
    assert_eq!(
        history[3].observed_at.to_rfc3339(),
        "2026-11-02T00:00:00+00:00"
    );
    let hours = timeline(history).pull_requests.total.observed_hours;
    assert_eq!(hours.len(), 1);
    assert!((hours["Draft"] - 24.0).abs() < 1e-12);
    drop(store);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn date_ranges_validate_once_and_use_inclusive_dates_with_exclusive_utc_endpoints() {
    let range = Filters {
        start: "2026-11-01".into(),
        end: "2026-11-01".into(),
        ..Default::default()
    }
    .range()
    .unwrap();
    assert_eq!(range.start.to_rfc3339(), "2026-11-01T00:00:00+00:00");
    assert_eq!(range.end.to_rfc3339(), "2026-11-02T00:00:00+00:00");
    for (start, end) in [
        ("2026-11-02", "2026-11-01"),
        ("2025-01-01", "2026-01-02"),
        ("2026-02-30", "2026-03-01"),
        ("", &chrono::NaiveDate::MIN.to_string()),
        (
            &chrono::NaiveDate::MAX.to_string(),
            &chrono::NaiveDate::MAX.to_string(),
        ),
    ] {
        assert!(
            Filters {
                start: start.into(),
                end: end.into(),
                ..Default::default()
            }
            .range()
            .is_err()
        );
    }
}
