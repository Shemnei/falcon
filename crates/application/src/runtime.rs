use crate::Workspace;
use falcon_core::{metrics::DateRange, model::*, settings::SettingsDraft};
use falcon_sources::{Connections, Scope};
use falcon_storage::Store;
use serde::Serialize;
use std::{
    ops::{Deref, DerefMut},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, RwLock},
};
pub struct Runtime {
    pub catalog: crate::sync::Catalog,
    relationships: falcon_sources::relationships::Relationships,
    pub log_dir: Option<PathBuf>,
    pub demo_mode: bool,
    /// Persisted process generation: reconnects cannot mistake reset revisions for stale data.
    pub epoch: u64,
    pub background_refresh: bool,
    pub github_refresh: bool,
    pub store: Store,
    pub config: Config,
    pub preferences: Preferences,
    pub snapshot: Snapshot,
    /// Config and preferences form the atomic settings draft/CAS domain.
    pub settings_revision: u64,
    /// Invalidates derived queries only when source data or configuration changes.
    pub data_revision: u64,
    pub delivery_revision: u64,
    pub refresh_revision: u64,
    pub syncing: bool,
    pub status: String,
    pub jobs: Vec<crate::sync::SyncJob>,
}

impl Runtime {
    pub fn new(mut store: Store) -> anyhow::Result<Self> {
        let epoch = store.next_state_epoch()?;
        let demo_mode = store.demo_mode()?;
        let preferences = store.preferences()?;
        let config = store.config()?;
        let connections = Connections::new(&config);
        let mut jobs: Vec<crate::sync::SyncJob> = store.load_jobs()?;
        for job in &mut jobs {
            let scope = Scope {
                source: job.source,
                scope: job.scope.clone(),
            };
            job.delivery_revoked |= !connections.accepts_delivery(&scope, &job.identity);
            if job.delivery_revoked
                && let Some(progress) = &mut job.github
                && progress.component == falcon_sources::GitHubComponent::Upcoming
            {
                progress.cursor = Default::default();
                progress.next_due = 0;
            }
            if !connections.accepts_work(&scope, &job.identity) {
                job.last_success = None;
                job.state = "Superseded".into();
                job.error = None;
            } else if matches!(job.state.as_str(), "Queued" | "Running") {
                job.state = "Failed".into();
                job.error = Some("Previous refresh interrupted".into());
            }
        }
        Ok(Self {
            catalog: Default::default(),
            relationships: Default::default(),
            log_dir: None,
            demo_mode,
            epoch,
            background_refresh: !demo_mode && store.background_refresh()?,
            github_refresh: !demo_mode && store.github_refresh()?,
            jobs,
            config,
            preferences,
            snapshot: store.current()?,
            store,
            settings_revision: 0,
            data_revision: 0,
            delivery_revision: 0,
            refresh_revision: 0,
            syncing: false,
            status: if demo_mode {
                "Demo · synthetic data · live providers disabled"
            } else {
                "Ready"
            }
            .into(),
        })
    }

