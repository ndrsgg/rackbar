//! `rackbar`: every server at every provider, in the terminal and — through
//! the same engine — in the bar.

mod config;
mod daemon;
mod engine;
mod ipc;
mod keyring;
mod paths;
mod user_ssh;

use std::io::{IsTerminal, Read};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use rackbar_core::state::State;
use rackbar_core::{Accounts, Credential, Project, Providers, Tone, fleet, ssh, ssh_alias};

use crate::config::Config;
use crate::keyring::Keyring;
use crate::paths::Paths;

#[derive(Parser)]
#[command(
    name = "rackbar",
    version = engine::VERSION,
    about = "Every server at every provider, one command away. Read-only by design."
)]
struct Cli {
    /// Keep config, keyring entries, state and ssh folder apart, e.g. `dev`.
    /// Also RACKBAR_PROFILE.
    #[arg(long, global = true)]
    profile: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List every server and storage box, grouped by label. Reads what the
    /// daemon last saw when one is running, asks the providers otherwise.
    List {
        /// Only what matches: a name, an address, a label like env=prod.
        query: Option<String>,
        /// The state as JSON, as the bar plugins read it.
        #[arg(long)]
        json: bool,
        /// An invented fleet instead of the real one.
        #[arg(long)]
        demo: bool,
        /// Ask the providers even when a daemon is running.
        #[arg(long)]
        direct: bool,
    },
    /// What the daemon last saw, in one line.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Ask the running daemon to refresh now.
    Refresh,
    /// Poll the providers, keep the state for the bar, sync the ssh config.
    Daemon {
        /// Serve the invented fleet: for working on a frontend without a token.
        #[arg(long)]
        demo: bool,
    },
    /// Labels and the tokens filed under them.
    #[command(subcommand)]
    Account(AccountCommand),
    /// Settings: refresh-interval, ssh.enabled, ssh.user, ssh.identity-file.
    #[command(subcommand)]
    Config(ConfigCommand),
    /// The ssh config Rackbar writes.
    #[command(subcommand)]
    Ssh(SshCommand),
}

#[derive(Subcommand)]
enum AccountCommand {
    /// Add a read-only token under a label. The token is read from stdin,
    /// never from the command line.
    Add {
        #[arg(long)]
        label: String,
        #[arg(long, default_value = "hetzner")]
        provider: String,
    },
    /// The labels and how many tokens each has.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Remove a label and every token under it from the keyring.
    Remove { label: String },
}

#[derive(Subcommand)]
enum ConfigCommand {
    Show {
        #[arg(long)]
        json: bool,
    },
    Set {
        key: String,
        value: String,
    },
}

#[derive(Subcommand)]
enum SshCommand {
    /// The file as the next sync would write it.
    Preview {
        #[arg(long)]
        demo: bool,
    },
    /// Turn the sync on and add the Include to the end of ~/.ssh/config, once.
    /// Nothing else in that file is touched; a backup is kept beside it.
    Install,
    /// Take the Include out again, turn the sync off, delete Rackbar's file.
    Uninstall,
    /// The lines for ~/.ssh/config, to add them by hand instead.
    Include,
}

#[tokio::main]
async fn main() {
    // `rackbar list | head` should end quietly, like any Unix tool, rather
    // than panic on the closed pipe.
    // SAFETY: called before any other thread could be writing.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    let result = match Paths::from_env(cli.profile.clone()) {
        Ok(paths) => run(cli.command, paths).await,
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        eprintln!("rackbar: {error:#}");
        std::process::exit(1);
    }
}

