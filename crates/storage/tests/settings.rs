use falcon_core::{model::*, settings::SettingsDraft};
use falcon_storage::Store;
use std::path::Path;

fn draft() -> SettingsDraft {
    let mut preferences = Preferences::default();
    preferences.filter.developer = Some("Alice".into());
    preferences.views.insert(
        "Daily".into(),
        SavedView {
            path: "/work".into(),
            params: Default::default(),
            filter: Some(preferences.filter.clone()),
        },
    );
    preferences.default_view = Some("Daily".into());
    SettingsDraft {
        config: Config {
            repositories: vec!["org/repo".into()],
            users: vec![Developer {
                name: "Alice".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        preferences,
    }
}

#[test]
fn profile_and_view_renames_preserve_references() {
    let mut draft = draft();
    draft.rename_developer(0, "Alex".into());
    assert_eq!(draft.preferences.filter.developer.as_deref(), Some("Alex"));
    assert_eq!(
        draft.preferences.views["Daily"]
            .filter
            .as_ref()
            .unwrap()
            .developer
            .as_deref(),
        Some("Alex")
    );
    draft.rename_view("Daily", "Standup").unwrap();
    assert_eq!(draft.preferences.default_view.as_deref(), Some("Standup"));
    draft.remove_developer(0);
    assert!(
        draft.preferences.views["Standup"]
            .filter
            .as_ref()
            .unwrap()
            .developer
            .is_none()
    );
    draft.remove_view("Standup");
    assert!(draft.preferences.default_view.is_none());
    draft.validate().unwrap();
}

#[test]
fn invalid_draft_cannot_replace_persisted_settings() {
    let mut store = Store::open(Path::new(":memory:")).unwrap();
    let initial = draft();
    store
        .apply_settings(&initial, &Snapshot::default(), &Vec::<String>::new())
        .unwrap();
    let mut edited = initial.clone();
    edited.config.repositories.push("invalid".into());
    edited.preferences.views.clear();
    assert!(
        store
            .apply_settings(&edited, &Snapshot::default(), &Vec::<String>::new())
            .is_err()
    );
    assert_eq!(store.config().unwrap(), initial.config);
    assert_eq!(store.preferences().unwrap(), initial.preferences);
}

#[test]
fn scope_removal_prunes_current_cache_on_commit() {
    let mut store = Store::open(Path::new(":memory:")).unwrap();
    let mut draft = draft();
    let snapshot = Snapshot {
        repositories: vec![
            Repository {
                name: "org/repo".into(),
                ..Default::default()
            },
            Repository {
                name: "org/excluded".into(),
                ..Default::default()
            },
        ]
        .into(),
        ..Default::default()
    };
    let saved = store
        .apply_settings(&draft, &snapshot, &Vec::<String>::new())
        .unwrap();
    assert_eq!(saved.repositories.len(), 1);
    draft.config.repositories.clear();
    let saved = store
        .apply_settings(&draft, &snapshot, &Vec::<String>::new())
        .unwrap();
    assert!(saved.repositories.is_empty());
    assert!(store.load_snapshot().unwrap().repositories.is_empty());
}

#[test]
fn malformed_credentials_and_orphan_branch_overrides_are_rejected() {
    let mut draft = draft();
    draft.config.jira = Some(JiraConfig {
        base_url: "https://user:password@example.com".into(),
        projects: vec![],
        email_env: "JIRA_EMAIL".into(),
        token_env: "JIRA_TOKEN".into(),
    });
    assert!(draft.validate().is_err());
    draft.config.jira.as_mut().unwrap().base_url = "https://example.atlassian.net".into();
    draft.config.jira.as_mut().unwrap().token_env = "not a variable".into();
    assert!(draft.validate().is_err());
    draft.config.jira = None;
    draft
        .config
        .release_branches
        .insert("org/excluded".into(), "main".into());
    assert!(draft.validate().is_err());
}
