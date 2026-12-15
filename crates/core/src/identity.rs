//! GitHub logins are case insensitive. Jira account IDs and Linear IDs are opaque.
use crate::model::{Config, Developer, Item, Source};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

pub const UNMAPPED: &str = "Unmapped / unassigned";

fn key(source: Source, id: &str) -> Cow<'_, str> {
    if source == Source::GitHub && id.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(id.to_ascii_lowercase())
    } else {
        Cow::Borrowed(id)
    }
}

impl Developer {
    fn ids(&self, source: Source) -> &[String] {
        match source {
            Source::GitHub => &self.github,
            Source::Jira => &self.jira,
            Source::Linear => &self.linear,
        }
    }

    pub fn has_identity(&self, source: Source, id: &str) -> bool {
        !id.is_empty()
            && self.ids(source).iter().any(|candidate| match source {
                Source::GitHub => candidate.eq_ignore_ascii_case(id),
                _ => candidate == id,
            })
    }

    pub fn participates(&self, item: &Item) -> bool {
        item.people
            .iter()
            .any(|id| self.has_identity(item.source, id))
    }
}

/// Reverse index for bulk reports. One login may belong to several profiles.
#[derive(Default)]
pub struct Identities<'a> {
    names: HashMap<Source, HashMap<Cow<'a, str>, Vec<&'a str>>>,
    profiles: HashSet<&'a str>,
}

impl<'a> Identities<'a> {
    pub fn new(config: &'a Config) -> Self {
        let mut index = Self::default();
        for user in &config.users {
            index.profiles.insert(&user.name);
            for source in [Source::GitHub, Source::Jira, Source::Linear] {
                for id in user.ids(source).iter().filter(|id| !id.is_empty()) {
                    let names = index
                        .names
                        .entry(source)
                        .or_default()
                        .entry(key(source, id))
                        .or_default();
                    if !names.contains(&user.name.as_str()) {
                        names.push(&user.name);
                    }
                }
            }
        }
        index
    }

    pub fn profiles(&self, source: Source, id: &str) -> &[&'a str] {
        self.names
            .get(&source)
            .and_then(|by_id| by_id.get(key(source, id).as_ref()))
            .map_or(&[], Vec::as_slice)
    }

    pub fn is_profile(&self, name: &str) -> bool {
        self.profiles.contains(name)
    }

    pub fn participants(&self, item: &Item) -> Vec<&'a str> {
        let mut names = Vec::new();
        for id in &item.people {
            for &name in self.profiles(item.source, id) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    /// An unmapped login is an activity label, never a workspace profile.
    pub fn contributors(&self, login: &str, developer: &str, contributor: &str) -> Vec<String> {
        let names = self.profiles(Source::GitHub, login);
        if names.is_empty() {
            if !developer.is_empty() {
                return vec![];
            }
            let mut label = if login.is_empty() {
                "Unknown author".to_owned()
            } else {
                login.to_ascii_lowercase()
            };
            // A profile may have the same display name as an unrelated login.
            while self.is_profile(&label) {
                label.insert(0, '@');
            }
            return (contributor.is_empty() || label == contributor)
                .then_some(label)
                .into_iter()
                .collect();
        }
        if !contributor.is_empty() {
            return vec![];
        }
        names
            .iter()
            .filter(|&&name| developer.is_empty() || name == developer)
            .map(|&name| name.to_owned())
            .collect()
    }

    pub fn overlaps(&self, user: &Developer, source: Source) -> Vec<&'a str> {
        user.ids(source)
            .iter()
            .flat_map(|id| self.profiles(source, id))
            .copied()
            .filter(|&name| name != user.name)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}
