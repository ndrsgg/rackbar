//! The ssh config file Rackbar owns, and the one `Include` that pulls it into
//! `~/.ssh/config`.
//!
//! Rackbar never touches `~/.ssh/config` or a key. The file it writes is read
//! by ssh, though, and a stray newline in a server name would smuggle in a
//! `ProxyCommand` — so nothing is written unless every field passes, and a
//! bad one refuses the whole job rather than silently dropping a host.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::accounts::is_alias_char;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SshHost {
    pub alias: String,
    pub host_name: String,
}

impl SshHost {
    pub fn new(alias: impl Into<String>, host_name: impl Into<String>) -> Self {
        Self { alias: alias.into(), host_name: host_name.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SshConfigError {
    #[error("Refusing to write {0:?} as an ssh Host.")]
    InvalidAlias(String),
    #[error("Refusing to write {address:?} as the HostName for {alias}.")]
    InvalidAddress { alias: String, address: String },
    #[error("The ssh user {0:?} has whitespace or control characters in it.")]
    InvalidUser(String),
    #[error("The identity file {0:?} has whitespace or control characters in it.")]
    InvalidIdentityFile(String),
    #[error("The existing ssh config file is larger than Rackbar would ever write.")]
    ExistingFileTooLarge,
    #[error("Could not write the ssh config: {0}")]
    WriteFailed(String),
}

pub const FILE_NAME: &str = "config";

pub fn render(hosts: &[SshHost], user: &str, identity_file: &str) -> Result<String, SshConfigError> {
    if !is_plain_value(user) {
        return Err(SshConfigError::InvalidUser(user.into()));
    }
    if !is_plain_value(identity_file) {
        return Err(SshConfigError::InvalidIdentityFile(identity_file.into()));
    }
    for host in hosts {
        if !is_valid_alias(&host.alias) {
            return Err(SshConfigError::InvalidAlias(host.alias.clone()));
        }
        if !is_ip_address(&host.host_name) {
            return Err(SshConfigError::InvalidAddress { alias: host.alias.clone(), address: host.host_name.clone() });
        }
    }

    // Sorted and free of timestamps, so an unchanged fleet renders to the
    // same bytes and the file is not rewritten every refresh.
    let mut sorted: Vec<&SshHost> = hosts.iter().collect();
    sorted.sort_by(|a, b| a.alias.cmp(&b.alias));
    let mut lines = vec![
        "# Written by Rackbar (https://rackbar.app) for your cloud servers.".to_string(),
        "# Rackbar owns this file and rewrites it on every sync; edits here are lost.".to_string(),
        "# Put your own settings in ~/.ssh/config, above the line that includes this.".to_string(),
    ];
    for host in sorted {
        lines.push(String::new());
        lines.push(format!("Host {}", host.alias));
        lines.push(format!("    HostName {}", host.host_name));
        if !user.is_empty() {
            lines.push(format!("    User {user}"));
        }
        if !identity_file.is_empty() {
            lines.push(format!("    IdentityFile {identity_file}"));
        }
    }
    Ok(lines.join("\n") + "\n")
}

/// The lines that go at the end of `~/.ssh/config`. At the end, so the user's
/// own `Host` blocks above win: ssh takes the first value it finds. `Match
/// all` ends whatever `Host` block came last, or the `Include` would only
/// apply inside it.
pub fn include_directive(folder: &Path, home: &Path) -> String {
    format!("Match all\nInclude {}", include_path(folder, home))
}

/// A command that appends the directive, for pasting into a terminal. It
/// starts with a newline, because a config that does not end in one would
/// otherwise glue `Match all` onto its last line.
pub fn append_command(folder: &Path, home: &Path) -> String {
    let format = format!("\\n{}\\n", include_directive(folder, home).replace('%', "%%").replace('\n', "\\n"));
    let quoted = format!("'{}'", format.replace('\'', "'\\''"));
    format!("printf {quoted} >> ~/.ssh/config")
}

/// The `Include` argument: relative inside `~/.ssh`, where ssh resolves it
/// from, `~/…` elsewhere in the home folder, absolute otherwise.
pub fn include_path(folder: &Path, home: &Path) -> String {
    let file = folder.join(FILE_NAME);
    let path = if let Ok(inside) = file.strip_prefix(home.join(".ssh")) {
        inside.display().to_string()
    } else if let Ok(inside) = file.strip_prefix(home) {
        format!("~/{}", inside.display())
    } else {
        file.display().to_string()
    };
    if path.contains(' ') { format!("\"{path}\"") } else { path }
}

/// `[A-Za-z0-9][A-Za-z0-9._/-]*`
fn is_valid_alias(alias: &str) -> bool {
    match alias.chars().next() {
        None | Some('.' | '_' | '/' | '-') => false,
        Some(_) => alias.chars().all(is_alias_char),
    }
}

/// Empty, or one word without anything ssh would read as a break.
fn is_plain_value(value: &str) -> bool {
    value.chars().all(|c| !c.is_whitespace() && !c.is_control() && c != '"')
}

fn is_ip_address(value: &str) -> bool {
    value.parse::<Ipv4Addr>().is_ok() || value.parse::<Ipv6Addr>().is_ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    Written,
    Unchanged,
}

/// Writes `config` into Rackbar's own folder: atomically, mode 600, and not
/// at all when nothing changed.
#[derive(Debug, Clone)]
pub struct SshConfigWriter {
    pub folder: PathBuf,
}

impl SshConfigWriter {
    /// Far beyond any fleet; a larger file is not one Rackbar wrote.
    pub const MAX_EXISTING: usize = 1024 * 1024;

    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    pub fn file_path(&self) -> PathBuf {
        self.folder.join(FILE_NAME)
    }

    pub fn write(&self, contents: &str) -> Result<WriteOutcome, SshConfigError> {
        if self.read_existing()?.as_deref() == Some(contents.as_bytes()) {
            return Ok(WriteOutcome::Unchanged);
        }
        // A temporary file beside the target and a rename over it: a crash
        // leaves the old file or the new one, never half of either.
        let temporary = self.folder.join(format!(".config.rackbar-{}", unique_suffix()));
        let fail = |error: std::io::Error| SshConfigError::WriteFailed(error.to_string());
        let mut file =
            OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temporary).map_err(|error| {
                SshConfigError::WriteFailed(format!("cannot create a file in {}: {error}", self.folder.display()))
            })?;
        let written = file.write_all(contents.as_bytes()).and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = written.and_then(|()| fs::rename(&temporary, self.file_path())) {
            let _ = fs::remove_file(&temporary);
            return Err(fail(error));
        }
        Ok(WriteOutcome::Written)
    }

    fn read_existing(&self) -> Result<Option<Vec<u8>>, SshConfigError> {
        let file = match File::open(self.file_path()) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            // Unreadable is treated as different; the rename replaces it.
            Err(_) => return Ok(None),
        };
        let mut data = Vec::new();
        file.take(Self::MAX_EXISTING as u64 + 1)
            .read_to_end(&mut data)
            .map_err(|error| SshConfigError::WriteFailed(error.to_string()))?;
        if data.len() > Self::MAX_EXISTING {
            return Err(SshConfigError::ExistingFileTooLarge);
        }
        Ok(Some(data))
    }
}

fn unique_suffix() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{}-{nanos:x}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed))
}

