use falcon_core::model::*;

mod references;

pub fn derive(items: &[Item]) -> Vec<Edge> {
    let references = references::ReferenceIndex::new(items);
    let declaration =
        regex::Regex::new(r"(?im)^[\t ]*(depends-on|implements):[\t ]*(\S+)(?:[\t ]+(@[^\r\n]*))?")
            .unwrap();
    let mut edges = Vec::new();
    for item in items {
        let mut texts = vec![("description".to_string(), item.description.clone())];
        if let Some(comments) = item
            .raw
            .get("comments")
            .and_then(serde_json::Value::as_array)
        {
            for comment in comments {
                if let Some(body) = comment["body"].as_str() {
                    texts.push(("comment".into(), body.into()));
                }
            }
        }
        for (origin, body) in texts {
            for captures in declaration.captures_iter(&body) {
                let target = &captures[2];
                let matching = references.resolve(target);
                let target_id = if matching.len() == 1 {
                    matching[0].id.clone()
                } else {
                    target.into()
                };
                let relation = match &captures[1].to_lowercase()[..] {
                    "depends-on" => Relation::DependsOn,
                    _ => Relation::Implements,
                };
                if target_id != item.id {
                    let condition = captures
                        .get(3)
                        .filter(|_| relation == Relation::DependsOn)
                        .map(|s| s.as_str().trim_end().to_owned());
                    let mut evidence = format!("{origin}: {}", &captures[0]);
                    if condition
                        .as_deref()
                        .is_some_and(|s| DependencyCondition::parse(s).is_none())
                    {
                        evidence.push_str(" (unknown dependency condition)");
                    }
                    edges.push(Edge {
                        condition,
                        from: item.id.clone(),
                        to: target_id,
                        relation,
                        evidence,
                    });
                }
            }
            // A reference is related, not an implicit dependency or implementation.
            for other in references.mentions(&body) {
                if other.id != item.id {
                    edges.push(Edge {
                        condition: None,
                        from: item.id.clone(),
                        to: other.id.clone(),
                        relation: Relation::Related,
                        evidence: format!("Reference in {origin}"),
                    });
                }
            }
        }
        if let Some(links) = item.raw["fields"]["issuelinks"].as_array() {
            for link in links {
                let (target, label) = if !link["outwardIssue"].is_null() {
                    (
                        &link["outwardIssue"],
                        link["type"]["outward"].as_str().unwrap_or("related"),
                    )
                } else {
                    (
                        &link["inwardIssue"],
                        link["type"]["inward"].as_str().unwrap_or("related"),
                    )
                };
                let key = target["key"].as_str().unwrap_or_default();
                if key.is_empty() {
                    continue;
                }
                let to = items
                    .iter()
                    .find(|i| i.source == Source::Jira && i.key == key)
                    .map(|i| i.id.clone())
                    .unwrap_or_else(|| key.into());
                edges.push(Edge {
                    condition: None,
                    from: item.id.clone(),
                    to,
                    relation: if label.to_lowercase().contains("is blocked by") {
                        Relation::DependsOn
                    } else {
                        Relation::Related
                    },
                    evidence: format!("Jira native link: {label}"),
                });
            }
        }
    }
    edges.sort_by(|a, b| {
        (&a.from, &a.to, format!("{:?}", a.relation), &a.condition).cmp(&(
            &b.from,
            &b.to,
            format!("{:?}", b.relation),
            &b.condition,
        ))
    });
    edges.dedup_by(|a, b| {
        a.from == b.from && a.to == b.to && a.relation == b.relation && a.condition == b.condition
    });
    edges
}

#[cfg(test)]
mod tests;