async fn run(command: Command, paths: Paths) -> Result<()> {
    match command {
        Command::List { query, json, demo, direct } => {
            let state = current_state(&paths, demo, direct).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&state)?);
            } else {
                print_projects(&state.projects, query.as_deref().unwrap_or(""));
            }
        }
        Command::Status { json } => {
            let state_file = paths.state_file()?;
            let Ok(data) = std::fs::read(&state_file) else {
                bail!("no daemon is running for {}; start it with: systemctl --user start rackbar", paths.name());
            };
            if json {
                println!("{}", String::from_utf8_lossy(&data));
            } else {
                let state: serde_json::Value = serde_json::from_slice(&data)?;
                println!("{}", status_line(&state));
            }
        }
        Command::Refresh => ipc::refresh(&paths).await?,
        Command::Daemon { demo } => daemon::run(paths, demo).await?,
        Command::Account(AccountCommand::Add { label, provider }) => add_account(&paths, &label, &provider).await?,
        Command::Account(AccountCommand::List { json }) => {
            let config = Config::load(&paths)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&config.accounts)?);
            } else if config.accounts.is_empty() {
                println!("No labels yet. Add one with: rackbar account add --label <name>");
            } else {
                for account in &config.accounts {
                    let providers: Vec<&str> = account.credentials.iter().map(|c| c.provider.id()).collect();
                    println!("{}  ({})  ssh {}/…", account.label, providers.join(", "), account.namespace());
                }
            }
        }
        Command::Account(AccountCommand::Remove { label }) => {
            let mut config = Config::load(&paths)?;
            let Some(account) = config.accounts.account_labelled(&label).cloned() else {
                bail!("no label {label:?}");
            };
            let keyring = Keyring::open(&paths).await?;
            for credential in &account.credentials {
                keyring.remove(&credential.key).await?;
            }
            config.accounts = config.accounts.removing(&account.label);
            config.save(&paths)?;
            ipc::poke(&paths).await;
            println!("Removed {} and {} token(s).", account.label, account.credentials.len());
        }
        Command::Config(ConfigCommand::Show { json }) => {
            let config = Config::load(&paths)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&config)?);
            } else {
                println!("profile            {}", paths.profile.as_deref().unwrap_or("(default)"));
                println!("config file        {}", paths.config_file().display());
                println!("refresh-interval   {}", config.refresh_interval);
                println!("ssh.enabled        {}", config.ssh.enabled);
                println!("ssh.user           {}", config.ssh.user);
                println!("ssh.identity-file  {}", config.ssh.identity_file);
                println!("ssh folder         {}", paths.ssh_folder().display());
            }
        }
        Command::Config(ConfigCommand::Set { key, value }) => {
            let mut config = Config::load(&paths)?;
            config.set(&key, &value)?;
            config.save(&paths)?;
            ipc::poke(&paths).await;
            let included = std::fs::read_to_string(user_ssh::config_path(&paths))
                .is_ok_and(|text| ssh::includes(&text, &paths.ssh_folder(), paths.home()));
            if key == "ssh.enabled" && config.ssh.enabled && !included {
                println!("The hosts are written to {}.", paths.ssh_folder().join(ssh::FILE_NAME).display());
                println!("For ssh to read them: rackbar ssh install (or rackbar ssh include, to add it by hand).");
            }
        }
        Command::Ssh(SshCommand::Install) => {
            let mut config = Config::load(&paths)?;
            if !config.ssh.enabled {
                config.ssh.enabled = true;
                config.save(&paths)?;
            }
            let (change, file) = user_ssh::install(&paths)?;
            ipc::poke(&paths).await;
            match change {
                user_ssh::Change::Done => println!(
                    "Added to the end of {}:\n\n{}\n\nYour own settings above it keep winning. \
                     Undo with: rackbar ssh uninstall",
                    file.display(),
                    ssh::include_directive(&paths.ssh_folder(), paths.home())
                ),
                user_ssh::Change::AlreadyThere => println!("{} already includes Rackbar's hosts.", file.display()),
            }
            if !ipc::running(&paths).await {
                println!("The hosts are written by the daemon: systemctl --user enable --now {}", paths.name());
            }
        }
        Command::Ssh(SshCommand::Uninstall) => {
            let (change, file) = user_ssh::uninstall(&paths)?;
            let mut config = Config::load(&paths)?;
            config.ssh.enabled = false;
            config.save(&paths)?;
            let generated = paths.ssh_folder().join(ssh::FILE_NAME);
            let _ = std::fs::remove_file(&generated);
            let _ = std::fs::remove_dir(paths.ssh_folder());
            ipc::poke(&paths).await;
            match change {
                user_ssh::Change::Done => println!("Removed Rackbar's lines from {}.", file.display()),
                user_ssh::Change::AlreadyThere => {
                    println!("{} has no lines Rackbar added; an Include you wrote yourself stays.", file.display())
                }
            }
            println!("The ssh sync is off and {} is gone.", generated.display());
        }
        Command::Ssh(SshCommand::Preview { demo }) => {
            let config = Config::load(&paths)?;
            let state = current_state(&paths, demo, false).await?;
            if !demo && !config.accounts.is_empty() && !fleet::can_sync_ssh(&state.projects) {
                eprintln!("rackbar: some projects failed to load; a sync would not write this.");
            }
            print!("{}", ssh::render(&fleet::ssh_hosts(&state.projects), &config.ssh.user, &config.ssh.identity_file)?);
        }
        Command::Ssh(SshCommand::Include) => {
            let folder = paths.ssh_folder();
            println!("Add these two lines at the end of ~/.ssh/config:\n");
            println!("{}\n", ssh::include_directive(&folder, paths.home()));
            println!("Or run:\n\n{}", ssh::append_command(&folder, paths.home()));
        }
    }
    Ok(())
}

