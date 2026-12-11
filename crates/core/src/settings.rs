use crate::model::*;
use anyhow::Result;
use serde::{Deserialize, Serialize};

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
        for filter in
            std::iter::once(&mut self.preferences.filter).chain(self.preferences.views.values_mut())
        {
            if filter.developer.as_ref() == Some(&previous) {
                filter.developer = Some(name.clone());
            }
        }
    }

    pub fn remove_developer(&mut self, index: usize) {
        let previous = self.config.users.remove(index).name;
        for filter in
            std::iter::once(&mut self.preferences.filter).chain(self.preferences.views.values_mut())
        {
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
        snapshot.items.retain(|item| match item.source {
            Source::GitHub => self.config.repositories.contains(&item.scope),
            Source::Jira => self.config.jira.as_ref().is_some_and(|jira| {
                jira.projects.contains(&item.scope)
                    && item
                        .id
                        .starts_with(&format!("jira:{}:", jira.base_url.trim_end_matches('/')))
            }),
            Source::Linear => self
                .config
                .linear
                .as_ref()
                .is_some_and(|linear| linear.teams.contains(&item.scope)),
        });
        snapshot
            .repositories
            .retain(|repo| self.config.repositories.contains(&repo.name));
        let ids: std::collections::BTreeSet<_> =
            snapshot.items.iter().map(|item| item.id.as_str()).collect();
        snapshot
            .edges
            .retain(|edge| ids.contains(edge.from.as_str()));
        snapshot
    }
}
