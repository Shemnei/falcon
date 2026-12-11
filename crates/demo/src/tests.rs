use super::*;
use falcon_core::{delivery::internal_dependencies, metrics::DateRange, pr_metrics, query};
use std::sync::atomic::{AtomicUsize, Ordering};

fn options() -> Options {
    Options {
        at: "2026-11-17T12:00:00Z".parse().unwrap(),
        ..Default::default()
    }
}

struct TestDirectory(PathBuf);
impl TestDirectory {
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo-tests");
        std::fs::create_dir_all(&root).unwrap();
        Self(root.join(format!(
            "{}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        )))
    }
}
impl Drop for TestDirectory {
    fn drop(&mut self) {
        // Only this test's uniquely allocated fixture directory is removed.
        if self.0.exists() {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
}

#[test]
fn mixed_services_have_real_relationships_roles_and_delivery_dependencies() {
    let scenario = Scenario::load(None).unwrap();
    let options = options();
    let snapshot = scenario.snapshot(&options, options.at).unwrap();
    scenario.assert_links(&snapshot).unwrap();
    assert_eq!(snapshot.items.len(), scenario.items.len() + 90);
    for source in [Source::GitHub, Source::Jira, Source::Linear] {
        assert!(snapshot.items.iter().any(|item| item.source == source));
    }
    let item = |key: &str| snapshot.items.iter().find(|item| item.key == key).unwrap();
    let related = item("falcon-demo/web#53");
    assert!(
        snapshot
            .edges
            .iter()
            .filter(|edge| edge.from == related.id)
            .all(|edge| edge.relation == Relation::Related)
    );
    let pr = item("falcon-demo/api#42");
    assert_eq!(
        query::roles(pr, &scenario.config, Some("Alex Morgan")),
        ["Author"]
    );
    assert_eq!(
        query::roles(pr, &scenario.config, Some("Sam Rivera")),
        ["Review requested", "Reviewer"]
    );
    assert!(
        item("falcon-demo/auth#31")
            .ci
            .as_ref()
            .unwrap()
            .contains("Failed")
    );
    assert!(item("falcon-demo/web#51").raw["isDraft"].as_bool().unwrap());
    let web = &snapshot.repositories[0];
    let internal =
        internal_dependencies(web.upcoming.value.as_ref().unwrap(), &snapshot.repositories);
    assert_eq!(internal[0].repositories, ["falcon-demo/api"]);
    assert!(
        !snapshot.repositories[1]
            .upcoming
            .value
            .as_ref()
            .unwrap()
            .inventory
            .status
            .is_fresh()
    );
    assert_eq!(
        snapshot.repositories[2].advisories.status.error(),
        scenario.repositories[2].advisories_error.as_deref()
    );
}

#[test]
fn generation_is_reproducible_scalable_and_varies_with_seed() {
    let scenario = Scenario::load(None).unwrap();
    let mut options = options();
    let snapshot = scenario.snapshot(&options, options.at).unwrap();
    let repeat = scenario.snapshot(&options, options.at).unwrap();
    assert_eq!(
        serde_json::to_value(&snapshot).unwrap(),
        serde_json::to_value(&repeat).unwrap()
    );
    options.seed += 1;
    let varied = scenario.snapshot(&options, options.at).unwrap();
    assert_ne!(
        serde_json::to_value(&snapshot).unwrap(),
        serde_json::to_value(varied).unwrap()
    );
    options.scale = 0;
    let authored = scenario.snapshot(&options, options.at).unwrap();
    assert_eq!(authored.items.len(), scenario.items.len());
    scenario.assert_links(&authored).unwrap();
    options.scale = 2;
    assert_eq!(
        scenario.snapshot(&options, options.at).unwrap().items.len(),
        scenario.items.len() + 180
    );
}

#[test]
fn seeding_persists_real_history_and_refuses_existing_directories() {
    let directory = TestDirectory::new();
    let options = Options {
        output: Some(directory.0.clone()),
        ..options()
    };
    let seeded = seed(&options).unwrap();
    assert_eq!(seeded.observations, 361);
    let store = Store::open(&seeded.directory.join("falcon.sqlite")).unwrap();
    assert!(store.load::<bool>("demo_mode").unwrap());
    assert!(!store.load::<bool>("background_refresh").unwrap());
    let config: Config = store.load("config").unwrap();
    let snapshot: Snapshot = store.load("snapshot").unwrap();
    assert_eq!(snapshot.items.len(), seeded.items);
    let range = DateRange {
        start: options.at - Duration::days(180),
        end: options.at + Duration::days(1),
    };
    let history = store.observations(&range).unwrap();
    assert_eq!(history.len(), seeded.observations);
    assert!(history.first().unwrap().snapshot.items.len() < snapshot.items.len());
    for observation in &history {
        for item in &observation.snapshot.items {
            assert!(
                item.updated_at
                    .parse::<chrono::DateTime<chrono::Utc>>()
                    .unwrap()
                    <= observation.observed_at
            );
            for field in ["createdAt", "closedAt", "mergedAt"] {
                if let Some(at) = item.raw[field].as_str() {
                    assert!(
                        at.parse::<chrono::DateTime<chrono::Utc>>().unwrap()
                            <= observation.observed_at
                    );
                }
            }
        }
    }
    let report = pr_metrics::report(&history, &config, &Default::default(), &range);
    assert!(report.total.opened > 0 && report.total.merged > 0);
    assert!(report.total.closed > report.total.merged);
    assert!(report.total.observed_hours.len() >= 3);
    for days in [7, 30, 90] {
        let end = (options.at.date_naive() + Duration::days(1))
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc();
        let current = DateRange {
            start: end - Duration::days(days),
            end,
        };
        for window in [current.previous(), current] {
            let r = pr_metrics::report(&history, &config, &Default::default(), &window);
            assert!(
                r.total.opened > 0 && r.merge_time.median.is_some() && r.reviews.weighted.is_some(),
                "missing PR/review samples for {days} days ending {}",
                window.end
            );
        }
    }
    let manifest: serde_json::Value = serde_json::from_slice(
        &std::fs::read(seeded.directory.join("seed-manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["options"]["seed"], options.seed);
    assert!(
        seed(&options)
            .unwrap_err()
            .to_string()
            .contains("Refusing to reuse")
    );
    assert_eq!(
        store.load::<Snapshot>("snapshot").unwrap().items.len(),
        seeded.items
    );
}

#[test]
fn options_and_scenarios_fail_before_creating_data() {
    assert!(Options::parse(["--scale".into(), "21".into()]).is_err());
    assert!(Options::parse(["--history-days".into(), "0".into()]).is_err());
    assert!(Options::parse(["--at".into(), "not-a-date".into()]).is_err());
    assert!(Options::parse(["--seed".into()]).is_err());
    assert!(Options::parse(["--sead".into(), "4".into()]).is_err());
    let parsed = Options::parse(["--at".into(), "2026-11-17".into()]).unwrap();
    assert_eq!(parsed.at, options().at);
    let mut scenario = Scenario::load(None).unwrap();
    scenario.items[0].scope = "NOT_CONFIGURED".into();
    assert!(scenario.validate().is_err());
    let mut scenario = Scenario::load(None).unwrap();
    scenario.items.push(scenario.items[0].clone());
    assert!(scenario.validate().is_err());
    let mut scenario = Scenario::load(None).unwrap();
    scenario.expected_links[0].to = "not-a-real-link".into();
    let snapshot = scenario.snapshot(&options(), options().at).unwrap();
    assert!(scenario.assert_links(&snapshot).is_err());
}

#[test]
fn editable_scenario_file_is_ingested_with_changed_content() {
    let directory = TestDirectory::new();
    std::fs::create_dir(&directory.0).unwrap();
    let scenario_path = directory.0.join("custom.json");
    let mut scenario = Scenario::load(None).unwrap();
    scenario.items[0].title = "Customized rollout title".into();
    std::fs::write(&scenario_path, serde_json::to_string(&scenario).unwrap()).unwrap();
    let options = Options {
        scenario: Some(scenario_path),
        output: Some(directory.0.join("run")),
        scale: 0,
        history_days: 1,
        ..options()
    };
    let seeded = seed(&options).unwrap();
    let store = Store::open(&seeded.directory.join("falcon.sqlite")).unwrap();
    let snapshot: Snapshot = store.load("snapshot").unwrap();
    assert_eq!(snapshot.items[0].title, "Customized rollout title");
    assert_eq!(snapshot.items.len(), scenario.items.len());
}
