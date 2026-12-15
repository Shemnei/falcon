use crate::{
    model::{Advisory, Dependency, Release},
    package::PackageKey,
};

#[derive(Debug, PartialEq, Eq, Clone, Copy, serde::Serialize)]
pub enum Exposure {
    Affected,
    Unaffected,
    Unknown,
}

pub fn exposure(release: &Release, advisory: &Advisory) -> Exposure {
    assess(release, advisory).0
}

pub(crate) fn assess<'a>(
    release: &'a Release,
    advisory: &Advisory,
) -> (Exposure, Vec<&'a Dependency>) {
    if !release.inventory.status.is_fresh() {
        return (Exposure::Unknown, vec![]);
    }
    let key = PackageKey::new(&advisory.ecosystem, &advisory.package);
    let dependencies: Vec<_> = release
        .inventory
        .value
        .dependencies
        .iter()
        .filter(|d| PackageKey::new(&d.ecosystem, &d.name) == key)
        .collect();
    (evaluate(&dependencies, advisory), dependencies)
}

fn evaluate(dependencies: &[&Dependency], advisory: &Advisory) -> Exposure {
    if dependencies.is_empty() {
        return Exposure::Unknown;
    }
    let mut unknown = false;
    for d in dependencies {
        if !d.resolved {
            // Only a resolution from the same package directory covers a declaration.
            // A lockfile elsewhere in a monorepo must not hide an unresolved consumer.
            let directory = |path: &str| {
                path.rsplit_once('/')
                    .map(|(dir, _)| dir.to_owned())
                    .unwrap_or_default()
            };
            if !dependencies
                .iter()
                .any(|other| other.resolved && directory(&other.evidence) == directory(&d.evidence))
            {
                unknown = true;
            }
            continue;
        }
        let affected = match d.ecosystem.as_str() {
            "npm" | "rust" => semver::Version::parse(&d.version).ok().and_then(|version| {
                // Prerelease range semantics differ between advisory ecosystems.
                if !version.pre.is_empty() {
                    return None;
                }
                let results: Option<Vec<bool>> = advisory
                    .vulnerable_range
                    .split("||")
                    .map(|part| {
                        semver::VersionReq::parse(part.trim())
                            .ok()
                            .map(|range| range.matches(&version))
                    })
                    .collect();
                results.map(|values| values.into_iter().any(|v| v))
            }),
            "pip" => d
                .version
                .parse::<pep440_rs::Version>()
                .ok()
                .and_then(|version| {
                    advisory
                        .vulnerable_range
                        .parse::<pep440_rs::VersionSpecifiers>()
                        .ok()
                        .map(|spec| spec.contains(&version))
                }),
            _ => None,
        };
        match affected {
            Some(true) => return Exposure::Affected,
            None => unknown = true,
            _ => {}
        }
    }
    if unknown {
        Exposure::Unknown
    } else {
        Exposure::Unaffected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Dependency;
    #[test]
    fn dismissal_is_not_a_fix_and_constraints_are_not_resolutions() {
        let advisory = Advisory {
            id: "GHSA-test".into(),
            package: "example".into(),
            ecosystem: "npm".into(),
            vulnerable_range: ">=1.0.0, <1.2.0".into(),
            patched_version: Some("1.2.0".into()),
            severity: "high".into(),
            state: "dismissed".into(),
            url: String::new(),
        };
        let mut release = Release::default();
        assert_eq!(exposure(&release, &advisory), Exposure::Unknown);
        release.inventory.status = crate::model::EvidenceState::Fresh {
            observed_at: "now".into(),
        };
        release.inventory.value.dependencies.push(Dependency {
            ecosystem: "npm".into(),
            name: "example".into(),
            version: "1.1.0".into(),
            resolved: true,
            evidence: "bun.lock".into(),
        });
        assert_eq!(exposure(&release, &advisory), Exposure::Affected);
        release.inventory.value.dependencies[0].version = "1.2.0".into();
        assert_eq!(exposure(&release, &advisory), Exposure::Unaffected);
        release.inventory.value.dependencies[0].resolved = false;
        assert_eq!(exposure(&release, &advisory), Exposure::Unknown);
    }

    #[test]
    fn resolution_does_not_cover_another_workspace() {
        let advisory = Advisory {
            id: "test".into(),
            package: "pkg".into(),
            ecosystem: "npm".into(),
            vulnerable_range: "<2.0.0".into(),
            patched_version: None,
            severity: "high".into(),
            state: "open".into(),
            url: String::new(),
        };
        let mut release = Release {
            inventory: crate::model::Evidence {
                status: crate::model::EvidenceState::Fresh {
                    observed_at: "now".into(),
                },
                value: crate::model::Inventory {
                    dependencies: vec![
                        Dependency {
                            ecosystem: "npm".into(),
                            name: "pkg".into(),
                            version: "2.0.0".into(),
                            resolved: true,
                            evidence: "a/bun.lock".into(),
                        },
                        Dependency {
                            ecosystem: "npm".into(),
                            name: "pkg".into(),
                            version: "*".into(),
                            resolved: false,
                            evidence: "b/package.json".into(),
                        },
                    ],
                    ..Default::default()
                },
            },
            ..Default::default()
        };
        assert_eq!(exposure(&release, &advisory), Exposure::Unknown);
        release.inventory.value.dependencies[1].evidence = "a/package.json".into();
        assert_eq!(exposure(&release, &advisory), Exposure::Unaffected);
    }
}
