use super::reports::{Membership, Row, WorkFilter};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Query {
    pub q: String,
    pub sort: String,
    pub desc: bool,
    pub page: usize,
    pub status: String,
    pub env: String,
    pub kind: String,
    pub repo: String,
    pub group: String,
    pub developer: String,
}
#[derive(Serialize)]
struct MatrixRow<'a> {
    #[serde(flatten)]
    row: &'a Row,
    #[serde(flatten)]
    work: Membership<'a>,
}
#[derive(Serialize)]
pub struct Matrix<'a> {
    rows: Vec<MatrixRow<'a>>,
    total: usize,
    environments: BTreeSet<&'a str>,
    services: Vec<&'a str>,
}
impl Query {
    pub fn apply<'a>(
        &self,
        candidates: &'a [Row],
        history: impl IntoIterator<Item = &'a Row>,
        filter: Option<WorkFilter<'_>>,
    ) -> Matrix<'a> {
        let text = self.q.to_lowercase();
        let mut rows: Vec<_> = candidates
            .iter()
            .filter(|_| self.kind != "published")
            .chain(history)
            .filter(|r| self.matches(r, &text))
            .map(|row| MatrixRow {
                row,
                work: row.membership(filter),
            })
            .collect();
        rows.sort_by(|left, right| {
            let (a, b) = (left.row, right.row);
            if self.group == "status" && a.status != b.status {
                return a.status.cmp(b.status);
            }
            let order = match self.sort.as_str() {
                "status" => a.status.cmp(b.status),
                "tag" => a.tag.cmp(&b.tag),
                "published" => a.published.cmp(&b.published),
                "previous" => a.previous.cmp(&b.previous),
                "prs" => left
                    .work
                    .prs
                    .as_deref()
                    .map(<[_]>::len)
                    .cmp(&right.work.prs.as_deref().map(<[_]>::len)),
                "changes" => a
                    .changes
                    .as_ref()
                    .map(Vec::len)
                    .cmp(&b.changes.as_ref().map(Vec::len)),
                "consumers" => a.consumers.len().cmp(&b.consumers.len()),
                "alerts" => a.alerts.len().cmp(&b.alerts.len()),
                _ => a.repo.cmp(&b.repo),
            };
            if self.desc { order.reverse() } else { order }
        });
        Matrix {
            total: rows.len(),
            rows: rows
                .into_iter()
                .skip(self.page.saturating_mul(50))
                .take(50)
                .collect(),
            environments: candidates
                .iter()
                .flat_map(|r| r.attempts.iter().map(|d| d.environment.as_str()))
                .collect(),
            services: candidates.iter().map(|r| r.repo.as_str()).collect(),
        }
    }
}
impl Query {
    fn matches(&self, r: &Row, text: &str) -> bool {
        (self.repo.is_empty() || self.repo == r.repo)
            && (self.status.is_empty()
                || self.status == r.status
                || self.status == "Attention" && r.status != "Clear")
            && (self.env.is_empty() || r.attempts.iter().any(|d| d.environment == self.env))
            && text.split_whitespace().all(|term| {
                let t = term.trim_start_matches('-');
                let (field, value) = t.split_once(':').unwrap_or(("", t));
                let contains = |s: &str| s.to_lowercase().contains(value);
                let result = match field {
                    "repo" => contains(&r.repo),
                    "env" => r.attempts.iter().any(|d| contains(&d.environment)),
                    "depends-on" => r.packages.iter().any(|s| contains(s)),
                    "has" => {
                        value == "dependency-change"
                            && r.changes.as_ref().is_some_and(|c| !c.is_empty())
                    }
                    "is" if value == "deployed" => r.attempts.iter().any(|d| {
                        Some(&d.sha) == r.sha.as_ref() && d.state.eq_ignore_ascii_case("success")
                    }),
                    "is" => contains(r.status),
                    "deployment" => r.attempts.iter().any(|d| {
                        contains(&d.state)
                            || value == "failed" && matches!(d.state.as_str(), "failure" | "error")
                    }),
                    "" => {
                        contains(&r.repo)
                            || r.tag.as_deref().is_some_and(contains)
                            || r.previous.as_deref().is_some_and(contains)
                            || r.sha.as_deref().is_some_and(contains)
                            || contains(r.status)
                            || r.alerts
                                .iter()
                                .any(|a| contains(&a.advisory.package) || contains(&a.advisory.id))
                            || r.packages.iter().any(|p| contains(p))
                    }
                    _ => false,
                };
                result != term.starts_with('-')
            })
    }
}
