/// Ecosystem-scoped package identity, separate from source spelling and evidence.
///
/// Ecosystems use Falcon's source identifiers (`pip`, `npm`, `rust`, etc.). Only
/// Python distribution names have PEP 503 equivalence here; other ecosystems,
/// including unknown ones and Git paths, retain their exact names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackageKey {
    ecosystem: String,
    name: String,
}

impl PackageKey {
    pub fn new(ecosystem: &str, name: &str) -> Self {
        let name = if ecosystem == "pip" {
            let mut normalized = String::with_capacity(name.len());
            let mut separator = false;
            for character in name.chars() {
                if matches!(character, '-' | '_' | '.') {
                    if !separator {
                        normalized.push('-');
                    }
                    separator = true;
                } else {
                    normalized.push(character.to_ascii_lowercase());
                    separator = false;
                }
            }
            normalized
        } else {
            name.to_owned()
        };
        Self {
            ecosystem: ecosystem.to_owned(),
            name,
        }
    }

    pub fn ecosystem(&self) -> &str {
        &self.ecosystem
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};

    #[test]
    fn python_separator_runs_and_case_share_one_identity() {
        let expected = PackageKey::new("pip", "foo-bar");
        let aliases = [
            "foo-bar",
            "Foo_Bar",
            "foo.bar",
            "foo__bar",
            "FOO..BAR",
            "foo---bar",
            "Foo-_.__.-Bar",
        ];
        let ordered: BTreeSet<_> = aliases
            .iter()
            .map(|name| PackageKey::new("pip", name))
            .collect();
        let hashed: HashSet<_> = aliases
            .iter()
            .map(|name| PackageKey::new("pip", name))
            .collect();
        assert_eq!(ordered, BTreeSet::from([expected.clone()]));
        assert_eq!(hashed, HashSet::from([expected]));
        assert_eq!(PackageKey::new("pip", "A_..-B--._C").name(), "a-b-c");
    }

    #[test]
    fn identity_preserves_package_boundaries_ecosystems_and_non_python_names() {
        assert_ne!(
            PackageKey::new("pip", "foobar"),
            PackageKey::new("pip", "foo-bar")
        );
        assert_ne!(
            PackageKey::new("pip", "foo-bar"),
            PackageKey::new("npm", "foo-bar")
        );
        for ecosystem in ["npm", "rust", "git", "git-url", "unknown"] {
            for name in ["Foo__Bar", "@Scope/foo.bar", "a/b", "a-b"] {
                assert_eq!(PackageKey::new(ecosystem, name).name(), name);
            }
            assert_ne!(
                PackageKey::new(ecosystem, "foo_bar"),
                PackageKey::new(ecosystem, "foo-bar")
            );
            assert_ne!(
                PackageKey::new(ecosystem, "Foo"),
                PackageKey::new(ecosystem, "foo")
            );
        }
        assert_ne!(
            PackageKey::new("npm", "@one/pkg"),
            PackageKey::new("npm", "@two/pkg")
        );
        assert_ne!(PackageKey::new("git", "a/b"), PackageKey::new("git", "a-b"));
    }
}