/// The daemon's view when it is running, a fresh fetch otherwise. A fetch
/// from here never writes the ssh config: that is the daemon's job.
async fn current_state(paths: &Paths, demo: bool, direct: bool) -> Result<State> {
    let config = Config::load(paths)?;
    if !demo && !direct && ipc::running(paths).await {
        if let Ok(data) = std::fs::read(paths.state_file()?) {
            if let Ok(state) = serde_json::from_slice::<StateFile>(&data) {
                let ssh = engine::ssh_state(paths, &config, false, &state.projects, false);
                let mut fresh = engine::state(&config, false, state.projects, ssh, state.keyring_error);
                fresh.updated_at = state.updated_at;
                return Ok(fresh);
            }
        }
    }
    let fetched = if demo {
        engine::Fetched { projects: engine::demo_projects(), keyring_error: None }
    } else {
        engine::fetch(paths, &config, &Providers::new()?).await
    };
    let ssh = engine::ssh_state(paths, &config, demo, &fetched.projects, false);
    let mut state = engine::state(&config, demo, fetched.projects, ssh, fetched.keyring_error);
    state.updated_at = engine::now();
    Ok(state)
}

/// The part of the daemon's state file the command line reads back.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StateFile {
    updated_at: u64,
    projects: Vec<Project>,
    #[serde(default)]
    keyring_error: Option<String>,
}

async fn add_account(paths: &Paths, label: &str, provider: &str) -> Result<()> {
    let provider = keyring::provider_from_arg(provider)?;
    let label = label.trim();
    if label.is_empty() {
        bail!("give the project a label");
    }
    let token = read_token(provider.display_name())?;
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        bail!("that does not look like a token: it is empty or has spaces in it");
    }
    let mut config = Config::load(paths)?;
    let key = config.accounts.next_key(label).context("that label has as many tokens as Rackbar will keep")?;

    // Proven against the API before it is kept.
    let data = Providers::new()?
        .project(provider, &token)
        .await
        .map_err(|failure| anyhow::anyhow!("{} refused the token: {}", provider.display_name(), failure.message))?;

    let credential = Credential::new(key, provider);
    Keyring::open(paths).await?.store(&credential, label, &token).await?;
    config.accounts = config.accounts.adding(credential, label);
    config.save(paths)?;
    ipc::poke(paths).await;
    println!("Added {label}: {} server(s), {} storage box(es).", data.servers.len(), data.storage.len());
    Ok(())
}

