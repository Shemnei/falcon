use super::*;
use serde_json::json;
use std::collections::BTreeSet;

fn item(id: &str, key: &str, url: &str) -> Item {
    Item {
        id: id.into(),
        key: key.into(),
        title: String::new(),
        url: url.into(),
        source: Source::Jira,
        kind: Kind::Ticket,
        scope: "APP".into(),
        stage: Stage::Ready,
        source_status: String::new(),
        people: vec![],
        description: String::new(),
        updated_at: String::new(),
        checks: None,
        raw: serde_json::Value::Null,
    }
}

fn pull_requests() -> Vec<Item> {
    [1, 10, 100]
        .map(|number| Item {
            source: Source::GitHub,
            kind: Kind::PullRequest,
            ..item(
                &format!("github:owner/repo#{number}"),
                &format!("owner/repo#{number}"),
                &format!("https://github.com/owner/repo/pull/{number}"),
            )
        })
        .to_vec()
}

#[test]
fn incremental_extraction_revisits_incoming_links_when_aliases_change() {
    let mut relations = Relationships::default();
    let mut s = Snapshot {
        items: pull_requests().into(),
        ..Default::default()
    };
    s.items[0].description = "depends-on: owner/repo#10".into();
    relations.update(&Snapshot::default(), &mut s);
    let target = |s: &Snapshot| {
        s.edges
            .iter()
            .find(|e| e.relation == Relation::DependsOn)
            .unwrap()
            .to
            .clone()
    };
    assert_eq!(target(&s), s.items[1].id);
    let old = s.clone();
    s.items[1].key = "owner/repo#20".into();
    relations.update(&old, &mut s);
    assert_eq!(target(&s), "owner/repo#10");
    let old = s.clone();
    s.items[0].description.clear();
    s.items[2].raw = json!({"comments":[{"body":"depends-on: owner/repo#20"}]});
    relations.update(&old, &mut s);
    assert_eq!(target(&s), s.items[1].id);
    assert!(s.edges.iter().all(|e| e.from == s.items[2].id));
}

fn references_in(body: &str, targets: &[Item]) -> Vec<String> {
    let mut source = item("source", "SOURCE-1", "");
    source.description = body.into();
    let edges = derive(&[vec![source], targets.to_vec()].concat());
    assert!(edges.iter().all(|edge| edge.relation == Relation::Related));
    edges.into_iter().map(|edge| edge.to).collect()
}

#[test]
fn distinct_milestones_on_one_pr_remain_independent() {
    let mut items = pull_requests();
    items[0].description = "depends-on: owner/repo#10 @merged\ndepends-on: owner/repo#10 @deployed(QA West)\ndepends-on: owner/repo#10 @merge".into();
    let edges: Vec<_> = derive(&items)
        .into_iter()
        .filter(|e| e.relation == Relation::DependsOn)
        .collect();
    assert_eq!(edges.len(), 3);
    assert!(edges.iter().all(|e| e.to == items[1].id));
    assert!(
        edges
            .iter()
            .any(|e| e.condition.as_deref() == Some("@merge")
                && e.evidence.contains("unknown dependency condition"))
    );
}

#[test]
fn github_pull_urls_resolve_complete_numeric_ids_not_overlapping_prefixes() {
    let targets = pull_requests();
    for target in &targets {
        assert_eq!(references_in(&target.url, &targets), [target.id.as_str()]);
    }
    assert_eq!(
        references_in(
            "[ten](https://github.com/owner/repo/pull/10) and <https://github.com/owner/repo/pull/100>",
            &targets,
        ),
        ["github:owner/repo#10", "github:owner/repo#100"]
    );
    for url in [
        "https://github.com/owner/repo/pull/1000",
        "https://github.com/owner/repo/pull/1/files",
        "https://github.com/owner/repo/pull/1/",
        "https://github.com/owner/repo/pull/1-suffix",
        "https://github.com/owner/repo/pull/1.html",
        "https://github.com/owner/repo/pull/1?diff=split",
        "https://github.com.evil/owner/repo/pull/1",
        "https://evil.github.com/owner/repo/pull/1",
        "https://github.com@evil/owner/repo/pull/1",
        "https://other.example/https://github.com/owner/repo/pull/1",
        "prefixhttps://github.com/owner/repo/pull/1",
        "https://github.com/Owner/repo/pull/1",
    ] {
        assert!(references_in(url, &targets).is_empty(), "{url}");
    }
}