    pub fn apply_settings(&mut self, draft: SettingsDraft) -> anyhow::Result<()> {
        let runtime = self;
        let mut current = runtime.snapshot.clone();
        let original = Connections::new(&runtime.config);
        let connections = Connections::new(&draft.config);
        let retained = |source, name: &str| {
            let scope = Scope {
                source,
                scope: name.into(),
            };
            original
                .get(&scope)
                .is_some_and(|identity| connections.accepts_work(&scope, identity))
        };
        current
            .items
            .retain(|item| retained(item.source, &item.scope));
        current.errors.retain(|e| retained(e.source, &e.scope));
        current
            .repositories
            .retain(|repo| retained(Source::GitHub, &repo.name));
        for i in 0..current.repositories.len() {
            let repo = &current.repositories[i];
            let scope = Scope {
                source: Source::GitHub,
                scope: repo.name.clone(),
            };
            if original
                .get(&scope)
                .is_some_and(|identity| !connections.accepts_delivery(&scope, identity))
            {
                current.repositories[i].upcoming = Evidence::default();
            }
        }
        let mut jobs = runtime.jobs.clone();
        for job in &mut jobs {
            let scope = Scope {
                source: job.source,
                scope: job.scope.clone(),
            };
            job.delivery_revoked |= !connections.accepts_delivery(&scope, &job.identity);
            if job.delivery_revoked
                && let Some(progress) = &mut job.github
                && progress.component == falcon_sources::GitHubComponent::Upcoming
            {
                progress.cursor = Default::default();
                progress.next_due = 0;
            }
            if !connections.accepts_work(&scope, &job.identity) {
                job.last_success = None;
                job.state = "Superseded".into();
                job.error = None;
            }
        }
        runtime.derive(&mut current)?;
        let snapshot = runtime
            .store
            .apply_settings(&draft, &current, &jobs)
            .inspect_err(|_| {
                runtime.relationships = Default::default();
            })?;
        runtime.jobs = jobs;
        runtime.config = draft.config;
        runtime.preferences = draft.preferences;
        runtime.snapshot = snapshot;
        runtime.settings_revision += 1;
        runtime.data_revision += 1;
        runtime.status = "Settings saved".into();
        runtime.refresh_revision += 1;
        runtime.delivery_revision += 1;
        runtime.catalog = Default::default();
        Ok(())
    }
    fn derive(&mut self, current: &mut Snapshot) -> anyhow::Result<()> {
        let old = self.store.current()?;
        self.relationships.update(&old, current);
        Ok(())
    }
    pub fn persist(&mut self, at: Option<chrono::DateTime<chrono::Utc>>) -> anyhow::Result<()> {
        self.save_refresh(at, None)
    }
    pub(crate) fn checkpoint_batch(&mut self, changed: &[usize]) -> anyhow::Result<()> {
        self.save_refresh(None, Some(changed))
    }
    fn save_refresh(
        &mut self,
        at: Option<chrono::DateTime<chrono::Utc>>,
        changed: Option<&[usize]>,
    ) -> anyhow::Result<()> {
        let mut next = self.snapshot.clone();
        self.derive(&mut next)?;
        let result = if let Some(observed_at) = at {
            self.store.commit_observation(
                &Observation {
                    observed_at,
                    snapshot: next.clone(),
                },
                &self.jobs,
            )
        } else if let Some(positions) = changed {
            self.store.checkpoint_batch(&next, &self.jobs, positions)
        } else {
            self.store.checkpoint(&next, &self.jobs)
        };
        if result.is_ok() {
            self.snapshot = next;
        } else {
            self.snapshot = self.store.current()?;
            self.catalog = Default::default();
            self.relationships = Default::default();
            self.jobs = self.store.load_jobs()?;
            self.interrupt_jobs();
        }
        result
    }
    pub fn interrupt_jobs(&mut self) {
        for job in &mut self.jobs {
            if matches!(job.state.as_str(), "Queued" | "Running") {
                job.state = "Failed".into();
                job.error = Some("Refresh interrupted; retry this scope".into());
            }
        }
    }
    fn refresh_state(&self) -> RefreshState {
        RefreshState {
            epoch: self.epoch,
            revision: self.refresh_revision,
            syncing: self.syncing,
            status: self.status.clone(),
            job_count: self.jobs.len(),
            background_refresh: self.background_refresh,
            github_refresh: self.github_refresh,
        }
    }

    fn settings_state(&self) -> SettingsState {
        let mut environment = std::collections::BTreeMap::new();
        for name in self
            .config
            .jira
            .iter()
            .flat_map(|c| [&c.email_env, &c.token_env])
            .chain(self.config.linear.iter().map(|c| &c.token_env))
        {
            environment.insert(
                name.clone(),
                std::env::var(name).is_ok_and(|v| !v.is_empty()),
            );
        }
        SettingsState {
            demo_mode: self.demo_mode,
            epoch: self.epoch,
            revision: self.settings_revision,
            config: self.config.clone(),
            preferences: self.preferences.clone(),
            database: self.store.path().to_owned(),
            environment,
        }
    }
}

#[derive(Serialize)]
pub struct RefreshState {
    epoch: u64,
    revision: u64,
    syncing: bool,
    status: String,
    job_count: usize,
    background_refresh: bool,
    github_refresh: bool,
}

#[derive(Serialize)]
pub struct SettingsState {
    pub demo_mode: bool,
    epoch: u64,
    revision: u64,
    config: Config,
    pub preferences: Preferences,
    database: String,
    environment: std::collections::BTreeMap<String, bool>,
}

