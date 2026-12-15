use crate::model::{Item, Kind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckSource {
    CheckRun,
    CommitStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub source: CheckSource,
    pub name: String,
    pub status: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checks {
    pub sha: String,
    pub merge_status: Option<String>,
    pub rows: Vec<Check>,
    /// True only after both GitHub connections have reached their last page.
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Ci {
    Failed,
    Pending,
    Cancelled,
    Passed,
    Skipped,
    Empty,
    Incomplete,
    Unavailable,
}

impl Ci {
    pub fn dimension(self) -> &'static str {
        match self {
            Self::Passed => "Passing",
            Self::Failed => "Failing",
            Self::Pending => "Pending",
            Self::Cancelled => "Cancelled",
            Self::Skipped => "Skipped / neutral",
            Self::Empty => "No checks",
            Self::Incomplete => "Incomplete",
            Self::Unavailable => "Unavailable",
        }
    }
}

impl Check {
    pub fn outcome(&self) -> Ci {
        match self.status.as_str() {
            "FAILURE" | "ERROR" | "TIMED_OUT" | "ACTION_REQUIRED" | "STARTUP_FAILURE" | "STALE" => {
                Ci::Failed
            }
            "CANCELLED" => Ci::Cancelled,
            "SUCCESS" => Ci::Passed,
            "SKIPPED" | "NEUTRAL" => Ci::Skipped,
            _ => Ci::Pending,
        }
    }
}

#[derive(Serialize)]
pub struct CiSummary<'a> {
    pub outcome: Ci,
    pub total: usize,
    pub failures: Vec<&'a str>,
}

impl Item {
    pub fn merge_status(&self) -> Option<&str> {
        let checks = self.head_checks()?;
        if !checks.complete || self.raw["githubDetailError"].is_string() {
            return None;
        }
        checks.merge_status.as_deref()
    }

    pub fn head_checks(&self) -> Option<&Checks> {
        self.checks
            .as_ref()
            .filter(|c| !c.sha.is_empty() && self.raw["headRefOid"].as_str() == Some(&c.sha))
    }

    pub fn ci(&self) -> Option<Ci> {
        if self.kind != Kind::PullRequest {
            return None;
        }
        if self.raw["githubDetailError"].is_string() {
            return Some(Ci::Unavailable);
        }
        let Some(checks) = self.head_checks().filter(|c| c.complete) else {
            return Some(Ci::Incomplete);
        };
        // A skipped or neutral check is not positive evidence on its own.
        Some(
            checks
                .rows
                .iter()
                .map(Check::outcome)
                .min_by_key(|outcome| match outcome {
                    Ci::Failed => 0,
                    Ci::Pending => 1,
                    Ci::Cancelled => 2,
                    Ci::Passed => 3,
                    _ => 4,
                })
                .unwrap_or(Ci::Empty),
        )
    }

    pub fn ci_summary(&self) -> Option<CiSummary<'_>> {
        let outcome = self.ci()?;
        let rows = self.head_checks().map_or(&[][..], |c| c.rows.as_slice());
        Some(CiSummary {
            outcome,
            total: rows.len(),
            failures: rows
                .iter()
                .filter(|r| r.outcome() == Ci::Failed)
                .map(|r| r.name.as_str())
                .collect(),
        })
    }
}