#[test]
fn markdown_autolinks_and_prose_punctuation_preserve_real_url_references() {
    let targets = pull_requests();
    let url = &targets[0].url;
    for body in [
        format!("[PR]({url})"),
        format!("[PR]({url} \"title\")"),
        format!("[PR](<{url}>)"),
        format!("<{url}>"),
        format!("({url})"),
        format!("[{url}]"),
        format!("\"{url}\""),
        format!("'{url}'"),
        format!("`{url}`"),
        format!("See: {url}."),
        format!("{url}, {url}; {url}: {url}! {url}?"),
        format!("[PR][one]\n\n[one]: {url}"),
    ] {
        assert_eq!(
            references_in(&body, &targets),
            [targets[0].id.as_str()],
            "{body}"
        );
    }
    let target = item("balanced", "BAL-1", "https://example.com/work_(one)");
    assert_eq!(
        references_in("[work](https://example.com/work_(one))", &[target]),
        ["balanced"]
    );
}

#[test]
fn apostrophes_inside_urls_are_literal_unless_the_url_is_single_quoted() {
    let targets = [
        item("short", "APP-1", "https://example.com/item/1"),
        item(
            "literal",
            "LIT-1",
            "https://example.com/item/1'tail?q='value'",
        ),
    ];
    for body in [
        "https://example.com/item/1'APP-1",
        "<https://example.com/item/1'APP-1>",
        "[other](https://example.com/item/1'APP-1)",
        "https://other.example/?q='APP-1'",
    ] {
        assert!(references_in(body, &targets).is_empty(), "{body}");
    }
    for body in [
        "https://example.com/item/1'tail?q='value'",
        "<https://example.com/item/1'tail?q='value'>",
        "[literal](https://example.com/item/1'tail?q='value')",
        "\"https://example.com/item/1'tail?q='value'\"",
    ] {
        assert_eq!(references_in(body, &targets), ["literal"], "{body}");
    }
    assert_eq!(
        references_in("'https://example.com/item/1' APP-1", &targets),
        ["short"]
    );
}

#[test]
fn jira_queries_are_exact_identities_including_parameter_values_and_extra_parameters() {
    let mut targets = vec![item(
        "no-query",
        "BASE-1",
        "https://jira.example/secure/ViewIssue.jspa",
    )];
    targets.extend([1, 10, 100].map(|number| {
        item(
            &format!("query-{number}"),
            &format!("APP-{number}"),
            &format!("https://jira.example/secure/ViewIssue.jspa?id={number}"),
        )
    }));
    for target in &targets {
        for body in [
            target.url.clone(),
            format!("[issue]({})", target.url),
            format!("<{}>", target.url),
            format!("{}.", target.url),
        ] {
            assert_eq!(
                references_in(&body, &targets),
                [target.id.as_str()],
                "{body}"
            );
        }
    }
    for suffix in [
        "?id=1000",
        "?id=1&view=other",
        "?id=01",
        "?ID=1",
        "?id=%31",
        "?other=1",
        "?id=1/extra",
        "?id=1&",
    ] {
        let url = format!("https://jira.example/secure/ViewIssue.jspa{suffix}");
        assert!(references_in(&url, &targets).is_empty(), "{url}");
    }
    // Enclosing syntax disambiguates literal terminal query punctuation from prose.
    for url in [
        "<https://jira.example/secure/ViewIssue.jspa?id=1.>",
        "[other](https://jira.example/secure/ViewIssue.jspa?id=1?)",
    ] {
        assert!(references_in(url, &targets).is_empty(), "{url}");
    }
}

