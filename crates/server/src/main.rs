mod api;
mod delivery;
mod inbox;
mod sync;
#[cfg(test)]
mod tests;

use falcon_core::{model::*, store::Store};
use std::{
    future::IntoFuture,
    path::PathBuf,
    sync::{Arc, Mutex},
};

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
    let store = Store::open(&path.join("falcon.sqlite"))?;
    let config: Config = store.load("config")?;
    if std::env::args().any(|arg| arg == "--check") {
        config.validate()?;
        println!(
            "Falcon storage OK: {} ({} opted-in repositories)",
            path.display(),
            config.repositories.len()
        );
        return Ok(());
    }
    let runtime = api::Runtime::new(store)?;
    if !runtime.demo_mode {
        falcon_sources::credentials::configure(&path)?;
        falcon_sources::configure_github_cache(&path.join("falcon.sqlite"))?;
    }
    let (events, _) = tokio::sync::broadcast::channel(32);
    let state = api::AppState {
        runtime: Arc::new(Mutex::new(runtime)),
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
