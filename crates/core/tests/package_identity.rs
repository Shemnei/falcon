use falcon_core::{
    delivery,
    model::*,
    security::{self, Exposure},
};

fn dependency(ecosystem: &str, name: &str, version: &str) -> Dependency {
    Dependency {
        ecosystem: ecosystem.into(),
        name: name.into(),
        version: version.into(),
        resolved: true,
        evidence: "uv.lock".into(),
    }
}

fn repository(dependencies: Vec<Dependency>, packages: Vec<Package>) -> Repository {
    let mut repository = Repository {
        name: "org/owner".into(),
        ..Default::default()
    };
    repository.observe(
        RepositoryObservation {
            releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                tag: "v1".into(),
                inventory: ComponentOutcome::Fresh(Inventory {
                    commit: "sha1".into(),
                    dependencies,
                    packages,
                }),
                ..Default::default()
            }]),
            ..Default::default()
        },
        "observed",
    );
    // Identity is derived from the actual persisted evidence, not normalized storage.
    serde_json::from_value(serde_json::to_value(repository).unwrap()).unwrap()
}

fn advisory(ecosystem: &str, name: &str) -> Advisory {
    Advisory {
        id: "GHSA-test".into(),
        package: name.into(),
        ecosystem: ecosystem.into(),
        vulnerable_range: "<2.0".into(),
        patched_version: None,
        severity: "high".into(),
        state: "open".into(),
        url: String::new(),
    }
}

#[test]
fn vulnerable_alias_cannot_be_hidden_by_a_safe_canonical_resolution() {
    for alias in ["foo__bar", "FOO..BAR", "Foo---Bar", "foo-_.__.-bar"] {
        for reverse in [false, true] {
            let mut dependencies = vec![
                dependency("pip", "foo-bar", "2.0"),
                dependency("pip", alias, "1.0"),
            ];
            if reverse {
                dependencies.reverse();
            }
            let repo = repository(dependencies, vec![]);
            let release = &repo.releases.value[0];
            for name in ["foo-bar", alias] {
                assert_eq!(
                    security::exposure(release, &advisory("pip", name)),
                    Exposure::Affected,
                    "{alias}"
                );
            }
            assert!(
                release
                    .inventory
                    .value
                    .dependencies
                    .iter()
                    .any(|d| d.name == alias)
            );
        }
    }
}

#[test]
fn equivalent_declarations_are_covered_only_in_the_same_directory() {
    let mut repo = repository(vec![dependency("pip", "FOO__BAR", "2.0")], vec![]);
    let release = &mut repo.releases.value[0];
    let mut declared = dependency("pip", "foo..-bar", ">=1.0");
    declared.resolved = false;
    declared.evidence = "pyproject.toml".into();
    release.inventory.value.dependencies.push(declared);
    assert_eq!(
        security::exposure(release, &advisory("pip", "foo-bar")),
        Exposure::Unaffected
    );
    release.inventory.value.dependencies[1].evidence = "other/pyproject.toml".into();
    assert_eq!(
        security::exposure(release, &advisory("pip", "foo-bar")),
        Exposure::Unknown
    );
}

#[test]
fn exposure_keeps_distinct_packages_and_ecosystems_separate() {
    let repo = repository(
        vec![
            dependency("pip", "foo-bar", "2.0"),
            dependency("pip", "foobar", "1.0"),
            dependency("npm", "foo-bar", "1.0.0"),
        ],
        vec![],
    );
    let release = &repo.releases.value[0];
    assert_eq!(
        security::exposure(release, &advisory("pip", "foo-bar")),
        Exposure::Unaffected
    );
    assert_eq!(
        security::exposure(release, &advisory("pip", "FOOBAR")),
        Exposure::Affected
    );
    assert_eq!(
        security::exposure(release, &advisory("rust", "foo-bar")),
        Exposure::Unknown
    );
}

#[test]
fn internal_ownership_uses_the_same_python_identity_without_crossing_boundaries() {
    let package = |ecosystem: &str, name: &str| Package {
        ecosystem: ecosystem.into(),
        name: name.into(),
        version: None,
        evidence: "pyproject.toml".into(),
    };
    let consumer = repository(vec![dependency("pip", "foo-bar", "1.0")], vec![]);
    for alias in ["Foo__Bar", "FOO..BAR", "foo---bar", "foo-_.bar"] {
        let mut owner = repository(vec![], vec![package("pip", alias)]);
        let mut second = owner.clone();
        second.name = "org/other-owner".into();
        // Both published and upcoming ownership use the same key.
        second.upcoming.apply(
            ComponentOutcome::Fresh(Some(second.releases.value[0].clone())),
            "observed",
        );
        second.releases.value.truncate(0);
        let wrong_ecosystem = repository(vec![], vec![package("npm", "foo-bar")]);
        let wrong_package = repository(vec![], vec![package("pip", "foobar")]);
        owner.name = "org/owner".into();
        let repositories = [owner, second, wrong_ecosystem, wrong_package];
        let links = delivery::internal_dependencies(&consumer.releases.value[0], &repositories);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].repositories, vec!["org/owner", "org/other-owner"]);
        assert_eq!(links[0].dependency.name, "foo-bar");
    }
}

#[test]
fn dependency_diff_collapses_equivalent_spellings_and_keeps_all_observed_versions() {
    let before = repository(
        vec![
            dependency("pip", "FOO__BAR", "1.0"),
            dependency("pip", "foo..bar", "2.0"),
            dependency("pip", "Foo-_.Bar", "2.0"),
        ],
        vec![],
    );
    let mut after = repository(
        vec![
            dependency("pip", "foo-bar", "2.0"),
            dependency("pip", "foo-bar", "1.0"),
        ],
        vec![],
    );
    assert_eq!(
        delivery::dependency_changes(&before.releases.value[0], &after.releases.value[0]),
        Some(vec![])
    );
    after.releases.value[0].inventory.value.dependencies[1].version = "3.0".into();
    assert_eq!(
        delivery::dependency_changes(&before.releases.value[0], &after.releases.value[0]),
        Some(vec!["pip · foo-bar: 1.0, 2.0 → 2.0, 3.0".into()])
    );
}

#[test]
fn dependency_diff_does_not_merge_distinct_names_or_ecosystems() {
    for (old_ecosystem, old, new_ecosystem, new) in [
        ("pip", "foo-bar", "pip", "foobar"),
        ("pip", "foo-bar", "npm", "foo-bar"),
        ("npm", "foo_bar", "npm", "foo-bar"),
        ("npm", "@one/pkg", "npm", "@two/pkg"),
        ("rust", "Foo", "rust", "foo"),
        ("git", "a/b", "git", "a-b"),
    ] {
        let before = repository(vec![dependency(old_ecosystem, old, "1.0")], vec![]);
        let after = repository(vec![dependency(new_ecosystem, new, "1.0")], vec![]);
        let changes =
            delivery::dependency_changes(&before.releases.value[0], &after.releases.value[0])
                .unwrap();
        assert_eq!(
            changes.len(),
            2,
            "{old_ecosystem}/{old} → {new_ecosystem}/{new}"
        );
        assert!(changes.contains(&format!("{old_ecosystem} · {old}: 1.0 → not observed")));
        assert!(changes.contains(&format!("{new_ecosystem} · {new}: not observed → 1.0")));
    }
}