/// From a prompt without echo at a terminal, from stdin otherwise — so a
/// frontend can pipe it in and it never shows up in `ps`.
fn read_token(provider: &str) -> Result<String> {
    if std::io::stdin().is_terminal() {
        Ok(rpassword::prompt_password(format!("{provider} API token (read-only): "))?.trim().to_string())
    } else {
        let mut token = String::new();
        std::io::stdin().take(4096).read_to_string(&mut token)?;
        Ok(token.trim().to_string())
    }
}

fn status_line(state: &serde_json::Value) -> String {
    let projects = state["projects"].as_array().cloned().unwrap_or_default();
    let servers: usize = projects.iter().map(|p| p["servers"].as_array().map_or(0, Vec::len)).sum();
    let failed = projects.iter().filter(|p| !p["error"].is_null()).count();
    let age = engine::now().saturating_sub(state["updatedAt"].as_u64().unwrap_or(0));
    let mut line = format!("{servers} servers in {} labels", projects.len());
    if failed > 0 {
        line += &format!(", {failed} failed");
    }
    if state["updatedAt"].as_u64().unwrap_or(0) == 0 {
        line += ", first refresh running";
    } else {
        line += &format!(", refreshed {}", ago(age));
    }
    let ssh = &state["ssh"]["status"];
    line += &match ssh["state"].as_str() {
        Some("synced") => format!(", ssh config has {} hosts", ssh["hosts"]),
        Some("incomplete") => ", ssh config not written (a project failed)".into(),
        Some("failed") => format!(", ssh failed: {}", ssh["message"].as_str().unwrap_or("")),
        _ => String::new(),
    };
    if let Some(error) = state["keyringError"].as_str() {
        line += &format!("; keyring: {error}");
    }
    if state["demo"].as_bool() == Some(true) {
        line += " (demo)";
    }
    line
}

fn ago(seconds: u64) -> String {
    match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        _ => format!("{} h ago", seconds / 3600),
    }
}

fn print_projects(projects: &[Project], query: &str) {
    let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let paint = |code: &str, text: &str| if color { format!("\x1b[{code}m{text}\x1b[0m") } else { text.into() };
    let glyph = |tone: Tone| match tone {
        Tone::Live => paint("32", "●"),
        Tone::Off => paint("2", "○"),
        Tone::Busy => paint("33", "◐"),
        Tone::Bad => paint("31", "✕"),
    };
    if projects.is_empty() {
        println!("No labels yet. Add one with: rackbar account add --label <name>");
        return;
    }
    for project in projects {
        let servers: Vec<_> = project.servers.iter().filter(|s| s.matches(query)).collect();
        let storage: Vec<_> = project.storage.iter().filter(|s| s.matches(query)).collect();
        if !query.is_empty() && servers.is_empty() && storage.is_empty() {
            continue;
        }
        println!("{}", paint("1", &project.label));
        if let Some(error) = &project.error {
            let note = if project.is_stale { " — showing the last list" } else { "" };
            println!("  {}", paint("31", &format!("{error}{note}")));
        }
        let width = servers.iter().map(|s| s.name.chars().count()).max().unwrap_or(0);
        for server in servers {
            println!(
                "  {} {:width$}  {:15}  {:8}  {}",
                glyph(server.tone),
                server.name,
                server.ipv4.as_deref().or(server.private_ip()).unwrap_or("—"),
                server.plan,
                paint("2", &ssh_alias(&project.namespace, &server.name)),
            );
        }
        for item in storage {
            println!(
                "  {} {}  {}  {:.0}% full",
                glyph(item.tone),
                item.name,
                item.ssh_target().unwrap_or_default(),
                item.fill() * 100.0
            );
        }
        if let Some(error) = &project.storage_error {
            println!("  {}", paint("2", &format!("Storage: {error}")));
        }
        println!();
    }
}
