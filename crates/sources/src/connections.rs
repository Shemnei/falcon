use crate::{Scope, scopes};
use falcon_core::model::*;
use serde::{Deserialize, Serialize};

/// Source connection identity only: environment names, never credential values.
/// Scope membership and delivery policy do not belong to the work connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider")]
pub enum WorkConnection {
    GitHub,
    Jira {
        base_url: String,
        email_env: String,
        token_env: String,
    },
    Linear {
        token_env: String,
    },
}

/// Owns the upcoming candidate, not published releases, alerts, deployments or PRs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryConfiguration {
    pub release_branch: Option<String>,
}

/// Captured once at job creation and persisted unchanged with its work cursor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeIdentity {
    pub work: WorkConnection,
    pub delivery: Option<DeliveryConfiguration>,
}

/// Canonical identities for one configuration. Absence represents scope membership,
/// independently of either connection or delivery configuration equality.
pub struct Connections(Vec<(Scope, ScopeIdentity)>);

impl Connections {
    pub fn new(config: &Config) -> Self {
        Self(
            scopes(config)
                .into_iter()
                .map(|scope| {
                    let work = match scope.source {
                        Source::GitHub => WorkConnection::GitHub,
                        Source::Jira => {
                            let jira = config.jira.as_ref().expect("configured Jira scope");
                            WorkConnection::Jira {
                                base_url: jira.base_url.clone(),
                                email_env: jira.email_env.clone(),
                                token_env: jira.token_env.clone(),
                            }
                        }
                        Source::Linear => WorkConnection::Linear {
                            token_env: config
                                .linear
                                .as_ref()
                                .expect("configured Linear scope")
                                .token_env
                                .clone(),
                        },
                    };
                    let delivery =
                        (scope.source == Source::GitHub).then(|| DeliveryConfiguration {
                            release_branch: config.release_branches.get(&scope.scope).cloned(),
                        });
                    (scope, ScopeIdentity { work, delivery })
                })
                .collect(),
        )
    }

    pub fn get(&self, scope: &Scope) -> Option<&ScopeIdentity> {
        self.0
            .iter()
            .find(|(s, _)| s == scope)
            .map(|(_, identity)| identity)
    }

    pub fn accepts_work(&self, scope: &Scope, identity: &ScopeIdentity) -> bool {
        self.get(scope)
            .is_some_and(|current| current.work == identity.work)
    }

    pub fn accepts_delivery(&self, scope: &Scope, identity: &ScopeIdentity) -> bool {
        self.get(scope).is_some_and(|current| current == identity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_delivery_and_membership_have_independent_identities() {
        let scope = Scope {
            source: Source::GitHub,
            scope: "org/repo".into(),
        };
        let mut config = Config {
            repositories: vec![scope.scope.clone()],
            ..Default::default()
        };
        let identity = Connections::new(&config).get(&scope).unwrap().clone();
        let persisted: ScopeIdentity =
            serde_json::from_str(&serde_json::to_string(&identity).unwrap()).unwrap();
        assert_eq!(identity, persisted);
        config
            .release_branches
            .insert(scope.scope.clone(), "release".into());
        let changed = Connections::new(&config);
        let overridden = changed.get(&scope).unwrap().clone();
        assert!(changed.accepts_work(&scope, &persisted));
        assert!(!changed.accepts_delivery(&scope, &persisted));
        config.release_branches.clear();
        let default_branch = Connections::new(&config);
        assert!(default_branch.accepts_work(&scope, &overridden));
        assert!(!default_branch.accepts_delivery(&scope, &overridden));
        config.repositories.clear();
        let removed = Connections::new(&config);
        assert!(!removed.accepts_work(&scope, &persisted));
        assert!(!removed.accepts_delivery(&scope, &persisted));
    }

    #[test]
    fn every_actual_ticket_connection_field_invalidates_work_but_other_memberships_do_not() {
        let scope = Scope {
            source: Source::Jira,
            scope: "ENG".into(),
        };
        let config = Config {
            jira: Some(JiraConfig {
                base_url: "https://jira.example".into(),
                email_env: "EMAIL".into(),
                token_env: "TOKEN".into(),
                projects: vec!["ENG".into()],
            }),
            linear: Some(LinearConfig {
                token_env: "LINEAR".into(),
                teams: vec!["TEAM".into()],
            }),
            ..Default::default()
        };
        let original = Connections::new(&config);
        let identity = original.get(&scope).unwrap();
        for field in ["base_url", "email_env", "token_env", "projects"] {
            let mut changed = config.clone();
            let jira = changed.jira.as_mut().unwrap();
            match field {
                "base_url" => jira.base_url = "https://other.example".into(),
                "email_env" => jira.email_env = "OTHER_EMAIL".into(),
                "token_env" => jira.token_env = "OTHER_TOKEN".into(),
                _ => jira.projects.clear(),
            }
            assert!(
                !Connections::new(&changed).accepts_work(&scope, identity),
                "{field}"
            );
        }
        let mut changed = config.clone();
        changed.jira.as_mut().unwrap().projects.push("OTHER".into());
        assert!(Connections::new(&changed).accepts_work(&scope, identity));
        changed.jira = None;
        assert!(!Connections::new(&changed).accepts_work(&scope, identity));
        let linear = Scope {
            source: Source::Linear,
            scope: "TEAM".into(),
        };
        let identity = original.get(&linear).unwrap();
        assert!(Connections::new(&changed).accepts_work(&linear, identity));
        changed.linear.as_mut().unwrap().token_env = "OTHER".into();
        assert!(!Connections::new(&changed).accepts_work(&linear, identity));
    }
}
