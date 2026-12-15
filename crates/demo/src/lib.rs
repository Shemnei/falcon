//! Offline scenario ingestion through the production model, relationship derivation,
//! and SQLite store. Provider HTTP/CLI adapters are deliberately outside this harness.
mod delivery;
mod items;
mod options;

pub use options::{HELP, Options};

use anyhow::{Context, Result, ensure};
use chrono::Duration;
use falcon_core::model::*;
use falcon_storage::Store;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub const DEFAULT_SCENARIO: &str = include_str!("../scenarios/mixed-services.json");

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub version: u32,
    pub name: String,
    pub config: Config,
    pub generated_per_source: usize,
    pub items: Vec<ItemSpec>,
    pub repositories: Vec<delivery::RepositorySpec>,
    #[serde(default)]
    pub expected_links: Vec<ExpectedLink>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ItemSpec {
    pub source: Source,
    pub scope: String,
    pub number: u32,
    pub title: String,
    pub stage: Stage,
    #[serde(default)]
    pub person: usize,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub comments: Vec<String>,
    #[serde(default)]
    pub native_blocked_by: Vec<String>,
    #[serde(default)]
    pub ci_failed: bool,
    #[serde(default)]
    pub merge_ready: bool,
    #[serde(default)]
    pub closed_unmerged: bool,
    #[serde(default)]
    pub created_days_ago: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedLink {
    pub from: String,
    pub to: String,
    pub relation: Relation,
    #[serde(default)]
    pub evidence_contains: String,
}

#[derive(Debug)]
pub struct Seeded {
    pub directory: PathBuf,
    pub items: usize,
    pub observations: usize,
}

impl Scenario {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let json = path
            .map(std::fs::read_to_string)
            .transpose()?
            .unwrap_or_else(|| DEFAULT_SCENARIO.into());
        let scenario: Self = serde_json::from_str(&json).context("Invalid demo scenario")?;
        scenario.validate()?;
        Ok(scenario)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1,
            "Unsupported scenario version: {}",
            self.version
        );
        self.config.validate()?;
        ensure!(
            !self.config.users.is_empty(),
            "Scenario needs at least one developer"
        );
        ensure!(
            self.generated_per_source <= 100,
            "generated_per_source must not exceed 100"
        );
        let mut keys = BTreeSet::new();
        for item in &self.items {
            ensure!(
                self.scopes(item.source).contains(&item.scope),
                "Unknown scope: {}",
                item.scope
            );
            ensure!(
                item.person < self.config.users.len(),
                "Unknown developer index: {}",
                item.person
            );
            ensure!(
                item.number > 0 && item.number < 10000,
                "Authored item numbers must be in 1..10000"
            );
            ensure!(
                item.created_days_ago
                    .is_none_or(|days| (1..=366).contains(&days)),
                "created_days_ago must be in 1..366"
            );
            ensure!(
                item.source == Source::Jira || item.native_blocked_by.is_empty(),
                "Native blocking links are supported only for Jira"
            );
            ensure!(
                item.source == Source::GitHub
                    || !(item.ci_failed || item.merge_ready || item.closed_unmerged),
                "PR flags require GitHub"
            );
            ensure!(
                !item.closed_unmerged || item.stage == Stage::Done,
                "closed_unmerged requires Done"
            );
            let key = items::key(item);
            ensure!(
                keys.insert(key.clone()),
                "Duplicate or ambiguous scenario key: {key}"
            );
        }
        let mut repositories = BTreeSet::new();
        for repository in &self.repositories {
            ensure!(
                self.config.repositories.contains(&repository.name),
                "Delivery scope not configured: {}",
                repository.name
            );
            ensure!(
                repositories.insert(&repository.name),
                "Duplicate delivery repository: {}",
                repository.name
            );
        }
        Ok(())
    }

    fn scopes(&self, source: Source) -> &[String] {
        match source {
            Source::GitHub => &self.config.repositories,
            Source::Jira => self
                .config
                .jira
                .as_ref()
                .map(|c| c.projects.as_slice())
                .unwrap_or_default(),
            Source::Linear => self
                .config
                .linear
                .as_ref()
                .map(|c| c.teams.as_slice())
                .unwrap_or_default(),
        }
    }

    fn expanded(&self, options: &Options) -> Vec<ItemSpec> {
        let mut specs = self.items.clone();
        let titles = [
            "Improve onboarding",
            "Harden authentication",
            "Optimize search",
            "Add audit history",
            "Fix retry handling",
            "Update dependency inventory",
        ];
        for source in [Source::GitHub, Source::Jira, Source::Linear] {
            let scopes = self.scopes(source);
            if scopes.is_empty() {
                continue;
            }
            for i in 0..self.generated_per_source * options.scale {
                let variation = items::variation(options.seed, &format!("{source:?}-{i}"));
                let description = self
                    .items
                    .iter()
                    .find(|item| item.source != source)
                    .map(|item| {
                        format!(
                            "Related context: {}. This ordinary reference is not a dependency.",
                            items::key(item)
                        )
                    })
                    .unwrap_or_default();
                specs.push(ItemSpec {
                    source,
                    scope: scopes[i % scopes.len()].clone(),
                    number: 10000 + i as u32,
                    title: format!(
                        "{} · {:?} {}",
                        titles[variation as usize % titles.len()],
                        source,
                        i + 1
                    ),
                    stage: if source == Source::GitHub {
                        [Stage::InProgress, Stage::Review, Stage::Review, Stage::Done][i % 4]
                    } else {
                        Stage::ALL[i % 5]
                    },
                    person: variation as usize % self.config.users.len(),
                    description,
                    comments: vec![
                        "Synthetic generated work for search, filtering, and pagination.".into(),
                    ],
                    native_blocked_by: vec![],
                    ci_failed: source == Source::GitHub && i % 7 == 0,
                    merge_ready: source == Source::GitHub && i % 3 == 0,
                    closed_unmerged: source == Source::GitHub && i % 12 == 3,
                    // Each cohort includes multiple stages. Keep opens, reviews and merges
                    // in both windows of the 7-, 30- and 90-day metrics presets.
                    created_days_ago: Some(
                        [21, 4, 11, 145, 38, 100, 53, 80][(i / 4) % 8] + (variation % 3) as u32,
                    ),
                });
            }
        }
        specs
    }

    pub fn snapshot(
        &self,
        options: &Options,
        at: chrono::DateTime<chrono::Utc>,
    ) -> Result<Snapshot> {
        self.validate()?;
        options.validate()?;
        ensure!(
            at <= options.at,
            "Snapshot cannot be after the reference instant"
        );
        let items = self
            .expanded(options)
            .iter()
            .filter_map(|spec| items::build(self, spec, options, at))
            .collect::<Vec<_>>();
        let edges = falcon_sources::relationships::derive(&items);
        let repositories = delivery::build(self, &items, options, at);
        Ok(Snapshot {
            synced_at: at.to_rfc3339(),
            items: items.into(),
            edges: edges.into(),
            repositories: repositories.into(),
            errors: vec![],
        })
    }

    pub fn assert_links(&self, snapshot: &Snapshot) -> Result<()> {
        let resolve = |key: &str| {
            snapshot
                .items
                .iter()
                .find(|item| item.key == key)
                .map(|item| item.id.as_str())
                .unwrap_or(key)
                .to_owned()
        };
        for expected in &self.expected_links {
            ensure!(
                snapshot
                    .edges
                    .iter()
                    .any(|edge| edge.from == resolve(&expected.from)
                        && edge.to == resolve(&expected.to)
                        && edge.relation == expected.relation
                        && edge.evidence.contains(&expected.evidence_contains)),
                "Missing expected {:?} link: {} -> {}",
                expected.relation,
                expected.from,
                expected.to
            );
        }
        Ok(())
    }
}

