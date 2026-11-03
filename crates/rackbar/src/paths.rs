//! Where everything lives, per profile.
//!
//! `RACKBAR_PROFILE=dev` gives a build its own config, keyring entries,
//! state, socket and ssh folder, so a development build runs beside an
//! installed one without either touching the other's files — or two daemons
//! writing the same ssh config.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

#[derive(Debug, Clone)]
pub struct Paths {
    pub profile: Option<String>,
    home: PathBuf,
    config_home: PathBuf,
    runtime: Option<PathBuf>,
}

impl Paths {
    /// `--profile` wins over `RACKBAR_PROFILE`.
    pub fn from_env(profile: Option<String>) -> Result<Self> {
        let profile = profile.or_else(|| std::env::var("RACKBAR_PROFILE").ok()).filter(|p| !p.is_empty());
        if let Some(profile) = &profile {
            let valid = profile.len() <= 32
                && profile.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                && profile.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            if !valid {
                bail!("a profile must be lowercase letters, digits and dashes, not {profile:?}");
            }
        }
        let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from).context("HOME is not set")?;
        // The spec says a relative path is to be ignored.
        let absolute = |variable: &str| std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute());
        let config_home = absolute("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let runtime = absolute("XDG_RUNTIME_DIR");
        Ok(Self { profile, home, config_home, runtime })
    }

    /// `rackbar`, or `rackbar-dev` under a profile.
    pub fn name(&self) -> String {
        match &self.profile {
            Some(profile) => format!("rackbar-{profile}"),
            None => "rackbar".into(),
        }
    }

    pub fn home(&self) -> &PathBuf {
        &self.home
    }

    pub fn config_dir(&self) -> PathBuf {
        self.config_home.join(self.name())
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir().join("config.json")
    }

    /// The keyring's `application` attribute.
    pub fn keyring_application(&self) -> String {
        self.name()
    }

    pub fn ssh_folder(&self) -> PathBuf {
        self.home.join(".ssh").join(self.name())
    }

    /// `$XDG_RUNTIME_DIR/rackbar`: gone at logout, private to the user.
    pub fn runtime_dir(&self) -> Result<PathBuf> {
        let runtime = self.runtime.as_ref().context("XDG_RUNTIME_DIR is not set; is this a login session?")?;
        Ok(runtime.join(self.name()))
    }

    pub fn state_file(&self) -> Result<PathBuf> {
        Ok(self.runtime_dir()?.join("state.json"))
    }

    pub fn socket(&self) -> Result<PathBuf> {
        Ok(self.runtime_dir()?.join("rackbar.sock"))
    }
}
