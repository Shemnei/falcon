mod api;
#[cfg(test)]
mod benchmark;
mod delivery;
mod logs;
mod sync;
#[cfg(test)]
mod tests;

use falcon_storage::{SCHEMA_VERSION, Store};
use std::{future::IntoFuture, path::PathBuf, sync::Arc};

fn main() -> anyhow::Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    let result = runtime.block_on(run());
    // Blocking HTTP requests have their own timeout; never hold process exit on them.
    runtime.shutdown_timeout(std::time::Duration::from_secs(1));
    result
}

async fn run() -> anyhow::Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let demo = args.iter().any(|arg| arg == "--demo");
    let status = args.iter().any(|arg| arg == "--db-status");
    anyhow::ensure!(!status || args.len() == 1, "Use --db-status on its own");
    if demo && args.iter().any(|arg| arg == "--help") {
        println!("{}", falcon_demo::HELP);
        return Ok(());
    }
    let directories = directories::ProjectDirs::from("dev", "falcon", "Falcon")
        .expect("User data directory unavailable");
    let path = if demo {
        let options = falcon_demo::Options::parse(
            args.iter()
                .filter(|arg| !matches!(arg.as_str(), "--demo" | "--no-open" | "--check"))
                .cloned(),
        )?;
        let seeded = falcon_demo::seed(&options)?;
        println!(
            "Synthetic offline workspace: {} items, {} observations",
            seeded.items, seeded.observations
        );
        seeded.directory
    } else {
        std::env::var_os("FALCON_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| directories.data_local_dir().to_owned())
    };
    let database = path.join("falcon.sqlite");
    if status {
        let version = falcon_storage::schema_version(&database)?;
        println!(
            "{}: schema v{version}, target v{SCHEMA_VERSION}",
            database.display()
        );
        return Ok(());
    }
    let store = Store::open(&database)?;
    if args.iter().any(|arg| arg == "--check") {
        store.check()?;
        store.load_jobs::<falcon_application::sync::SyncJob>()?;
        println!(
            "Falcon storage OK: {} (schema v{SCHEMA_VERSION}, {} opted-in repositories)",
            store.path(),
            store.config()?.repositories.len()
        );
        return Ok(());
    }
    let mut runtime = api::Runtime::new(store)?;
    let log_dir = path.join("logs");
    let _log_guard = logs::init(&log_dir)?;
    runtime.log_dir = Some(log_dir);
    tracing::info!("Server starting");
    if !runtime.demo_mode {
        falcon_sources::credentials::configure(&path)?;
        falcon_sources::configure_github_cache(runtime.store.github_cache()?);
    }
    let (events, _) = tokio::sync::broadcast::channel(32);
    let state = api::AppState {
        runtime: Arc::new(falcon_application::runtime::Shared::new(runtime)),
        events,
        shutdown: tokio_util::sync::CancellationToken::new(),
    };
    sync::spawn_background(state.clone());
    let web = std::env::var_os("FALCON_WEB_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/dist"));
    anyhow::ensure!(
        web.join("index.html").exists(),
        "Web UI not built. Run `bun install` and `bun run build` in web/ first, or set FALCON_WEB_DIR."
    );
    let port: u16 = std::env::var("FALCON_PORT")
        .unwrap_or_else(|_| "4317".into())
        .parse()?;
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    let address = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    println!("Falcon → {address}\nLocal data → {}", path.display());
    if !std::env::args().any(|arg| arg == "--no-open") {
        let _ = webbrowser::open(&address);
    }
    let shutdown = state.shutdown.clone();
    let signal = shutdown.clone();
    let server =
        axum::serve(listener, api::router(state, web)).with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            falcon_sources::shutdown();
            signal.cancel();
        });
    tokio::select! {
        result = server.into_future() => result?,
        _ = async {
            shutdown.cancelled().await;
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        } => {}
    }
    Ok(())
}
