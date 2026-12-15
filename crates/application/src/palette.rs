use super::{Workspace, work::Summary};
use falcon_core::identity::Identities;
use falcon_core::model::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct PaletteQuery {
    text: String,
    kind: Option<Kind>,
    #[serde(default)]
    pinned: Vec<String>,
}
pub(super) struct Index(Vec<Label>);
#[derive(Serialize)]
pub struct Candidate<'a> {
    #[serde(flatten)]
    item: Summary<'a>,
    profiles: Vec<&'a str>,
}
struct Label {
    title: String,
    key: String,
    meta: String,
    short: String,
}
impl Label {
    fn new(item: &Item, people: &Identities<'_>) -> Self {
        let title = item.title.to_lowercase();
        let key = item.key.to_lowercase();
        let short = words(&title)
            .chain(words(&key))
            .filter_map(|s| s.chars().next())
            .collect();
        let mut meta = format!(
            "{:?} {} {} {}",
            item.source,
            item.scope,
            item.people.join(" "),
            if item.kind == Kind::Ticket {
                "issue ticket"
            } else {
                "pr pull request"
            }
        );
        for name in people.participants(item) {
            meta.push(' ');
            meta.push_str(name);
        }
        Self {
            title,
            key,
            short,
            meta: meta.to_lowercase(),
        }
    }
    fn score(&self, term: &str) -> Option<usize> {
        if self.key == term
            || self.title == term
            || (term.starts_with('#') && self.key.ends_with(term))
        {
            Some(1500)
        } else if self.key.starts_with(term) || self.title.starts_with(term) {
            Some(100)
        } else if self.title.contains(term) || self.key.contains(term) {
            Some(75)
        } else if self.meta.contains(term) {
            Some(43)
        } else if term.len() >= 2 && self.short.starts_with(term) {
            Some(30)
        } else if term.len() >= 4
            && words(&self.title)
                .chain(words(&self.key))
                .any(|w| close(w.as_bytes(), term.as_bytes()))
        {
            Some(18)
        } else {
            None
        }
    }
}
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
}
fn close(a: &[u8], b: &[u8]) -> bool {
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let n = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[n..], &b[n..]);
    if a.len() != b.len() {
        return a[usize::from(a.len() > b.len())..] == b[usize::from(b.len() > a.len())..];
    }
    a.len() < 2 || a[1..] == b[1..] || (a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..])
}
impl Workspace {
    /// Only expand repository histories that can contribute delivery matches.
    pub fn delivery_matches(&self, text: &str) -> super::Details<'_> {
        let text = text.to_lowercase();
        let words: Vec<_> = text.split_whitespace().collect();
        let matches = |value: &str| {
            let v = value.to_lowercase();
            words.iter().any(|w| v.contains(w))
        };
        let d = self.delivery();
        let repositories = d
            .repos
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                words.is_empty()
                    || matches(&r.name)
                    || r.upcoming.value.iter().chain(&r.releases.value).any(|rel| {
                        matches(&rel.tag)
                            || matches(&rel.url)
                            || rel
                                .inventory
                                .value
                                .dependencies
                                .iter()
                                .any(|p| matches(&p.name) || matches(&p.version))
                    })
                    || r.advisories
                        .value
                        .iter()
                        .any(|a| matches(&a.package) || matches(&a.id) || matches(&a.url))
                    || r.deployments.value.iter().any(|a| {
                        matches(&a.environment)
                            || matches(&a.reference)
                            || matches(&a.sha)
                            || matches(&a.url)
                    })
            })
            .take(8)
            .map(|(i, r)| {
                falcon_core::delivery::reports::repository(
                    r,
                    &d.graph,
                    &d.candidates[i],
                    &d.history[i],
                    self.work(),
                    None,
                    &falcon_core::delivery::reports::RepositoryQuery {
                        kind: "palette".into(),
                        q: text.clone(),
                        ..Default::default()
                    },
                )
            })
            .collect();
        super::Details { repositories }
    }
    pub fn palette(&self, q: PaletteQuery) -> Vec<Candidate<'_>> {
        let identities = Identities::new(&self.config);
        let candidate = |item| Candidate {
            item: Summary::from(item),
            profiles: identities.participants(item),
        };
        let items = &self.snapshot.items;
        let text = q.text.to_lowercase();
        let eligible = |i: &&Item| q.kind.is_none_or(|k| k == i.kind);
        if text.is_empty() {
            let mut seen = std::collections::HashSet::new();
            return q
                .pinned
                .iter()
                .filter_map(|id| self.work().item(id))
                .chain(
                    items
                        .iter()
                        .filter(|i| i.stage != Stage::Done && i.kind == Kind::PullRequest)
                        .take(1),
                )
                .chain(items)
                .filter(eligible)
                .filter(|i| seen.insert(&i.id))
                .take(100)
                .map(candidate)
                .collect();
        }
        if text.contains("://") {
            let url = text.split(['?', '#']).next().unwrap().trim_end_matches('/');
            return items
                .iter()
                .filter(eligible)
                .filter(|i| {
                    i.url
                        .split(['?', '#'])
                        .next()
                        .unwrap()
                        .trim_end_matches('/')
                        .eq_ignore_ascii_case(url)
                })
                .take(100)
                .map(candidate)
                .collect();
        }
        let labels = self
            .palette
            .get_or_init(|| Index(items.iter().map(|i| Label::new(i, &identities)).collect()));
        let terms: Vec<_> = text.split_whitespace().collect();
        let mut ranked: Vec<_> = labels
            .0
            .iter()
            .enumerate()
            .filter_map(|(n, l)| {
                let score = if items[n].id.eq_ignore_ascii_case(&text) {
                    1500
                } else {
                    terms.iter().map(|t| l.score(t)).sum::<Option<usize>>()?
                };
                eligible(&&items[n]).then_some((std::cmp::Reverse(score), n))
            })
            .collect();
        if ranked.len() > 100 {
            ranked.select_nth_unstable(100);
            ranked.truncate(100);
        }
        ranked.sort_unstable();
        ranked
            .into_iter()
            .map(|(_, n)| candidate(&items[n]))
            .collect()
    }
}
