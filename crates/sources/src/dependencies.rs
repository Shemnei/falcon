use anyhow::Result;
use falcon_core::model::Dependency;
use serde_json::Value;

pub fn packages(path: &str, content: &str) -> Result<Vec<falcon_core::model::Package>> {
    use falcon_core::model::Package;
    let filename = path.rsplit('/').next().unwrap_or(path);
    let (ecosystem, name, version) = match filename {
        "package.json" => {
            let data: Value = serde_json::from_str(content)?;
            (
                "npm",
                data["name"].as_str().map(str::to_owned),
                data["version"].as_str().map(str::to_owned),
            )
        }
        "Cargo.toml" | "pyproject.toml" => {
            let data: toml::Value = toml::from_str(content)?;
            let package = if filename == "Cargo.toml" {
                data.get("package")
            } else {
                data.get("project")
                    .or_else(|| data.get("tool").and_then(|t| t.get("poetry")))
            };
            (
                if filename == "Cargo.toml" {
                    "rust"
                } else {
                    "pip"
                },
                package
                    .and_then(|p| p.get("name"))
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned),
                package
                    .and_then(|p| p.get("version"))
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned),
            )
        }
        _ => return Ok(Vec::new()),
    };
    Ok(name
        .map(|name| {
            vec![Package {
                ecosystem: ecosystem.into(),
                name,
                version,
                evidence: path.into(),
            }]
        })
        .unwrap_or_default())
}

pub fn supported(path: &str) -> bool {
    matches!(
        path.rsplit('/').next().unwrap_or(path),
        "package.json"
            | "bun.lock"
            | "bun.lockb"
            | "Cargo.toml"
            | "Cargo.lock"
            | "pyproject.toml"
            | "uv.lock"
            | "poetry.lock"
            | "requirements.txt"
            | ".gitmodules"
    )
}

