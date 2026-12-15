use super::Workspace;
use falcon_core::{model::*, query};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize)]
pub struct Summary<'a> {
    id: &'a str,
    key: &'a str,
    title: &'a str,
    url: &'a str,
    source: Source,
    kind: Kind,
    scope: &'a str,
    stage: Stage,
    source_status: &'a str,
    people: &'a [String],
    updated_at: &'a str,
    ci: Option<CiSummary<'a>>,
    merge_status: Option<&'a str>,
}
impl<'a> From<&'a Item> for Summary<'a> {
    fn from(i: &'a Item) -> Self {
        Self {
            id: &i.id,
            key: &i.key,
            title: &i.title,
            url: &i.url,
            source: i.source,
            kind: i.kind,
            scope: &i.scope,
            stage: i.stage,
            source_status: &i.source_status,
            people: &i.people,
            updated_at: &i.updated_at,
            ci: i.ci_summary(),
            merge_status: i.merge_status(),
        }
    }
}
#[derive(Serialize)]
struct WorkRow<'a> {
    item: Summary<'a>,
    children: Vec<Summary<'a>>,
    blockers: Vec<&'a Edge>,
    groups: Vec<String>,
    age: Option<i64>,
    roles: Vec<String>,
}
#[derive(Deserialize)]
pub struct WorkQuery {
    #[serde(flatten)]
    filter: Filter,
    item_ids: Option<BTreeSet<String>>,
    collection: Option<Collection>,
    focus: Option<query::WorkFocus>,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
}
#[derive(Serialize)]
pub struct Page<'a> {
    rows: Vec<WorkRow<'a>>,
    total: usize,
    counts: query::WorkCounts,
    offset: usize,
    limit: usize,
    edges: Vec<&'a Edge>,
}
#[derive(Serialize)]
pub struct Detail<'a> {
    #[serde(flatten)]
    item: ItemDetail<'a>,
    pr_delivery: Option<query::PrDelivery<'a>>,
    work_evidence: query::WorkEvidence<'a>,
    neighborhood: Evidence<'a>,
}
#[derive(Serialize)]
pub(crate) struct ItemDetail<'a> {
    #[serde(flatten)]
    summary: Summary<'a>,
    description: &'a str,
    raw: &'a serde_json::Value,
    head: Option<&'a str>,
    checks: Vec<CheckRow<'a>>,
    check_error: Option<&'a str>,
    author_profiles: Vec<&'a str>,
    account_profiles: std::collections::BTreeMap<&'a str, Vec<&'a str>>,
}
#[derive(Serialize)]
struct CheckRow<'a> {
    #[serde(flatten)]
    row: &'a Check,
    outcome: Ci,
}
impl<'a> ItemDetail<'a> {
    pub(crate) fn new(item: &'a Item, identities: &falcon_core::identity::Identities<'a>) -> Self {
        Self {
            summary: item.into(),
            description: &item.description,
            raw: &item.raw,
            head: item.raw["headRefOid"].as_str(),
            checks: item
                .head_checks()
                .into_iter()
                .flat_map(|c| &c.rows)
                .map(|row| CheckRow {
                    row,
                    outcome: row.outcome(),
                })
                .collect(),
            check_error: item.raw["githubDetailError"].as_str(),
            author_profiles: item.raw["author"]["login"]
                .as_str()
                .filter(|_| item.source == Source::GitHub)
                .map(|login| identities.profiles(Source::GitHub, login).to_vec())
                .unwrap_or_default(),
            account_profiles: item
                .people
                .iter()
                .filter(|_| item.kind == Kind::Ticket)
                .map(|id| (id.as_str(), identities.profiles(item.source, id).to_vec()))
                .collect(),
        }
    }
}
#[derive(Deserialize)]
struct Collection {
    source: Source,
    scope: String,
}
#[derive(Deserialize)]
pub struct EvidenceQuery {
    pub ids: Vec<String>,
    #[serde(default)]
    pub implementations_only: bool,
}
#[derive(Serialize)]
pub struct Evidence<'a> {
    items: Vec<Summary<'a>>,
    edges: Vec<&'a Edge>,
    results: Vec<serde_json::Value>,
    truncated: bool,
}
#[derive(Serialize)]
pub struct ScopeCounts {
    source: Source,
    scope: String,
    total: usize,
    active: usize,
    review: usize,
}
impl Workspace {
    pub fn scope_counts(&self) -> Vec<ScopeCounts> {
        falcon_sources::scopes(&self.config)
            .into_iter()
            .map(|s| {
                let mut c = ScopeCounts {
                    source: s.source,
                    scope: s.scope,
                    total: 0,
                    active: 0,
                    review: 0,
                };
                for item in self.work().scoped(c.source, &c.scope) {
                    c.total += 1;
                    c.active += usize::from(item.stage != Stage::Done);
                    c.review += usize::from(item.stage == Stage::Review);
                }
                c
            })
            .collect()
    }
    pub fn evidence(&self, ids: &[String], implementations_only: bool) -> Evidence<'_> {
        use serde_json::json;
        let index = self.work();
        let mut selected = BTreeSet::new();
        let mut seen = std::collections::HashSet::new();
        let mut edges = Vec::new();
        let mut results = Vec::new();
        let mut truncated = false;
        for id in ids {
            if let Some(item) = index.item(id) {
                selected.insert(item.id.as_str());
            }
            for e in index.edges(id) {
                if (implementations_only && e.relation != Relation::Implements)
                    || !seen.insert(std::ptr::from_ref(e))
                {
                    continue;
                }
                if edges.len() >= 1000 {
                    truncated = true;
                    break;
                }
                edges.push(e);
                selected.insert(&e.from);
                selected.insert(&e.to);
                if e.relation == Relation::DependsOn {
                    let (met, deployment) = query::dependency_result(
                        &self.snapshot,
                        index.item(&e.to),
                        e.condition.as_deref(),
                    );
                    results.push(json!({"from":e.from,"to":e.to,"condition":e.condition,"met":met,"deployment":deployment.map(|d|json!({"id":d.id,"environment":d.environment,"sha":d.sha,"reference":d.reference,"created_at":d.created_at}))}));
                }
            }
        }
        Evidence {
            items: selected
                .into_iter()
                .filter_map(|id| index.item(id).map(Summary::from))
                .collect(),
            edges,
            results,
            truncated,
        }
    }
    pub fn detail(&self, id: &str) -> Option<Detail<'_>> {
        let index = self.work();
        let item = index.item(id)?;
        Some(Detail {
            item: ItemDetail::new(item, &falcon_core::identity::Identities::new(&self.config)),
            pr_delivery: query::pr_delivery(&self.snapshot, item),
            work_evidence: query::work_evidence(index, item),
            neighborhood: self.evidence(std::slice::from_ref(&item.id), false),
        })
    }
    pub fn page(&self, request: WorkQuery, favorites: BTreeSet<String>) -> Page<'_> {
        let preferences = Preferences {
            filter: request.filter,
            favorites,
            ..Default::default()
        };
        let index = self.work();
        let config = &self.config;
        let selected = request
            .collection
            .as_ref()
            .map(|s| query::Selection::Scope(s.source, &s.scope))
            .or_else(|| request.item_ids.as_ref().map(query::Selection::Ids));
        let limit = request.limit.unwrap_or(100).clamp(1, 200);
        let (counts, total, visible) = index.page(
            config,
            &preferences,
            selected,
            request.focus,
            request.offset,
            limit,
        );
        let rows: Vec<_> = visible
            .into_iter()
            .map(|item| WorkRow {
                item: item.into(),
                children: index.linked(&item.id).map(Summary::from).collect(),
                blockers: index.blockers(&item.id),
                groups: query::groups(index, config, item, preferences.filter.group),
                age: query::days_since_update(item),
                roles: query::roles(item, config, preferences.filter.developer.as_deref()),
            })
            .collect();
        let ids: BTreeSet<_> = rows
            .iter()
            .flat_map(|r| std::iter::once(r.item.id).chain(r.children.iter().map(|c| c.id)))
            .collect();
        let edges = ids
            .iter()
            .flat_map(|&id| index.edges(id).filter(move |e| e.from == id))
            .filter(|e| ids.contains(e.to.as_str()))
            .collect();
        Page {
            rows,
            total,
            counts,
            offset: request.offset,
            limit,
            edges,
        }
    }
}
