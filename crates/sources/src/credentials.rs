//! Local credential files are independent of exportable workspace settings.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
static WRITE: Mutex<()> = Mutex::new(());

pub fn configure(directory: &Path) -> Result<()> {
    DIRECTORY
        .set(directory.join("credentials"))
        .map_err(|_| anyhow::anyhow!("Credential store already initialized"))
}

#[derive(Clone, Copy, Deserialize)]
pub enum Service {
    Jira,
    Linear,
}
impl Service {
    fn file(self) -> &'static str {
        match self {
            Self::Jira => "jira.json",
            Self::Linear => "linear.json",
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Entry {
    site: String,
    email: String,
    token: String,
}

fn read(directory: &Path, service: Service) -> Result<Option<Entry>> {
    match fs::read(directory.join(service.file())) {
        Ok(bytes) => Ok(Some(
            serde_json::from_slice(&bytes).context("Cannot read saved credentials")?,
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn lookup(service: Service, site: &str) -> Result<Option<Entry>> {
    let Some(dir) = DIRECTORY.get() else {
        return Ok(None);
    };
    Ok(read(dir, service)?.filter(|entry| entry.site == site.trim_end_matches('/')))
}
pub fn saved(service: Service, site: &str) -> Result<bool> {
    Ok(lookup(service, site)?.is_some())
}

pub(crate) fn jira(config: &falcon_core::model::JiraConfig) -> Result<(String, String)> {
    if let Some(entry) = lookup(Service::Jira, &config.base_url)? {
        return Ok((entry.email, entry.token));
    }
    Ok((
        crate::tickets::secret(&config.email_env)?,
        crate::tickets::secret(&config.token_env)?,
    ))
}
pub(crate) fn linear(config: &falcon_core::model::LinearConfig) -> Result<String> {
    if let Some(entry) = lookup(Service::Linear, "")? {
        return Ok(entry.token);
    }
    crate::tickets::secret(&config.token_env)
}

pub fn change(service: Service, site: &str, email: &str, token: Option<&str>) -> Result<()> {
    let directory = DIRECTORY
        .get()
        .context("Local credential storage unavailable")?;
    let _guard = WRITE.lock().expect("credential write lock");
    let path = directory.join(service.file());
    let site = site.trim_end_matches('/');
    let Some(token) = token else {
        if saved(service, site)? {
            fs::remove_file(path)?;
        }
        return Ok(());
    };
    ensure!(
        !token.trim().is_empty() && token.len() <= 16384,
        "Enter a valid API token"
    );
    match service {
        Service::Linear => ensure!(site.is_empty(), "Unexpected Linear site"),
        Service::Jira => {
            let url = reqwest::Url::parse(site).context("Invalid Jira site")?;
            ensure!(
                url.scheme() == "https"
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none()
                    && url.path() == "/",
                "Enter the HTTPS origin of your Jira site"
            );
            ensure!(!email.trim().is_empty(), "Enter the Jira account email");
        }
    }
    persist(
        directory,
        &path,
        &Entry {
            site: site.into(),
            email: email.trim().into(),
            token: token.trim().into(),
        },
    )
}

#[cfg(unix)]
fn persist(directory: &Path, path: &Path, entry: &Entry) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    match fs::DirBuilder::new().mode(0o700).create(directory) {
        Ok(()) => (),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| -> Result<()> {
        file.write_all(&serde_json::to_vec(entry)?)?;
        file.sync_all()?;
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
#[cfg(not(unix))]
fn persist(_: &Path, _: &Path, _: &Entry) -> Result<()> {
    anyhow::bail!(
        "Private credential files are not supported on this platform; use environment variables"
    )
}
