use std::{collections::BTreeMap, ops::Range};

use falcon_core::model::{Item, Source};
pub(super) struct Target {
    pub id: String,
    pub source: Source,
}

/// One alias boundary for declarations, URL tokens, and bounded textual keys.
pub(super) struct ReferenceIndex {
    aliases: BTreeMap<String, Vec<Target>>,
    keys: Vec<String>,
    matcher: aho_corasick::AhoCorasick,
    scheme: regex::Regex,
}

impl ReferenceIndex {
    pub(super) fn new<'a>(items: impl IntoIterator<Item = &'a Item>) -> Self {
        let mut aliases: BTreeMap<String, Vec<Target>> = BTreeMap::new();
        let mut keys = std::collections::BTreeSet::new();
        for item in items {
            for alias in [&item.id, &item.key, &item.url] {
                if !alias.is_empty() {
                    let matches = aliases.entry(canonical_alias(alias).into()).or_default();
                    if !matches.iter().any(|other| other.id == item.id) {
                        matches.push(Target {
                            id: item.id.clone(),
                            source: item.source,
                        });
                    }
                }
            }
            // URL-shaped keys must obey the same exact-token rule as URLs.
            if !item.key.is_empty() && !is_url(&item.key) {
                keys.insert(item.key.clone());
            }
        }
        let keys: Vec<_> = keys.into_iter().collect();
        let matcher = aho_corasick::AhoCorasick::new(&keys).expect("valid literal keys");
        Self {
            aliases,
            keys,
            matcher,
            scheme: regex::Regex::new(r"(?i)https?://").unwrap(),
        }
    }

    pub(super) fn resolve(&self, alias: &str) -> &[Target] {
        self.aliases
            .get(canonical_alias(alias))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(super) fn mentions(&self, body: &str) -> Vec<&Target> {
        let mut matches = Vec::new();
        let mut cursor = 0;
        for scheme in self.scheme.find_iter(body) {
            if scheme.start() < cursor {
                continue;
            }
            self.match_keys(body, cursor..scheme.start(), &mut matches);
            let previous = body[..scheme.start()].chars().next_back();
            let end = url_end(body, scheme.end(), previous);
            if previous.is_none_or(reference_delimiter) {
                let token = &body[scheme.start()..end];
                // Enclosures make terminal punctuation unambiguously literal.
                let token = if matches!(previous, Some('<' | '(')) {
                    token
                } else {
                    token.trim_end_matches(['.', ',', ';', ':', '!', '?'])
                };
                matches.extend(self.resolve(token));
            }
            // Never interpret a key or nested URL inside any URL token, even an
            // unknown one. Its query/path may otherwise create phantom edges.
            cursor = end;
        }
        self.match_keys(body, cursor..body.len(), &mut matches);
        matches
    }

    fn match_keys<'a>(&'a self, body: &str, range: Range<usize>, matches: &mut Vec<&'a Target>) {
        for found in self.matcher.find_overlapping_iter(&body[range.clone()]) {
            let start = range.start + found.start();
            let end = range.start + found.end();
            let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
            if body[..start].chars().next_back().is_some_and(word)
                || body[end..].chars().next().is_some_and(word)
            {
                continue;
            }
            matches.extend(self.resolve(&self.keys[found.pattern().as_usize()]));
        }
    }
}

fn is_url(alias: &str) -> bool {
    alias
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("http://"))
        || alias
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
}

fn canonical_alias(alias: &str) -> &str {
    if is_url(alias) {
        // Anchors select part of the same item. Queries and percent encoding
        // remain literal: decoding or dropping them can change item identity.
        alias.split_once('#').map_or(alias, |(url, _)| url)
    } else {
        alias
    }
}

fn reference_delimiter(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}' | '"' | '\'' | '`' | ',' | ';' | ':'
        )
}

/// Scan a complete URL, allowing balanced punctuation in paths/queries while
/// leaving enclosing Markdown/autolink punctuation outside the token.
fn url_end(body: &str, start: usize, enclosure: Option<char>) -> usize {
    let mut depth = [0usize; 3];
    for (offset, c) in body[start..].char_indices() {
        let bracket = match c {
            '(' | ')' => Some((0, c == '(')),
            '[' | ']' => Some((1, c == '[')),
            '{' | '}' => Some((2, c == '{')),
            _ => None,
        };
        if let Some((index, open)) = bracket {
            if open {
                depth[index] += 1;
            } else if depth[index] == 0 {
                return start + offset;
            } else {
                depth[index] -= 1;
            }
        } else if c.is_whitespace()
            || c.is_control()
            || matches!(c, '<' | '>' | '"' | '`')
            // Apostrophes are legal URL sub-delimiters, except when they close
            // the single-quoted enclosure that opened this token.
            || (c == '\'' && enclosure == Some('\''))
        {
            return start + offset;
        }
    }
    body.len()
}