#[test]
fn fragments_share_item_identity_but_encoded_paths_and_queries_stay_literal() {
    let targets = [
        item(
            "encoded",
            "ENC-1",
            "https://example.com/a%2Fb?name=a%20b#saved",
        ),
        item("path", "PATH-1", "https://example.com/a/b?name=a%20b"),
        item("hash", "HASH-1", "https://example.com/a%23b"),
    ];
    assert_eq!(
        references_in("<https://example.com/a%2Fb?name=a%20b#other>", &targets),
        ["encoded"]
    );
    assert_eq!(
        references_in("https://example.com/a%23b#anchor", &targets),
        ["hash"]
    );
    assert!(references_in("https://example.com/a%2Fb?name=a+b", &targets).is_empty());
    assert!(references_in("https://example.com/a%2fb?name=a%20b", &targets).is_empty());
    let prs = pull_requests();
    assert_eq!(
        references_in(
            "https://github.com/owner/repo/pull/10#discussion_r123",
            &prs
        ),
        ["github:owner/repo#10"]
    );
}

#[test]
fn keys_inside_unknown_urls_cannot_bypass_exact_url_resolution() {
    let targets = [item("ticket", "APP-1", "https://jira.example/browse/APP-1")];
    for body in [
        "https://jira.example/browse/APP-1/child",
        "https://jira.example/browse/APP-1?other=1",
        "https://other.example/browse/APP-1",
        "https://other.example/?key=APP-1",
        "https://other.example/#APP-1",
        "https://other.example/?next=https://jira.example/browse/APP-1",
    ] {
        assert!(references_in(body, &targets).is_empty(), "{body}");
    }
    assert_eq!(
        references_in("https://other.example/APP-1 APP-1", &targets),
        ["ticket"]
    );
}

#[test]
fn url_shaped_keys_use_exact_tokens_not_word_bounded_substrings() {
    let targets = [item("url-key", "https://example.com/item/1", "")];
    assert_eq!(
        references_in("<https://example.com/item/1>", &targets),
        ["url-key"]
    );
    for body in [
        "https://example.com/item/10",
        "https://example.com/item/1/child",
        "https://example.com/item/1?other=1",
    ] {
        assert!(references_in(body, &targets).is_empty(), "{body}");
    }
}

#[test]
fn textual_keys_keep_unicode_word_boundaries_literal_matching_and_case() {
    let targets = [
        item("one", "APP-1", ""),
        item("ten", "APP-10", ""),
        item("literal", "owner/repo#1", ""),
    ];
    assert_eq!(
        references_in("(APP-10) and owner/repo#1; APP-1.", &targets),
        ["literal", "one", "ten"]
    );
    for body in [
        "XAPP-1",
        "éAPP-1",
        "APP-1é",
        "APP-1_suffix",
        "APP-1-suffix",
        "APP-100",
        "app-1",
        "Owner/repo#1",
        "owner/repo#10",
    ] {
        assert!(references_in(body, &targets).is_empty(), "{body}");
    }
}

#[test]
fn descriptions_and_comments_share_resolution_with_self_exclusion_and_deduplication() {
    let mut source = item("source", "SOURCE-1", "https://example.com/source");
    source.description =
        "SOURCE-1 https://example.com/source\nAPP-1 APP-1\nimplements: APP-1\nimplements: source"
            .into();
    source.raw = json!({"comments":[
        {"body":"[ticket](https://jira.example/browse/APP-1).\ndepends-on: APP-1\nimplements: APP-1"},
        {"body":"<https://github.com/owner/repo/pull/10>\ndepends-on: https://github.com/owner/repo/pull/10 @merged"},
        {"body":null}
    ]});
    let mut targets = pull_requests();
    targets.push(item("ticket", "APP-1", "https://jira.example/browse/APP-1"));
    targets.push(source);
    let edges = derive(&targets);
    assert_eq!(edges.len(), 5);
    assert!(
        edges
            .iter()
            .all(|edge| edge.from == "source" && edge.to != "source")
    );
    for (target, relation) in [
        ("ticket", Relation::Related),
        ("ticket", Relation::Implements),
        ("ticket", Relation::DependsOn),
        ("github:owner/repo#10", Relation::Related),
        ("github:owner/repo#10", Relation::DependsOn),
    ] {
        assert_eq!(
            edges
                .iter()
                .filter(|edge| edge.to == target && edge.relation == relation)
                .count(),
            1
        );
    }
    assert!(
        edges
            .iter()
            .filter(|edge| edge.to == "github:owner/repo#10")
            .all(|edge| edge.evidence.contains("comment"))
    );
}