pub fn parse(path: &str, content: &str) -> Result<Vec<Dependency>> {
    let mut result = Vec::new();
    let mut push = |ecosystem: &str, name: &str, version: &str, resolved: bool| {
        result.push(Dependency {
            ecosystem: ecosystem.into(),
            name: name.into(),
            version: version.into(),
            resolved,
            evidence: path.into(),
        })
    };
    let filename = path.rsplit('/').next().unwrap_or(path);
    match filename {
        "bun.lock" => {
            let data: Value = json5::from_str(content)?;
            for package in data["packages"]
                .as_object()
                .into_iter()
                .flat_map(|p| p.values())
            {
                if let Some(spec) = package[0].as_str()
                    && let Some((name, version)) = spec.rsplit_once('@')
                {
                    let exact = version.chars().next().is_some_and(|c| c.is_ascii_digit())
                        && !version.contains([':', '/', ' ']);
                    push("npm", name, version, exact);
                }
            }
        }
        "package.json" => {
            let data: Value = serde_json::from_str(content)?;
            for field in [
                "dependencies",
                "devDependencies",
                "optionalDependencies",
                "peerDependencies",
            ] {
                for (name, version) in data[field].as_object().into_iter().flatten() {
                    if let Some(version) = version.as_str() {
                        push("npm", name, version, false);
                    }
                }
            }
        }
        "Cargo.lock" | "uv.lock" | "poetry.lock" => {
            let data: toml::Value = toml::from_str(content)?;
            let ecosystem = if filename == "Cargo.lock" {
                "rust"
            } else {
                "pip"
            };
            for package in data
                .get("package")
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
            {
                if let (Some(name), Some(version)) = (
                    package.get("name").and_then(toml::Value::as_str),
                    package.get("version").and_then(toml::Value::as_str),
                ) {
                    push(ecosystem, name, version, true);
                }
            }
        }
        "Cargo.toml" => {
            let data: toml::Value = toml::from_str(content)?;
            fn collect(value: &toml::Value, push: &mut impl FnMut(&str, &str, &str, bool)) {
                if let Some(table) = value.as_table() {
                    for (key, value) in table {
                        if ["dependencies", "dev-dependencies", "build-dependencies"]
                            .contains(&key.as_str())
                        {
                            for (name, spec) in value.as_table().into_iter().flatten() {
                                let actual_name = spec
                                    .get("package")
                                    .and_then(toml::Value::as_str)
                                    .unwrap_or(name);
                                let version = spec
                                    .as_str()
                                    .or_else(|| spec.get("version").and_then(toml::Value::as_str))
                                    .unwrap_or("workspace/path/git");
                                push("rust", actual_name, version, false);
                            }
                        } else if value.is_table() {
                            collect(value, push);
                        }
                    }
                }
            }
            collect(&data, &mut push);
        }
        "pyproject.toml" => {
            let data: toml::Value = toml::from_str(content)?;
            let mut requirements = Vec::new();
            if let Some(project) = data.get("project") {
                requirements.extend(
                    project
                        .get("dependencies")
                        .and_then(toml::Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(toml::Value::as_str),
                );
                for group in project
                    .get("optional-dependencies")
                    .and_then(toml::Value::as_table)
                    .into_iter()
                    .flat_map(|t| t.values())
                {
                    requirements.extend(
                        group
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(toml::Value::as_str),
                    );
                }
            }
            for requirement in requirements {
                if let Some((name, version, _)) = requirement_parts(requirement) {
                    push("pip", &name, &version, false);
                }
            }
            if let Some(dependencies) = data
                .get("tool")
                .and_then(|t| t.get("poetry"))
                .and_then(|p| p.get("dependencies"))
                .and_then(toml::Value::as_table)
            {
                for (name, spec) in dependencies {
                    if name != "python" {
                        push(
                            "pip",
                            name,
                            spec.as_str()
                                .or_else(|| spec.get("version").and_then(toml::Value::as_str))
                                .unwrap_or("path/git"),
                            false,
                        );
                    }
                }
            }
        }
        "requirements.txt" => {
            for line in content.lines() {
                if let Some((name, version, exact)) = requirement_parts(line) {
                    push("pip", &name, &version, exact);
                }
            }
        }
        ".gitmodules" => {
            // URLs provide identity hints only; gitlinks carry the pinned revisions.
            let mut name = String::new();
            for line in content.lines().map(str::trim) {
                if line.starts_with("[submodule ") {
                    name = line
                        .trim_start_matches("[submodule ")
                        .trim_end_matches(']')
                        .trim_matches('"')
                        .into();
                }
                if let Some(url) = line
                    .strip_prefix("url")
                    .and_then(|s| s.trim_start().strip_prefix('='))
                {
                    push("git-url", &name, url.trim(), false);
                }
            }
        }
        _ => {}
    }
    Ok(result)
}

fn requirement_parts(line: &str) -> Option<(String, String, bool)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with(['#', '-']) {
        return None;
    }
    let regex = regex::Regex::new(r"^([A-Za-z0-9][A-Za-z0-9._-]*)(?:\[[^]]+\])?\s*(.*)$").ok()?;
    let captures = regex.captures(line)?;
    let spec = captures[2].split(';').next()?.split(" #").next()?.trim();
    let version = spec.strip_prefix("==").unwrap_or(spec);
    let exact =
        spec.starts_with("==") && !version.is_empty() && !version.contains(['*', ',', ' ', '\\']);
    Some((captures[1].into(), version.into(), exact))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bun_scoped_packages_and_trailing_commas() {
        let deps = parse(
            "bun.lock",
            r#"{"packages":{"@org/pkg":["@org/pkg@1.2.3","",{},"sha"],},}"#,
        )
        .unwrap();
        assert_eq!(deps[0].name, "@org/pkg");
        assert_eq!(deps[0].version, "1.2.3");
        assert!(deps[0].resolved);
    }
    #[test]
    fn python_ranges_are_not_exact() {
        let deps = parse(
            "requirements.txt",
            "thing==1.2.0\nother>=2\nwild==1.*\n-r base.txt",
        )
        .unwrap();
        assert_eq!(deps.len(), 3);
        assert!(deps[0].resolved);
        assert!(!deps[1].resolved);
        assert!(!deps[2].resolved);
    }
    #[test]
    fn python_parser_spellings_flow_through_core_identity_without_rewriting_evidence() {
        use falcon_core::{
            delivery,
            model::*,
            package::PackageKey,
            security::{self, Exposure},
        };

        let manifest = "[project]\nname = 'Foo-_.Bar'\ndependencies = ['foo__BAR>=1.0']\n";
        let packages = packages("pyproject.toml", manifest).unwrap();
        let declared = parse("pyproject.toml", manifest).unwrap();
        assert_eq!(packages[0].name, "Foo-_.Bar");
        assert_eq!(declared[0].name, "foo__BAR");
        let mut inventories = Vec::new();
        for (path, source, spelling) in [
            (
                "uv.lock",
                "[[package]]\nname = 'foo..bar'\nversion = '1.0'",
                "foo..bar",
            ),
            (
                "poetry.lock",
                "[[package]]\nname = 'FOO---BAR'\nversion = '1.0'",
                "FOO---BAR",
            ),
            ("requirements.txt", "Foo__._Bar==1.0", "Foo__._Bar"),
        ] {
            let mut dependencies = parse(path, source).unwrap();
            assert_eq!(dependencies[0].name, spelling);
            assert_eq!(
                PackageKey::new(&dependencies[0].ecosystem, &dependencies[0].name),
                PackageKey::new("pip", &packages[0].name)
            );
            dependencies.extend(declared.clone());
            let mut owner = Repository::default();
            owner.observe(
                RepositoryObservation {
                    releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                        tag: "v1".into(),
                        inventory: ComponentOutcome::Fresh(Inventory {
                            commit: "sha".into(),
                            dependencies,
                            packages: packages.clone(),
                        }),
                        ..Default::default()
                    }]),
                    ..Default::default()
                },
                "observed",
            );
            let restored: Repository =
                serde_json::from_value(serde_json::to_value(owner).unwrap()).unwrap();
            let release = &restored.releases.value[0];
            let advisory = Advisory {
                id: "test".into(),
                ecosystem: "pip".into(),
                package: "foo-bar".into(),
                vulnerable_range: "<2.0".into(),
                patched_version: None,
                severity: "high".into(),
                state: "open".into(),
                url: String::new(),
            };
            assert_eq!(security::exposure(release, &advisory), Exposure::Affected);
            assert_eq!(
                delivery::internal_dependencies(release, std::slice::from_ref(&restored)).len(),
                2
            );
            inventories.push(release.clone());
        }
        for pair in inventories.windows(2) {
            assert_eq!(
                delivery::dependency_changes(&pair[0], &pair[1]),
                Some(vec![])
            );
        }
    }

    #[test]
    fn cargo_renames_and_target_dependencies() {
        let deps = parse(
            "Cargo.toml",
            "[target.'cfg(unix)'.dependencies]\nalias = { package = 'real', version = '1' }",
        )
        .unwrap();
        assert_eq!(deps[0].name, "real");
        assert!(!deps[0].resolved);
    }
}
