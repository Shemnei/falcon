use falcon_storage::{SCHEMA_VERSION, Store};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    time::timeout,
};

fn falcon(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_falcon"));
    command
        .env("FALCON_DATA_DIR", dir)
        .env("FALCON_WEB_DIR", dir)
        .env("FALCON_PORT", "0")
        .kill_on_drop(true);
    command
}

async fn start(dir: &Path) -> Child {
    let mut child = falcon(dir)
        .arg("--no-open")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // The address is printed only after startup and binding an ephemeral port.
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let address = timeout(Duration::from_secs(10), lines.next_line())
        .await
        .expect("server startup timed out")
        .unwrap()
        .expect("server exited during startup");
    assert!(address.contains("http://127.0.0.1:"), "{address}");
    child
}

#[tokio::test]
async fn only_one_server_per_database_until_process_exit() {
    let first = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    for dir in [&first, &other] {
        std::fs::write(dir.path().join("index.html"), "Falcon").unwrap();
    }
    let dir = first.path();
    let mut owner = start(dir).await;
    let mut independent = start(other.path()).await;

    for arg in ["--no-open", "--check"] {
        let output = timeout(Duration::from_secs(10), falcon(dir).arg(arg).output())
            .await
            .expect("second writer did not exit")
            .unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success());
        assert!(error.contains("already in use"), "{error}");
        assert!(error.contains("falcon.sqlite"), "{error}");
    }
    let status = falcon(dir).arg("--db-status").output().await.unwrap();
    assert!(status.status.success(), "{status:?}");
    assert!(String::from_utf8_lossy(&status.stdout).contains(&format!("schema v{SCHEMA_VERSION}")));

    // No shutdown hook or manual lock cleanup should be needed after a crash.
    owner.kill().await.unwrap();
    let mut restarted = start(dir).await;
    assert!(independent.try_wait().unwrap().is_none());
    restarted.kill().await.unwrap();
    independent.kill().await.unwrap();

    // Only the two successful starts should have allocated epochs.
    let mut store = Store::open(&dir.join("falcon.sqlite")).unwrap();
    assert_eq!(store.next_state_epoch().unwrap(), 3);
}
