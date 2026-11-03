//! `~/.config/rackbar/config.json`: the labels and which keyring keys belong
//! to them, and the ssh settings. Never a token — those are in the keyring.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;

use anyhow::{Context, Result};
use rackbar_core::Account;
use serde::{Deserialize, Serialize};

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

pub fn home() -> Result<PathBuf> {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from).context("HOME is not set")
}

fn xdg(variable: &str, fallback: &str) -> Result<PathBuf> {
    match std::env::var_os(variable).map(PathBuf::from) {
        // The spec says a relative path is to be ignored.
        Some(path) if path.is_absolute() => Ok(path),
        _ => Ok(home()?.join(fallback)),
    }
}

pub fn config_dir() -> Result<PathBuf> {
    Ok(xdg("XDG_CONFIG_HOME", ".config")?.join("rackbar"))
}

pub fn path() -> Result<PathBuf> {
    Ok(config_dir()?.join("config.json"))
}

impl Config {
    pub fn load() -> Result<Self> {
        let path = path()?;
        match fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data).with_context(|| format!("cannot read {}", path.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    /// Atomically: a half-written config would lose every label.
    pub fn save(&self) -> Result<()> {
        let dir = config_dir()?;
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .with_context(|| format!("cannot create {}", dir.display()))?;
        let target = path()?;
        let temporary = dir.join(format!(".config.json.{}", std::process::id()));
        let data = serde_json::to_vec_pretty(self)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)
            .with_context(|| format!("cannot write {}", temporary.display()))?;
        file.write_all(&data)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, &target).with_context(|| format!("cannot write {}", target.display()))
    }
}