#[test]
fn declarations_resolve_exact_keys_ids_and_urls_and_preserve_unknown_targets() {
    let mut source = item("source", "SOURCE-1", "");
    source.description = "implements: APP-1\ndepends-on: github:owner/repo#10\ndepends-on: https://github.com/owner/repo/pull/100 @merged\ndepends-on: OUT-2\ndepends-on: https://github.com/owner/repo/pull/1000".into();
    let mut targets = pull_requests();
    targets.push(item("ticket", "APP-1", ""));
    targets.push(source);
    let edges = derive(&targets);
    for (target, relation) in [
        ("ticket", Relation::Implements),
        ("github:owner/repo#10", Relation::DependsOn),
        ("github:owner/repo#100", Relation::DependsOn),
        ("OUT-2", Relation::DependsOn),
        (
            "https://github.com/owner/repo/pull/1000",
            Relation::DependsOn,
        ),
    ] {
        assert!(
            edges
                .iter()
                .any(|edge| edge.to == target && edge.relation == relation),
            "{target}"
        );
    }
    assert!(!edges.iter().any(|edge| edge.to == "github:owner/repo#1"));
}

#[test]
fn only_explicit_declarations_block_and_external_targets_are_preserved() {
    let mut source = item("source", "SOURCE-1", "");
    source.description =
        "OUT-1 is mentioned, not declared.\ndepends-on: OUT-2\ndepends-on: owner/repo#3 @merged"
            .into();
    let edges = derive(&[source]);
    assert_eq!(edges.len(), 2);
    assert!(
        edges
            .iter()
            .any(|edge| edge.to == "OUT-2" && edge.relation == Relation::DependsOn)
    );
    assert!(
        edges
            .iter()
            .any(|edge| edge.to == "owner/repo#3" && edge.condition.as_deref() == Some("@merged"))
    );
}

#[test]
fn ambiguous_declarations_stay_unresolved_and_native_jira_links_are_preserved() {
    let mut source = item("source", "SOURCE-1", "");
    source.description = "depends-on: APP-1".into();
    source.raw = json!({"fields":{"issuelinks":[
        {"outwardIssue":{"key":"APP-2"},"type":{"outward":"is blocked by"}},
        {"inwardIssue":{"key":"OUT-3"},"type":{"inward":"relates to"}}
    ]}});
    let edges = derive(&[
        source,
        item("first", "APP-1", ""),
        item("second", "APP-1", ""),
        item("native", "APP-2", ""),
    ]);
    assert!(
        edges
            .iter()
            .any(|edge| edge.to == "APP-1" && edge.relation == Relation::DependsOn)
    );
    assert_eq!(
        edges
            .iter()
            .filter(|edge| ["first", "second"].contains(&edge.to.as_str())
                && edge.relation == Relation::Related)
            .count(),
        2
    );
    assert!(
        edges
            .iter()
            .any(|edge| edge.to == "native" && edge.relation == Relation::DependsOn)
    );
    assert!(
        edges
            .iter()
            .any(|edge| edge.to == "OUT-3" && edge.relation == Relation::Related)
    );
}

#[test]
fn empty_aliases_and_empty_workspace_are_valid() {
    assert!(derive(&[]).is_empty());
    assert!(derive(&[item("", "", "")]).is_empty());
}

#[test]
fn large_reference_index_preserves_word_boundaries_and_literal_urls() {
    let mut items: Vec<_> = (0..2000)
        .map(|i| {
            let mut entry = item(
                &format!("id-{i}"),
                &format!("APP-{i}"),
                &format!("https://example.com/item/{i}"),
            );
            entry.description = format!("https://example.com/item/{}", (i + 1) % 2000);
            entry
        })
        .collect();
    items[0].description = "[last](https://example.com/item/1999), https://example.com/item/10. APP-1999 and APP-10; not XAPP-1 or APP-100Z.\ndepends-on: APP-10".into();
    let edges = derive(&items);
    assert_eq!(edges.len(), 2002);
    let related: BTreeSet<_> = edges
        .iter()
        .filter(|edge| edge.from == "id-0" && edge.relation == Relation::Related)
        .map(|edge| edge.to.as_str())
        .collect();
    assert_eq!(related, BTreeSet::from(["id-10", "id-1999"]));
    assert!(edges.iter().any(|edge| edge.from == "id-0"
        && edge.to == "id-10"
        && edge.relation == Relation::DependsOn));
}
