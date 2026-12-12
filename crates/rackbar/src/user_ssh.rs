//! `rackbar ssh install` and `uninstall`: the one time Rackbar writes to the
//! user's own `~/.ssh/config`, and only because they asked.
//!
//! It adds three lines at the end (a comment, `Match all`, `Include`) and
//! takes out exactly those again. Everything else in the file is passed
//! through byte for byte. A symlinked config — a dotfiles manager's — is
//! written where it points, and the first change keeps a backup beside it.

use std::fs::{self, Permissions};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rackbar_core::ssh;

use crate::config::write_atomic;
use crate::paths::Paths;

/// Far beyond any hand-written config; a larger file is not one to edit.
const MAX_CONFIG: u64 = 1024 * 1024;

pub enum Change {
    Done,
    AlreadyThere,
}

pub fn config_path(paths: &Paths) -> PathBuf {
    paths.home().join(".ssh").join("config")
}

pub fn install(paths: &Paths) -> Result<(Change, PathBuf)> {
    let (target, current) = read(paths)?;
    match ssh::with_include(&current, &paths.ssh_folder(), paths.home()) {
        None => Ok((Change::AlreadyThere, target)),
        Some(next) => {
            write(&target, &current, &next)?;
            Ok((Change::Done, target))
        }
    }
}

pub fn uninstall(paths: &Paths) -> Result<(Change, PathBuf)> {
    let (target, current) = read(paths)?;
    match ssh::without_include(&current, &paths.ssh_folder(), paths.home()) {
        None => Ok((Change::AlreadyThere, target)),
        Some(next) => {
            write(&target, &current, &next)?;
            Ok((Change::Done, target))
        }
    }
}

/// The file to edit — through a symlink — and what it holds now.
fn read(paths: &Paths) -> Result<(PathBuf, String)> {
    let path = config_path(paths);
    let target = match fs::canonicalize(&path) {
        Ok(target) => target,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            if fs::symlink_metadata(&path).is_ok() {
                bail!("{} is a link to a file that does not exist", path.display());
            }
            path
        }
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", path.display())),
    };
    let mut text = String::new();
    match fs::File::open(&target) {
        Ok(file) => {
            file.take(MAX_CONFIG + 1)
                .read_to_string(&mut text)
                .with_context(|| format!("{} is not a text file Rackbar can edit", target.display()))?;
            if text.len() as u64 > MAX_CONFIG {
                bail!("{} is larger than Rackbar would edit", target.display());
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", target.display())),
    }
    Ok((target, text))
}

fn write(target: &Path, current: &str, next: &str) -> Result<()> {
    let mode = fs::metadata(target).map(|m| m.permissions().mode() & 0o777).unwrap_or(0o600);
    if !current.is_empty() {
        let backup = target.with_file_name(format!(
            "{}.before-rackbar",
            target.file_name().and_then(|n| n.to_str()).unwrap_or("config")
        ));
        if !backup.exists() {
            write_atomic(&backup, current.as_bytes())?;
        }
    }
    write_atomic(target, next.as_bytes())?;
    // ssh refuses a config others can write; keep whatever the user had.
    fs::set_permissions(target, Permissions::from_mode(mode & !0o022))?;
    Ok(())
}
