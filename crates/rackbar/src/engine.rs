//! One round: tokens from the keyring, every provider asked, the answers
//! merged, the ssh config brought in step. The daemon runs it on a timer; the
//! command line runs it once when no daemon is there.

use std::time::{SystemTime, UNIX_EPOCH};

use rackbar_core::http::HttpTransport;
use rackbar_core::providers::hetzner::demo;
use rackbar_core::state::{SshSettings, SshState, SshStatus, State, sync_ssh};
use rackbar_core::{Accounts, FetchFailure, KeyFetch, Project, Providers, fleet, ssh};

use crate::config::Config;
use crate::keyring::Keyring;
use crate::paths::Paths;

pub const VERSION: &str = env!("RACKBAR_VERSION");

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Never fails as a whole: a keyring that cannot be reached fails every
/// project, with the reason under each heading.
pub async fn fetch(paths: &Paths, config: &Config, providers: &Providers<HttpTransport>) -> Vec<Project> {
    if config.accounts.is_empty() {
        return vec![];
    }
    let credentials = config.accounts.all_credentials();
    let tokens = match Keyring::open(paths).await {
        Ok(keyring) => keyring.tokens(credentials.clone()).await,
        Err(error) => Err(error),
    };
    let fetches = match tokens {
        Ok(tokens) => providers.fleet(tokens).await,
        Err(error) => credentials
            .into_iter()
            .map(|c| KeyFetch { key: c.key, result: Err(FetchFailure::new(0, format!("{error:#}"))) })
            .collect(),
    };
    fleet::dedup_storage(fleet::merge(&fetches, &config.accounts))
}

pub fn demo_projects() -> Vec<Project> {
    demo::projects()
}

/// The ssh half of the state: syncs when it is on and safe, and carries the
/// lines the user puts in `~/.ssh/config` so a frontend can show them.
pub fn ssh_state(paths: &Paths, config: &Config, demo: bool, projects: &[Project], sync: bool) -> SshState {
    let folder = paths.ssh_folder();
    let settings =
        SshSettings { enabled: config.ssh.enabled, user: &config.ssh.user, identity_file: &config.ssh.identity_file };
    let status = if sync {
        sync_ssh(&settings, &folder, demo, !config.accounts.is_empty(), projects, now())
    } else if config.ssh.enabled {
        SshStatus::Waiting
    } else {
        SshStatus::Off
    };
    SshState {
        status,
        folder: folder.display().to_string(),
        include: ssh::include_directive(&folder, paths.home()),
        append_command: ssh::append_command(&folder, paths.home()),
        included: std::fs::read_to_string(paths.home().join(".ssh/config"))
            .is_ok_and(|config| ssh::includes(&config, &folder, paths.home())),
    }
}

pub fn state(config: &Config, demo: bool, projects: Vec<Project>, ssh: SshState) -> State {
    let mut state = State::new(VERSION, projects, ssh);
    state.refresh_interval = config.interval();
    state.demo = demo;
    state
}