// MARK: - The include in the user's own config
//
// Only on request (`rackbar ssh install`), and only ever these lines: the
// rest of `~/.ssh/config` is passed through byte for byte.

/// The comment above the lines Rackbar adds, so they can be found and taken
/// out again.
pub const INCLUDE_MARKER: &str = "# Added by Rackbar: the hosts it generates. Remove with `rackbar ssh uninstall`.";

/// Every way the user's config might already name Rackbar's file: as written
/// by `include_directive`, with `~`, `${HOME}`, `%d` or the full path.
fn include_spellings(folder: &Path, home: &Path) -> Vec<String> {
    let file = folder.join(FILE_NAME);
    let mut spellings = vec![file.display().to_string()];
    if let Ok(inside) = file.strip_prefix(home) {
        let inside = inside.display();
        spellings.extend([format!("~/{inside}"), format!("${{HOME}}/{inside}"), format!("%d/{inside}")]);
    }
    if let Ok(inside) = file.strip_prefix(home.join(".ssh")) {
        spellings.push(inside.display().to_string());
    }
    spellings
}

/// Does this config already include Rackbar's file, anywhere?
pub fn includes(config: &str, folder: &Path, home: &Path) -> bool {
    let spellings = include_spellings(folder, home);
    config.lines().any(|line| {
        let mut words = line.split_whitespace();
        let is_include = words.next().is_some_and(|word| word.eq_ignore_ascii_case("include"));
        is_include && words.any(|word| spellings.iter().any(|s| s == word.trim_matches('"')))
    })
}

/// The config with Rackbar's lines appended, or `None` when it already
/// includes the file. Appended, because ssh takes the first value it finds:
/// everything the user wrote above keeps winning.
pub fn with_include(config: &str, folder: &Path, home: &Path) -> Option<String> {
    if includes(config, folder, home) {
        return None;
    }
    let mut next = config.to_string();
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    if !next.is_empty() {
        next.push('\n');
    }
    next.push_str(INCLUDE_MARKER);
    next.push('\n');
    next.push_str(&include_directive(folder, home));
    next.push('\n');
    Some(next)
}

/// The config without the lines `with_include` added, or `None` when they
/// are not there. An `Include` the user wrote by hand is theirs and stays.
pub fn without_include(config: &str, folder: &Path, home: &Path) -> Option<String> {
    let block = format!("{INCLUDE_MARKER}\n{}\n", include_directive(folder, home));
    let start = config.find(&block)?;
    let mut before = config[..start].to_string();
    let after = &config[start + block.len()..];
    // The blank line `with_include` put before the block goes with it.
    if before.ends_with("\n\n") {
        before.pop();
    }
    Some(before + after)
}