/// Writers serialize source publication and settings CAS. Readers only acquire
/// this short-lived pointer lock; no SQL or index construction under it.
pub struct Shared {
    writer: Mutex<Runtime>,
    published: RwLock<Arc<Published>>,
}
pub struct Published {
    pub jobs: Arc<crate::sync::JobFeed>,
    pub workspace: Arc<Workspace>,
    pub settings: Arc<SettingsState>,
    pub refresh: RefreshState,
    pub version: (u64, u64, u64),
    history_revision: u64,
}
impl Published {
    fn new(r: &Runtime, previous: Option<&Self>) -> Self {
        let previous = previous.filter(|p| p.version.0 == r.epoch);
        let version = (r.epoch, r.data_revision, r.delivery_revision);
        let history_revision = r.store.history_revision();
        let workspace = if let Some(old) = previous.filter(|old| {
            let s = &old.workspace.snapshot;
            old.version == version
                && old.history_revision == history_revision
                && s.items.shared_with(&r.snapshot.items)
                && s.edges.shared_with(&r.snapshot.edges)
                && s.repositories.shared_with(&r.snapshot.repositories)
                && old.workspace.config == r.config
                && s.errors == r.snapshot.errors
                && s.synced_at == r.snapshot.synced_at
        }) {
            old.workspace.clone()
        } else {
            let mut workspace = Workspace::new(r.snapshot.clone(), r.config.clone());
            if let Some(old) = previous {
                workspace.reuse(&old.workspace, old.history_revision == history_revision);
            }
            Arc::new(workspace)
        };
        let settings = previous
            .filter(|old| {
                old.settings.revision == r.settings_revision
                    && old.settings.config == r.config
                    && old.settings.demo_mode == r.demo_mode
                    && old.settings.preferences == r.preferences
                    && old.settings.database == r.store.path()
            })
            .map_or_else(|| Arc::new(r.settings_state()), |old| old.settings.clone());
        let jobs = match previous {
            Some(p)
                if p.refresh.revision == r.refresh_revision
                    && p.refresh.job_count == r.jobs.len() =>
            {
                p.jobs.clone()
            }
            _ => Arc::new(crate::sync::JobFeed::publish(
                r.epoch,
                r.refresh_revision,
                &r.jobs,
                previous.map(|p| p.jobs.as_ref()),
            )),
        };
        Self {
            jobs,
            workspace,
            history_revision,
            settings,
            refresh: r.refresh_state(),
            version,
        }
    }
}
impl Shared {
    pub fn new(runtime: Runtime) -> Self {
        Self {
            published: RwLock::new(Arc::new(Published::new(&runtime, None))),
            writer: Mutex::new(runtime),
        }
    }
    pub fn read(&self) -> Arc<Published> {
        self.published.read().unwrap().clone()
    }
    /// Pin only if the caller's workspace still matches the writer. Retry a
    /// raced read before combining new observations with an old configuration.
    pub(super) fn history(
        &self,
        workspace: &Workspace,
        range: &DateRange,
    ) -> anyhow::Result<Option<Vec<Observation>>> {
        let mut r = self.writer.lock().unwrap();
        if !std::ptr::eq(workspace, self.read().workspace.as_ref()) {
            return Ok(None);
        }
        if !std::path::Path::new(r.store.path()).is_file() {
            return r.store.observations(range).map(Some);
        }
        let reader = r.store.history_reader()?;
        drop(r);
        reader.observations(range).map(Some)
    }
    pub fn write(&self) -> Writer<'_> {
        Writer {
            guard: self.writer.lock().expect("workspace writer"),
            shared: self,
            dirty: false,
        }
    }
}
pub struct Writer<'a> {
    guard: MutexGuard<'a, Runtime>,
    shared: &'a Shared,
    dirty: bool,
}
impl Deref for Writer<'_> {
    type Target = Runtime;
    fn deref(&self) -> &Runtime {
        &self.guard
    }
}
impl DerefMut for Writer<'_> {
    fn deref_mut(&mut self) -> &mut Runtime {
        self.dirty = true;
        &mut self.guard
    }
}
impl Writer<'_> {
    /// Pin the exact commit before releasing the mutex; serialize it afterwards.
    pub fn publish(mut self) -> Arc<Published> {
        self.publish_inner()
    }
    fn publish_inner(&mut self) -> Arc<Published> {
        let old = self.shared.read();
        let next = Arc::new(Published::new(&self.guard, Some(&old)));
        *self.shared.published.write().unwrap() = next.clone();
        self.dirty = false;
        next
    }
}
impl Drop for Writer<'_> {
    fn drop(&mut self) {
        if self.dirty && !std::thread::panicking() {
            self.publish_inner();
        }
    }
}
