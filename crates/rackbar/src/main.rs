//! `rackbar`: every server at every provider, in the terminal and — through
//! the same engine — in the bar.

mod config;
mod keyring;

use std::io::{IsTerminal, Read};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use rackbar_core::providers::hetzner::demo;
use rackbar_core::state::State;
use rackbar_core::{Accounts, Credential, Project, Providers, Tone, fleet, ssh, ssh_alias};

use crate::config::Config;
use crate::keyring::Keyring;

#[derive(Parser)]
#[command(name = "rackbar", version, about = "Every server at every provider, one command away. Read-only by design.")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List every server and storage box, grouped by label.
    List {
        /// Only what matches: a name, an address, a label like env=prod.
        query: Option<String>,
        /// The state as JSON, as the bar plugins read it.
        #[arg(long)]
        json: bool,
        /// An invented fleet instead of the real one.
        #[arg(long)]
        demo: bool,
    },
    /// Labels and the tokens filed under them.
    #[command(subcommand)]
    Account(AccountCommand),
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
enum SshCommand {
    /// The file as the next sync would write it.
    Preview {
        #[arg(long)]
        demo: bool,
    },
    /// The two lines that go at the end of ~/.ssh/config, and a command to add them.
    Include,
}

#[tokio::main]
async fn main() {
    if let Err(error) = run(Cli::parse()).await {
        eprintln!("rackbar: {error:#}");
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::List { query, json, demo } => {
            let projects = if demo { demo::projects() } else { fetch(&Config::load()?).await? };
            if json {
                println!("{}", serde_json::to_string_pretty(&State::new(projects, now(), demo))?);
            } else {
                print_projects(&projects, query.as_deref().unwrap_or(""));
            }
        }
        Command::Account(AccountCommand::Add { label, provider }) => add_account(&label, &provider).await?,
        Command::Account(AccountCommand::List { json }) => {
            let config = Config::load()?;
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
            let mut config = Config::load()?;
            let Some(account) = config.accounts.account_labelled(&label).cloned() else {
                bail!("no label {label:?}");
            };
            let keyring = Keyring::open().await?;
            for credential in &account.credentials {
                keyring.remove(&credential.key).await?;
            }
            config.accounts = config.accounts.removing(&account.label);
            config.save()?;
            println!("Removed {} and {} token(s).", account.label, account.credentials.len());
        }
        Command::Ssh(SshCommand::Preview { demo }) => {
            let config = Config::load()?;
            let projects = if demo { demo::projects() } else { fetch(&config).await? };
            if !demo && !fleet::can_sync_ssh(&projects) && !config.accounts.is_empty() {
                eprintln!("rackbar: some projects failed to load; a sync would not write this.");
            }
            print!("{}", ssh::render(&fleet::ssh_hosts(&projects), &config.ssh.user, &config.ssh.identity_file)?);
        }
        Command::Ssh(SshCommand::Include) => {
            let home = config::home()?;
            let folder = home.join(".ssh").join("rackbar");
            println!("Add these two lines at the end of ~/.ssh/config:\n");
            println!("{}\n", ssh::include_directive(&folder, &home));
            println!("Or run:\n\n{}", ssh::append_command(&folder, &home));
        }
    }
    Ok(())
}

async fn fetch(config: &Config) -> Result<Vec<Project>> {
    if config.accounts.is_empty() {
        return Ok(vec![]);
    }
    let keyring = Keyring::open().await?;
    let credentials = keyring.tokens(config.accounts.all_credentials()).await?;
    let fetches = Providers::new()?.fleet(credentials).await;
    Ok(fleet::dedup_storage(fleet::merge(&fetches, &config.accounts)))
}

async fn add_account(label: &str, provider: &str) -> Result<()> {
    let provider = keyring::provider_from_arg(provider)?;
    let label = label.trim();
    if label.is_empty() {
        bail!("give the project a label");
    }
    let token = read_token(provider.display_name())?;
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        bail!("that does not look like a token: it is empty or has spaces in it");
    }
    let mut config = Config::load()?;
    let key = config.accounts.next_key(label).context("that label has as many tokens as Rackbar will keep")?;

    // Proven against the API before it is kept.
    let data = Providers::new()?
        .project(provider, &token)
        .await
        .map_err(|failure| anyhow::anyhow!("{} refused the token: {}", provider.display_name(), failure.message))?;

    let credential = Credential::new(key, provider);
    Keyring::open().await?.store(&credential, label, &token).await?;
    config.accounts = config.accounts.adding(credential, label);
    config.save()?;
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

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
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
