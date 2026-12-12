//! What the engine hands to every frontend: the DMS plugin, a bar module, the
//! `--json` output. Versioned, because a frontend installed separately may be
//! older or newer than the engine.

use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

use serde::Serialize;

use crate::fleet;
use crate::model::Project;
use crate::ssh::{self, SshConfigWriter, WriteOutcome};

pub const STATE_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub version: u32,
    /// The engine that wrote this, `0.1.0 (8425813)`.
    pub engine: String,
    /// Seconds since the epoch of the last finished refresh, 0 before the first.
    pub updated_at: u64,
    pub refreshing: bool,
    /// Seconds between polls.
    pub refresh_interval: u64,
    pub demo: bool,
    /// Something is wrong that the bar icon should show: a project failed to
    /// load, the keyring is out of reach or the ssh config could not be written.
    pub problem: bool,
    /// Why the Secret Service could not be reached in the last round. Without
    /// it no token can be added or read, even before the first label.
    pub keyring_error: Option<String>,
    pub projects: Vec<Project>,
    pub ssh: SshState,
}

impl State {
    pub fn new(engine: &str, projects: Vec<Project>, ssh: SshState, keyring_error: Option<String>) -> Self {
        let problem = projects.iter().any(|p| !p.is_ok())
            || keyring_error.is_some()
            || matches!(ssh.status, SshStatus::Failed { .. });
        Self {
            version: STATE_VERSION,
            engine: engine.into(),
            updated_at: 0,
            refreshing: false,
            refresh_interval: 0,
            demo: false,
            problem,
            keyring_error,
            projects,
            ssh,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshState {
    pub status: SshStatus,
    /// Where Rackbar's file lives.
    pub folder: String,
    /// The two lines for the end of `~/.ssh/config`.
    pub include: String,
    /// A command that appends them.
    pub append_command: String,
    /// Whether `~/.ssh/config` already includes Rackbar's file.
    pub included: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum SshStatus {
    Off,
    Demo,
    /// Nothing loaded yet.
    Waiting,
    /// These labels failed to load, and writing without them would delete
    /// their hosts over a passing error.
    #[serde(rename_all = "camelCase")]
    Incomplete {
        labels: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    Synced {
        hosts: usize,
        at: u64,
        changed: bool,
    },
    #[serde(rename_all = "camelCase")]
    Failed {
        message: String,
    },
}

pub struct SshSettings<'a> {
    pub enabled: bool,
    pub user: &'a str,
    pub identity_file: &'a str,
}

/// Brings the ssh config in step with `projects`, if that is safe, and says
/// what happened. `folder` is Rackbar's own; it is created, mode 700, when
/// missing. With no accounts at all, no hosts is the complete picture:
/// removing the last label must empty the file, not leave its hosts behind.
pub fn sync_ssh(
    settings: &SshSettings,
    folder: &Path,
    demo: bool,
    has_accounts: bool,
    projects: &[Project],
    now: u64,
) -> SshStatus {
    if !settings.enabled {
        return SshStatus::Off;
    }
    if demo {
        return SshStatus::Demo;
    }
    if has_accounts && !fleet::can_sync_ssh(projects) {
        let labels: Vec<String> = projects.iter().filter(|p| !p.is_ok()).map(|p| p.label.clone()).collect();
        return if labels.is_empty() { SshStatus::Waiting } else { SshStatus::Incomplete { labels } };
    }
    let hosts = fleet::ssh_hosts(projects);
    let text = match ssh::render(&hosts, settings.user, settings.identity_file) {
        Ok(text) => text,
        Err(error) => return SshStatus::Failed { message: error.to_string() },
    };
    if let Err(error) = DirBuilder::new().recursive(true).mode(0o700).create(folder) {
        return SshStatus::Failed { message: format!("cannot create {}: {error}", folder.display()) };
    }
    match SshConfigWriter::new(folder).write(&text) {
        Ok(outcome) => SshStatus::Synced { hosts: hosts.len(), at: now, changed: outcome == WriteOutcome::Written },
        Err(error) => SshStatus::Failed { message: error.to_string() },
    }
}
