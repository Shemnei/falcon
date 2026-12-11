use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, NaiveDate, Timelike, Utc};
use serde::Serialize;
use std::path::PathBuf;

pub const HELP: &str = "Synthetic, offline Falcon workspace (always a new database).
  --scenario PATH     Scenario JSON (default: bundled mixed-services scenario)
  --output PATH       New directory to create; existing paths are refused
  --seed NUMBER       Deterministic generated variation (default: 42)
  --scale NUMBER      Generated-work multiplier, 0..20 (default: 1)
  --at DATE           Reference UTC date or RFC3339 instant (default: now)
  --history-days N    Retained synthetic history, 1..366 (default: 180)
The server also accepts --no-open and --check alongside --demo.";

#[derive(Clone, Debug, Serialize)]
pub struct Options {
    pub scenario: Option<PathBuf>,
    pub output: Option<PathBuf>,
    pub seed: u64,
    pub scale: usize,
    pub at: DateTime<Utc>,
    pub history_days: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            scenario: None,
            output: None,
            seed: 42,
            scale: 1,
            at: Utc::now().with_nanosecond(0).expect("valid nanosecond"),
            history_days: 180,
        }
    }
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(flag) = args.next() {
            let value = args
                .next()
                .with_context(|| format!("Missing value for {flag}"))?;
            match flag.as_str() {
                "--scenario" => options.scenario = Some(value.into()),
                "--output" => options.output = Some(value.into()),
                "--seed" => options.seed = value.parse().context("Invalid seed")?,
                "--scale" => options.scale = value.parse().context("Invalid scale")?,
                "--history-days" => {
                    options.history_days = value.parse().context("Invalid history days")?
                }
                "--at" => {
                    options.at = DateTime::parse_from_rfc3339(&value)
                        .map(|at| at.with_timezone(&Utc))
                        .or_else(|_| {
                            NaiveDate::parse_from_str(&value, "%Y-%m-%d")
                                .map(|day| day.and_hms_opt(12, 0, 0).expect("valid noon").and_utc())
                        })
                        .context("--at expects YYYY-MM-DD or an RFC3339 instant")?;
                }
                _ => bail!("Unknown demo option: {flag}\n{HELP}"),
            }
        }
        options.validate()?;
        Ok(options)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(self.scale <= 20, "--scale must be between 0 and 20");
        ensure!(
            (1..=366).contains(&self.history_days),
            "--history-days must be between 1 and 366"
        );
        ensure!(
            self.at
                .checked_sub_signed(chrono::Duration::days(367))
                .is_some(),
            "Reference date too early"
        );
        Ok(())
    }
}
