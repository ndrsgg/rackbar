//! The daemon's socket, `$XDG_RUNTIME_DIR/rackbar/rackbar.sock`, mode 600.
//!
//! One line in, one line out: `ping` → `pong`, `refresh` → `ok`. Nothing
//! secret ever crosses it — a new token goes from the command line straight
//! into the keyring, and the daemon is only told to look again.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use crate::paths::Paths;

const TIMEOUT: Duration = Duration::from_secs(3);
/// Longer than any command; a client that sends more is not one of ours.
pub const MAX_LINE: u64 = 256;

pub async fn request(socket: &Path, command: &str) -> Result<String> {
    let exchange = async {
        let mut stream = UnixStream::connect(socket).await?;
        stream.write_all(format!("{command}\n").as_bytes()).await?;
        let mut line = String::new();
        BufReader::new(stream).take(MAX_LINE).read_line(&mut line).await?;
        Ok::<_, std::io::Error>(line.trim().to_string())
    };
    tokio::time::timeout(TIMEOUT, exchange).await.context("the daemon did not answer")?.map_err(Into::into)
}

/// Is a daemon listening for this profile?
pub async fn running(paths: &Paths) -> bool {
    let Ok(socket) = paths.socket() else { return false };
    matches!(request(&socket, "ping").await.as_deref(), Ok("pong"))
}

/// Ask the daemon for a refresh. Errors when none is running.
pub async fn refresh(paths: &Paths) -> Result<()> {
    let socket = paths.socket()?;
    match request(&socket, "refresh").await {
        Ok(answer) if answer == "ok" => Ok(()),
        Ok(answer) => bail!("the daemon answered {answer:?}"),
        Err(_) => bail!("no daemon is running for {}; start it with: systemctl --user start rackbar", paths.name()),
    }
}

/// After a change to the config or the keyring: let a running daemon pick it
/// up now rather than at the next poll. Quiet when there is none.
pub async fn poke(paths: &Paths) {
    let _ = refresh(paths).await;
}
