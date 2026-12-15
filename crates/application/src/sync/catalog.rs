use super::*;
use std::collections::{HashMap, HashSet};
#[derive(Default)]
pub struct Catalog {
    by_id: HashMap<String, usize>,
    scopes: HashMap<(Source, String), Vec<usize>>,
    indexed: Records<Item>,
}
impl Catalog {
    pub fn index(&mut self, items: &Records<Item>) {
        if self.indexed.shared_with(items) {
            return;
        }
        self.by_id.clear();
        self.scopes.clear();
        for (i, item) in items.iter().enumerate() {
            self.insert(i, item);
        }
        self.indexed = items.clone();
    }
    fn insert(&mut self, i: usize, item: &Item) {
        self.by_id.insert(item.id.clone(), i);
        self.scopes
            .entry((item.source, item.scope.clone()))
            .or_default()
            .push(i);
    }
    pub fn position(&mut self, items: &Records<Item>, id: &str) -> Option<usize> {
        self.index(items);
        self.by_id.get(id).copied()
    }
    pub(super) fn detail_position(
        &mut self,
        items: &Records<Item>,
        target: &Item,
    ) -> Option<usize> {
        let pos = self.position(items, &target.id)?;
        let current = &items[pos];
        (current.scope == target.scope
            && current.source == target.source
            && current.updated_at == target.updated_at
            && current.raw["headRefOid"] == target.raw["headRefOid"])
            .then_some(pos)
    }
    pub(super) fn update_raw(
        &mut self,
        items: &mut Records<Item>,
        pos: usize,
        edit: impl FnOnce(&mut serde_json::Value),
    ) {
        edit(&mut items[pos].raw);
        self.indexed = items.clone();
    }
    pub fn reconcile(&mut self, items: &mut Records<Item>, scope: &Scope, seen: &HashSet<&str>) {
        self.index(items);
        if self
            .positions(items, scope)
            .iter()
            .any(|&n| !seen.contains(items[n].id.as_str()))
        {
            items.retain(|i| {
                i.source != scope.source || i.scope != scope.scope || seen.contains(i.id.as_str())
            });
            self.index(items);
        }
    }
    pub fn positions(&self, items: &Records<Item>, scope: &Scope) -> Vec<usize> {
        if !self.indexed.shared_with(items) {
            return items
                .iter()
                .enumerate()
                .filter(|(_, i)| i.source == scope.source && i.scope == scope.scope)
                .map(|(i, _)| i)
                .collect();
        }
        self.scopes
            .get(&(scope.source, scope.scope.clone()))
            .cloned()
            .unwrap_or_default()
    }
    pub fn merge(&mut self, snapshot: &mut Snapshot, scope: &Scope, result: ScopeResult) {
        let update_index = !result.items.is_empty() || !result.incremental;
        if update_index {
            self.index(&snapshot.items);
        }
        let mut seen = HashSet::new();
        for mut item in result.items {
            if !result.incremental {
                seen.insert(item.id.clone());
            }
            if let Some(&pos) = self.by_id.get(&item.id) {
                let previous = &snapshot.items[pos];
                // Discovery is a patch. Detail pages are complete item snapshots,
                // including intentionally cleared fields and pagination buffers.
                if scope.source == Source::GitHub && item.checks.is_none() {
                    let same_head = item.raw["headRefOid"]
                        .as_str()
                        .is_some_and(|sha| !sha.is_empty() && previous.raw["headRefOid"] == sha);
                    let mut raw = previous.raw.clone();
                    if let (Some(old), Some(patch)) = (raw.as_object_mut(), item.raw.as_object()) {
                        if !same_head {
                            // Only PR-wide discussion/history survives a force push.
                            old.retain(|k, _| {
                                matches!(
                                    k.as_str(),
                                    "comments"
                                        | "reviews"
                                        | "reviewEvents"
                                        | "reviewTimeline"
                                        | "completeReviews"
                                        | "completeTimeline"
                                )
                            });
                        }
                        old.extend(patch.clone());
                        item.raw = raw;
                    }
                    if same_head {
                        item.checks = previous.head_checks().cloned();
                    }
                    item.people.extend(
                        item.raw["reviews"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|r| r["author"]["login"].as_str().map(str::to_owned)),
                    );
                    item.people.sort();
                    item.people.dedup();
                }
                if previous.source != item.source || previous.scope != item.scope {
                    self.scopes
                        .get_mut(&(previous.source, previous.scope.clone()))
                        .unwrap()
                        .retain(|&i| i != pos);
                    self.scopes
                        .entry((item.source, item.scope.clone()))
                        .or_default()
                        .push(pos);
                }
                if previous != &item {
                    snapshot.items.replace_shared(pos, item.into());
                }
            } else {
                self.insert(snapshot.items.len(), &item);
                snapshot.items.push(item);
            }
        }
        if update_index {
            self.indexed = snapshot.items.clone();
        }
        if !result.incremental {
            self.reconcile(
                &mut snapshot.items,
                scope,
                &seen.iter().map(String::as_str).collect(),
            );
        }
        if let Some(repository) = result.repository {
            if !snapshot.repositories.iter().any(|r| r.name == scope.scope) {
                snapshot.repositories.push(Repository {
                    name: scope.scope.clone(),
                    ..Default::default()
                });
            }
            snapshot
                .repositories
                .find_mut(|r| r.name == scope.scope)
                .expect("repository inserted")
                .observe(repository, &chrono::Utc::now().to_rfc3339());
        }
    }
}
