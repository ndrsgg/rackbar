//! `~/.config/rackbar/config.json`: the labels and which keyring keys belong
//! to them, and the settings. Never a token — those are in the keyring.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use anyhow::{Context, Result, bail};
use rackbar_core::{Account, ssh};
use serde::{Deserialize, Serialize};

use crate::paths::Paths;

pub const MIN_INTERVAL: u64 = 60;
pub const MAX_INTERVAL: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub version: u32,
    pub accounts: Vec<Account>,
    /// Seconds between polls.
    pub refresh_interval: u64,
    pub ssh: SshSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SshSettings {
    pub enabled: bool,
    pub user: String,
    pub identity_file: String,
}

impl Default for Config {
    fn default() -> Self {
        Self { version: 1, accounts: vec![], refresh_interval: 300, ssh: SshSettings::default() }
    }
}

impl Default for SshSettings {
    fn default() -> Self {
        Self { enabled: false, user: "root".into(), identity_file: String::new() }
    }
}

impl Config {
    pub fn load(paths: &Paths) -> Result<Self> {
        let path = paths.config_file();
        match fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data).with_context(|| format!("cannot read {}", path.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    /// Atomically: a half-written config would lose every label.
    pub fn save(&self, paths: &Paths) -> Result<()> {
        let mut data = serde_json::to_vec_pretty(self)?;
        data.push(b'\n');
        write_atomic(&paths.config_file(), &data)
    }

    pub fn interval(&self) -> u64 {
        self.refresh_interval.clamp(MIN_INTERVAL, MAX_INTERVAL)
    }

    /// `rackbar config set <key> <value>`, checked before it is kept.
    pub fn set(&mut self, key: &str, value: &str) -> Result<()> {
        match key {
            "refresh-interval" => {
                let seconds: u64 = value.parse().context("refresh-interval is a number of seconds")?;
                if !(MIN_INTERVAL..=MAX_INTERVAL).contains(&seconds) {
                    bail!("refresh-interval must be between {MIN_INTERVAL} and {MAX_INTERVAL} seconds");
                }
                self.refresh_interval = seconds;
            }
            "ssh.enabled" => {
                self.ssh.enabled = match value {
                    "true" | "on" | "yes" | "1" => true,
                    "false" | "off" | "no" | "0" => false,
                    _ => bail!("ssh.enabled is true or false"),
                }
            }
            "ssh.user" => {
                ssh::render(&[], value, "")?;
                self.ssh.user = value.into();
            }
            "ssh.identity-file" => {
                ssh::render(&[], "", value)?;
                self.ssh.identity_file = value.into();
            }
            _ => bail!("unknown setting {key:?}; known: refresh-interval, ssh.enabled, ssh.user, ssh.identity-file"),
        }
        Ok(())
    }
}

/// A temporary file beside the target, mode 600, renamed over it. The folder
/// is created mode 700 when missing.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path.parent().context("a file needs a folder")?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .with_context(|| format!("cannot create {}", dir.display()))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let temporary = dir.join(format!(".{name}.{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)
        .with_context(|| format!("cannot write {}", temporary.display()))?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path).with_context(|| format!("cannot write {}", path.display()))
}
