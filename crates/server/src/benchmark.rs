//! Offline load test: exercise the production router and writer on a disposable DB.
use super::api::{self, AppState, Notification, Runtime};
use falcon_application::runtime::Shared;
use falcon_storage::Store;
use std::{path::Path, sync::Arc, time::Duration};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires a rich organization fixture and Chromium"]
async fn organization_load() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture = root.join(std::env::var("FALCON_FIXTURE")?);
    let temp = tempfile::tempdir_in(root.join("target"))?;
    let database = temp.path().join("falcon.sqlite");
    std::fs::copy(fixture.join("falcon.sqlite"), &database)?;
    let runtime = Runtime::new(Store::open(&database)?)?;
    assert!(runtime.demo_mode && runtime.snapshot.items.len() == 250_000);
    let state = AppState {
        runtime: Arc::new(Shared::new(runtime)),
        events: tokio::sync::broadcast::channel(32).0,
        shutdown: Default::default(),
    };
    let router = api::router(state.clone(), root.join("web/dist"))
        .route("/benchmark", axum::routing::post(move || simulate(state)));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let task = tokio::spawn(async move { axum::serve(listener, router).await });
    let result = tokio::process::Command::new("python3")
        .current_dir(root)
        .args([
            "crates/application/examples/measure.py",
            &port.to_string(),
            "--rich",
        ])
        .status()
        .await?;
    task.abort();
    assert!(result.success());
    Ok(())
}

async fn simulate(state: AppState) {
    tokio::task::spawn_blocking(move || {
        for phase in ["Queued", "Running", "Failed", "Running", "Succeeded"] {
            let mut r = state.runtime.write();
            r.refresh_revision += 1;
            r.syncing = matches!(phase, "Queued" | "Running");
            r.status = format!("Benchmark {phase}");
            r.jobs[0].state = phase.into();
            r.jobs[0].error = (phase == "Failed").then(|| "Synthetic timeout".into());
            if phase == "Succeeded" {
                let i = r
                    .snapshot
                    .items
                    .iter()
                    .position(|p| p.key == "org/repo-0#20001")
                    .unwrap();
                r.snapshot.items[i].title = "Refreshed integration".into();
                r.data_revision += 1;
                r.delivery_revision += 1;
                r.persist(Some("2026-11-17T13:00:00Z".parse().unwrap()))
                    .unwrap();
            }
            drop(r);
            let _ = state.events.send(Notification::Change);
            std::thread::sleep(Duration::from_millis(450));
        }
    })
    .await
    .unwrap();
}