/// Creates a new directory atomically; no existing database is ever opened for seeding.
pub fn seed(options: &Options) -> Result<Seeded> {
    options.validate()?;
    let scenario = Scenario::load(options.scenario.as_deref())?;
    let latest = scenario.snapshot(options, options.at)?;
    scenario.assert_links(&latest)?;
    let directory = match &options.output {
        Some(path) => {
            std::fs::create_dir(path).with_context(|| {
                format!("Refusing to reuse or unable to create {}", path.display())
            })?;
            path.clone()
        }
        None => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo-runs");
            std::fs::create_dir_all(&root)?;
            let prefix = format!(
                "{}-{}",
                chrono::Utc::now().format("%Y%m%dT%H%M%S%f"),
                std::process::id()
            );
            let path = root.join(prefix);
            std::fs::create_dir(&path)?;
            path
        }
    };
    let directory = directory.canonicalize()?;
    let mut store = Store::open(&directory.join("falcon.sqlite"))?;
    let filter = Filter {
        tickets_first: true,
        include_done: true,
        ..Default::default()
    };
    let preferences = Preferences {
        favorites: latest
            .items
            .iter()
            .take(4)
            .map(|item| item.id.clone())
            .collect(),
        views: [
            (
                "Cross-service dependencies".into(),
                Filter {
                    text: "\"Dependency lab\"".into(),
                    view: View::Graph,
                    ..filter.clone()
                },
            ),
            (
                "Review and CI".into(),
                Filter {
                    text: "status:Review".into(),
                    tickets_first: false,
                    ..filter.clone()
                },
            ),
        ]
        .map(|(name, filter)| {
            (
                name,
                SavedView {
                    path: "/work".into(),
                    params: Default::default(),
                    filter: Some(filter),
                },
            )
        })
        .into(),
        filter,
        ..Default::default()
    };
    store.initialize_demo(&scenario.config, &preferences)?;
    for step in (0..=options.history_days * 2).rev() {
        let observed_at = options.at - Duration::hours(i64::from(step) * 12);
        let snapshot = if step == 0 {
            latest.clone()
        } else {
            scenario.snapshot(options, observed_at)?
        };
        store.commit_observation(
            &Observation {
                observed_at,
                snapshot,
            },
            &Vec::<serde_json::Value>::new(),
        )?;
    }
    let manifest =
        serde_json::json!({"fixture_version": 1, "options": options, "scenario": scenario});
    std::fs::write(
        directory.join("seed-manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    Ok(Seeded {
        directory,
        items: latest.items.len(),
        observations: (options.history_days * 2 + 1) as usize,
    })
}

#[cfg(test)]
mod tests;
