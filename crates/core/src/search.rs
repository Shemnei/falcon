use crate::{model::*, query};

/// Whitespace is AND, OR separates alternatives, quotes preserve phrases,
/// and a leading minus excludes a term. Unknown fields remain literal text.
pub struct Search(Vec<Vec<String>>);

pub fn tokens(input: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut term = String::new();
    let mut quoted = false;
    for ch in input.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !term.is_empty() {
                    terms.push(std::mem::take(&mut term));
                }
            }
            c => term.push(c),
        }
    }
    if !term.is_empty() {
        terms.push(term);
    }
    terms
}
impl Search {
    pub fn parse(input: &str) -> Self {
        let mut groups = vec![Vec::new()];
        for term in tokens(input) {
            if term == "OR" {
                if !groups.last().unwrap().is_empty() {
                    groups.push(Vec::new());
                }
            } else {
                groups.last_mut().unwrap().push(term.to_lowercase());
            }
        }
        groups.retain(|g| !g.is_empty());
        Self(groups)
    }

    pub fn matches(
        &self,
        item: &Item,
        config: &Config,
        favorites: &std::collections::BTreeSet<String>,
    ) -> bool {
        self.0.is_empty()
            || self.0.iter().any(|group| {
                group.iter().all(|term| {
                    let (negative, term) = term
                        .strip_prefix('-')
                        .map_or((false, term.as_str()), |t| (true, t));
                    let has = |value: &str, needle: &str| value.to_lowercase().contains(needle);
                    let login = |key: &str, value: &str| {
                        item.raw[key].as_array().is_some_and(|people| {
                            people
                                .iter()
                                .any(|p| p["login"].as_str().is_some_and(|s| has(s, value)))
                        })
                    };
                    let matched = match term.split_once(':') {
                        Some(("source", value)) => has(&format!("{:?}", item.source), value),
                        Some(("scope" | "repo", value)) => has(&item.scope, value),
                        Some(("status", value)) => {
                            has(item.stage.label(), value) || has(&item.source_status, value)
                        }
                        Some(("kind", value)) => {
                            has(&format!("{:?}", item.kind), value)
                                || (value == "pr" && item.kind == Kind::PullRequest)
                        }
                        Some(("author", value)) => item.raw["author"]["login"]
                            .as_str()
                            .is_some_and(|s| has(s, value)),
                        Some(("reviewer", value)) => {
                            login("reviews", value)
                                || item.raw["reviews"].as_array().is_some_and(|reviews| {
                                    reviews.iter().any(|r| {
                                        r["author"]["login"].as_str().is_some_and(|s| has(s, value))
                                    })
                                })
                        }
                        Some(("requested", value)) => login("reviewRequests", value),
                        Some(("dev", value)) => {
                            item.people.iter().any(|p| has(p, value))
                                || config
                                    .users
                                    .iter()
                                    .any(|u| has(&u.name, value) && u.participates(item))
                        }
                        Some(("ci", value)) => item.ci().is_some_and(|ci| {
                            has(&format!("{ci:?}"), value)
                                || has(ci.dimension(), value)
                                || (ci == Ci::Failed
                                    && item.head_checks().is_some_and(|c| {
                                        c.rows.iter().any(|r| {
                                            r.outcome() == Ci::Failed && has(&r.name, value)
                                        })
                                    }))
                        }),
                        Some(("is", "favorite")) => favorites.contains(&item.id),
                        Some(("is", "draft")) => item.raw["isDraft"].as_bool() == Some(true),
                        Some(("is", "ready")) => query::pr_state(item) == "Ready to merge",
                        Some(("is", "open")) => item.stage != Stage::Done,
                        Some(("is", "closed")) => item.stage == Stage::Done,
                        _ => has(
                            &format!("{} {} {}", item.key, item.title, item.description),
                            term,
                        ),
                    };
                    matched != negative
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn structured_search_phrases_negation_and_alternatives() {
        let item = Item {
            title: "Fix login failure".into(),
            scope: "acme/web".into(),
            source: Source::GitHub,
            id: "1".into(),
            key: "PR1".into(),
            url: String::new(),
            kind: Kind::PullRequest,
            stage: Stage::Review,
            source_status: "OPEN".into(),
            people: vec![],
            description: String::new(),
            updated_at: String::new(),
            checks: None,
            raw: serde_json::json!({}),
        };
        let config = Config::default();
        let favorites = [item.id.clone()].into_iter().collect();
        for input in [
            "is:favorite",
            "is:\"favorite\"",
            "\"is:favorite\"",
            "scope:missing OR is:\"favorite\"",
        ] {
            assert!(
                Search::parse(input).matches(&item, &config, &favorites),
                "{input}"
            );
            assert!(
                !Search::parse(input).matches(&item, &config, &Default::default()),
                "{input}"
            );
        }
        for input in ["-is:\"favorite\"", "-is:\"favorite\" OR scope:missing"] {
            assert!(
                !Search::parse(input).matches(&item, &config, &favorites),
                "{input}"
            );
            assert!(
                Search::parse(input).matches(&item, &config, &Default::default()),
                "{input}"
            );
        }
        for input in [
            "source:github \"login failure\" -scope:api",
            "scope:api OR repo:web",
            "-is:favorite",
        ] {
            assert!(
                Search::parse(input).matches(&item, &config, &Default::default()),
                "{input}"
            );
        }
        for input in ["source:jira", "login -failure", "\"failure login\""] {
            assert!(
                !Search::parse(input).matches(&item, &config, &Default::default()),
                "{input}"
            );
        }
    }
}
