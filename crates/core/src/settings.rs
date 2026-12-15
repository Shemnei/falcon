use crate::model::*;
use anyhow::Result;
use serde::{Deserialize, Serialize};

impl SavedView {
    pub fn validate(&self) -> Result<()> {
        let path = self.path.as_str();
        anyhow::ensure!(
            matches!(
                path,
                "/work"
                    | "/delivery"
                    | "/deployments"
                    | "/releases"
                    | "/security"
                    | "/blockers"
                    | "/dependencies"
                    | "/metrics"
                    | "/inbox"
            ) || (path.starts_with("/repos/") || path.starts_with("/items/"))
                && path.len() > 7
                && !path[7..].contains(['/', '?', '#']),
            "Unknown workspace"
        );
        Ok(())
    }
}

/// Editable, isolated settings. Nothing reaches live state until the store commits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsDraft {
    pub config: Config,
    pub preferences: Preferences,
}

impl SettingsDraft {
    pub fn validate(&self) -> Result<()> {
        self.config.validate()?;
        anyhow::ensure!(
            self.preferences
                .views
                .keys()
                .all(|name| !name.trim().is_empty()),
            "Saved view names cannot be empty"
        );
        for view in self.preferences.views.values() {
            view.validate()?;
        }
        if let Some(name) = &self.preferences.default_view {
            anyhow::ensure!(
                self.preferences.views.contains_key(name),
                "Default view must refer to a saved view"
            );
        }
        Ok(())
    }

    pub fn rename_developer(&mut self, index: usize, name: String) {
        let previous = std::mem::replace(&mut self.config.users[index].name, name.clone());
        for filter in std::iter::once(&mut self.preferences.filter).chain(
            self.preferences
                .views
                .values_mut()
                .filter_map(|v| v.filter.as_mut()),
        ) {
            if filter.developer.as_ref() == Some(&previous) {
                filter.developer = Some(name.clone());
            }
        }
    }

    pub fn remove_developer(&mut self, index: usize) {
        let previous = self.config.users.remove(index).name;
        for filter in std::iter::once(&mut self.preferences.filter).chain(
            self.preferences
                .views
                .values_mut()
                .filter_map(|v| v.filter.as_mut()),
        ) {
            if filter.developer.as_ref() == Some(&previous) {
                filter.developer = None;
            }
        }
    }

    pub fn rename_view(&mut self, old: &str, new: &str) -> Result<()> {
        let new = new.trim();
        anyhow::ensure!(!new.is_empty(), "Enter a view name");
        if old == new {
            return Ok(());
        }
        anyhow::ensure!(
            !self.preferences.views.contains_key(new),
            "A view named {new} already exists"
        );
        let filter = self
            .preferences
            .views
            .remove(old)
            .ok_or_else(|| anyhow::anyhow!("View no longer exists"))?;
        self.preferences.views.insert(new.into(), filter);
        if self.preferences.default_view.as_deref() == Some(old) {
            self.preferences.default_view = Some(new.into());
        }
        Ok(())
    }

    pub fn remove_view(&mut self, name: &str) {
        self.preferences.views.remove(name);
        if self.preferences.default_view.as_deref() == Some(name) {
            self.preferences.default_view = None;
        }
    }

    pub fn scoped_snapshot(&self, snapshot: &Snapshot) -> Snapshot {
        let mut snapshot = snapshot.clone();
        use std::collections::HashSet;
        let repos: HashSet<_> = self.config.repositories.iter().collect();
        let teams: HashSet<_> = self.config.linear.iter().flat_map(|l| &l.teams).collect();
        let projects: HashSet<_> = self.config.jira.iter().flat_map(|j| &j.projects).collect();
        let prefix = self
            .config
            .jira
            .as_ref()
            .map(|j| format!("jira:{}:", j.base_url.trim_end_matches('/')))
            .unwrap_or_default();
        snapshot.items.retain(|item| match item.source {
            Source::GitHub => repos.contains(&item.scope),
            Source::Jira => projects.contains(&item.scope) && item.id.starts_with(&prefix),
            Source::Linear => teams.contains(&item.scope),
        });
        snapshot
            .repositories
            .retain(|repo| repos.contains(&repo.name));
        if snapshot.edges.is_empty() {
            return snapshot;
        }
        let ids: HashSet<_> = snapshot.items.iter().map(|item| item.id.as_str()).collect();
        snapshot
            .edges
            .retain(|edge| ids.contains(edge.from.as_str()));
        snapshot
    }

    /// Reuse the filtered pages while membership is stable. A removed scope
    /// shifts positions, so compare consecutive *unfiltered* samples and map
    /// only changed slots into their compacted positions.
    pub fn scope_history(&self, history: &mut [Observation]) {
        fn remap<T>(raw: &Records<T>, filtered: &Records<T>) -> Option<Vec<Option<usize>>> {
            if raw.shared_with(filtered) {
                return None;
            }
            let mut kept = filtered.handles().enumerate().peekable();
            Some(
                raw.handles()
                    .map(|record| {
                        if kept
                            .peek()
                            .is_some_and(|(_, v)| std::sync::Arc::ptr_eq(record, v))
                        {
                            kept.next().map(|(n, _)| n)
                        } else {
                            None
                        }
                    })
                    .collect(),
            )
        }
        fn project<T: Clone>(
            raw: &Records<T>,
            old: &Records<T>,
            filtered: &Records<T>,
            map: &Option<Vec<Option<usize>>>,
        ) -> Records<T> {
            let Some(map) = map else { return raw.clone() };
            let mut next = filtered.clone();
            for n in raw.changes(old) {
                if let Some(pos) = map[n] {
                    next.replace_shared(pos, raw.handle(n).clone());
                }
            }
            next
        }
        let Some((first, rest)) = history.split_first_mut() else {
            return;
        };
        let mut previous = first.snapshot.clone();
        first.snapshot = self.scoped_snapshot(&previous);
        let mut filtered = &first.snapshot;
        let mut items = remap(&previous.items, &filtered.items);
        let mut repos = remap(&previous.repositories, &filtered.repositories);
        for obs in rest {
            let s = &mut obs.snapshot;
            let stable = s.edges.shared_with(&previous.edges)
                && s.items.len() == previous.items.len()
                && s.repositories.len() == previous.repositories.len()
                && s.items.changes(&previous.items).all(|n| {
                    let (a, b) = (&s.items[n], &previous.items[n]);
                    a.source == b.source && a.scope == b.scope && a.id == b.id
                })
                && s.repositories
                    .changes(&previous.repositories)
                    .all(|n| s.repositories[n].name == previous.repositories[n].name);
            let raw = s.clone();
            if stable {
                s.items = project(&raw.items, &previous.items, &filtered.items, &items);
                s.repositories = project(
                    &raw.repositories,
                    &previous.repositories,
                    &filtered.repositories,
                    &repos,
                );
                s.edges = filtered.edges.clone();
            } else {
                *s = self.scoped_snapshot(&raw);
                items = remap(&raw.items, &s.items);
                repos = remap(&raw.repositories, &s.repositories);
            }
            previous = raw;
            filtered = s;
        }
    }
}
