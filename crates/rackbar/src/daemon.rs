//! `rackbar daemon`: the one process that talks to the providers.
//!
//! However many bars, monitors or terminals look at the fleet, the APIs are
//! asked once per interval. Each round is written to `state.json` in the
//! runtime folder, which the frontends watch; the socket beside it only takes
//! "look again now".

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use rackbar_core::Providers;
use rackbar_core::state::{SshStatus, State};
use rackbar_core::{Project, fleet};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::Notify;

use crate::config::{Config, write_atomic};
use crate::engine;
use crate::ipc;
use crate::paths::Paths;

pub async fn run(paths: Paths, demo: bool) -> Result<()> {
    let socket = paths.socket()?;
    let state_file = paths.state_file()?;
    let listener = bind(&paths, &socket).await?;
    let wake = Arc::new(Notify::new());
    tokio::spawn(serve(listener, wake.clone()));

    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let outcome = tokio::select! {
        result = rounds(&paths, &state_file, demo, wake) => result,
        _ = terminate.recv() => Ok(()),
        _ = interrupt.recv() => Ok(()),
    };

    // A state file without a daemon behind it would show a fleet that is no
    // longer watched; the frontends read its absence as "not running".
    let _ = fs::remove_file(&socket);
    let _ = fs::remove_file(&state_file);
    eprintln!("rackbar: stopped");
    outcome
}

/// One daemon per profile: a socket that answers belongs to a live one; one
/// that does not is left over from a crash and replaced.
async fn bind(paths: &Paths, socket: &Path) -> Result<UnixListener> {
    let dir = paths.runtime_dir()?;
    fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    if ipc::running(paths).await {
        bail!("a daemon is already running for {}", paths.name());
    }
    match fs::remove_file(socket) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let listener = UnixListener::bind(socket).with_context(|| format!("cannot listen on {}", socket.display()))?;
    fs::set_permissions(socket, fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

async fn serve(listener: UnixListener, wake: Arc<Notify>) {
    loop {
        let Ok((stream, _)) = listener.accept().await else { continue };
        tokio::spawn(answer(stream, wake.clone()));
    }
}

async fn answer(stream: UnixStream, wake: Arc<Notify>) {
    let (read, mut write) = stream.into_split();
    let mut line = String::new();
    let mut reader = BufReader::new(read).take(ipc::MAX_LINE);
    let read = reader.read_line(&mut line);
    if !matches!(tokio::time::timeout(Duration::from_secs(2), read).await, Ok(Ok(_))) {
        return;
    }
    let reply = match line.trim() {
        "ping" => "pong",
        "refresh" => {
            wake.notify_one();
            "ok"
        }
        _ => "error unknown command",
    };
    let _ = write.write_all(format!("{reply}\n").as_bytes()).await;
}

async fn rounds(paths: &Paths, state_file: &Path, demo: bool, wake: Arc<Notify>) -> Result<()> {
    let providers = Providers::new()?;
    let mut config = Config::default();
    let mut projects: Vec<Project> = vec![];
    let mut keyring_error = None;
    let mut updated_at = 0;
    let mut last_summary = String::new();
    eprintln!("rackbar {} watching {} (state in {})", engine::VERSION, paths.name(), state_file.display());

    loop {
        // Read every round, so a label added from the command line or the
        // plugin counts at the next refresh. A broken file keeps the last
        // good settings rather than dropping every label.
        match Config::load(paths) {
            Ok(fresh) => config = fresh,
            Err(error) => eprintln!("rackbar: {error:#}; keeping the previous settings"),
        }

        let ssh = engine::ssh_state(paths, &config, demo, &projects, false);
        let mut busy = engine::state(&config, demo, projects.clone(), ssh, keyring_error.clone());
        busy.refreshing = true;
        busy.updated_at = updated_at;
        publish(state_file, &busy);

        if demo {
            projects = engine::demo_projects();
        } else {
            let fetched = engine::fetch(paths, &config, &providers).await;
            projects = fleet::retaining_previous(fetched.projects, &projects);
            keyring_error = fetched.keyring_error;
        }
        updated_at = engine::now();
        let ssh = engine::ssh_state(paths, &config, demo, &projects, true);
        let mut state = engine::state(&config, demo, projects.clone(), ssh, keyring_error.clone());
        state.updated_at = updated_at;
        publish(state_file, &state);

        // One line per change, not per round: the journal stays readable.
        let summary = summarise(&state);
        if summary != last_summary {
            eprintln!("rackbar: {summary}");
            last_summary = summary;
        }

        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(config.interval())) => {}
            _ = wake.notified() => {}
        }
    }
}

fn publish(state_file: &Path, state: &State) {
    let written =
        serde_json::to_vec(state).map_err(anyhow::Error::from).and_then(|data| write_atomic(state_file, &data));
    if let Err(error) = written {
        eprintln!("rackbar: cannot write the state: {error:#}");
    }
}

fn summarise(state: &State) -> String {
    let servers: usize = state.projects.iter().map(|p| p.servers.len()).sum();
    let failed: Vec<String> =
        state.projects.iter().filter_map(|p| p.error.as_ref().map(|e| format!("{}: {e}", p.label))).collect();
    let ssh = match &state.ssh.status {
        SshStatus::Off => "ssh sync off".to_string(),
        SshStatus::Demo => "ssh sync paused in demo mode".to_string(),
        SshStatus::Waiting => "ssh waiting".to_string(),
        SshStatus::Incomplete { labels } => format!("ssh not written, {} failed", labels.join(", ")),
        SshStatus::Synced { hosts, .. } => format!("ssh config has {hosts} hosts"),
        SshStatus::Failed { message } => format!("ssh failed: {message}"),
    };
    let mut line = format!("{servers} servers in {} labels, {ssh}", state.projects.len());
    if let Some(error) = &state.keyring_error {
        line += &format!("; keyring: {error}");
    }
    if !failed.is_empty() {
        line += &format!("; failed: {}", failed.join("; "));
    }
    line
}
