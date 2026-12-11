use crate::api::{ApiError, ApiResult, AppState};
use axum::{Json, extract::State};
use falcon_core::{delivery, model::*, security};
use serde_json::{Value, json};

fn report(repo: &Repository, repositories: &[Repository]) -> Value {
    let release_report = |release: &Release, collection: &EvidenceState| {
        let exposure: Vec<_> = repo
            .advisories
            .value
            .iter()
            .map(|advisory| {
                if repo.advisories.status.is_fresh() && collection.is_fresh() {
                    format!("{:?}", security::exposure(release, advisory))
                } else {
                    "Unknown".into()
                }
            })
            .collect();
        let internal: Vec<_> = if collection.is_fresh() {
            delivery::internal_dependencies(release, repositories)
                .into_iter()
                .map(|link| json!({"dependency":link.dependency,"repositories":link.repositories}))
                .collect()
        } else {
            Vec::new()
        };
        json!({"release":release,"exposure":exposure,"internal":internal})
    };
    let fixes: Vec<_> = repo
        .advisories
        .value
        .iter()
        .map(|advisory| {
            if !repo.advisories.status.is_fresh() || !repo.releases.status.is_fresh() {
                return None;
            }
            let mut affected = false;
            repo.releases.value.iter().rev().find_map(|release| {
                match security::exposure(release, advisory) {
                    security::Exposure::Affected => {
                        affected = true;
                        None
                    }
                    security::Exposure::Unaffected if affected => Some(release.tag.clone()),
                    _ => None,
                }
            })
        })
        .collect();
    let changes = if repo.upcoming.status.is_fresh() && repo.releases.status.is_fresh() {
        repo.upcoming
            .value
            .as_ref()
            .zip(repo.releases.value.first())
            .and_then(|(next, previous)| delivery::dependency_changes(previous, next))
    } else {
        None
    };
    json!({
        "name":repo.name,"notes":repo.notes,
        "components":{"advisories":repo.advisories.status,"deployments":repo.deployments.status,"releases":repo.releases.status,"upcoming":repo.upcoming.status},
        "advisories":repo.advisories.value,"deployments":repo.deployments.value,
        "releases":repo.releases.value.iter().map(|r| release_report(r, &repo.releases.status)).collect::<Vec<_>>(),
        "upcoming":repo.upcoming.value.as_ref().map(|r| release_report(r, &repo.upcoming.status)),"fixes":fixes,
        "changes":changes
    })
}

pub async fn get(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    tokio::task::spawn_blocking(move || {
        let (snapshot, config) = {
            let runtime = state.runtime.lock().expect("runtime lock");
            (runtime.snapshot.clone(), runtime.config.clone())
        };
        let repositories: Vec<_> = config
            .repositories
            .iter()
            .map(
                |name| match snapshot.repositories.iter().find(|r| &r.name == name) {
                    Some(repo) => report(repo, &snapshot.repositories),
                    None => report(
                        &Repository {
                            name: name.clone(),
                            ..Default::default()
                        },
                        &snapshot.repositories,
                    ),
                },
            )
            .collect();
        Json(json!({"repositories":repositories}))
    })
    .await
    .map_err(|e| ApiError(axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}
