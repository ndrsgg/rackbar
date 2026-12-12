//! Pooling what every credential returned back under its label.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::accounts::{Account, Accounts, ProviderKind, ssh_alias};
use crate::model::{KeyFetch, Project};
use crate::ssh::SshHost;

/// Answers come per credential; a label may own several. They are pooled
/// back under it here: servers and storage merged, duplicates dropped, and
/// one failing credential marked against its label without hiding what the
/// others returned. Labels keep the order of `accounts`.
pub fn merge(fetches: &[KeyFetch], accounts: &[Account]) -> Vec<Project> {
    let mut order: Vec<String> = vec![];
    let mut by_label: HashMap<String, Project> = HashMap::new();
    let mut seen_servers: HashMap<String, HashSet<(ProviderKind, String)>> = HashMap::new();
    let mut seen_storage: HashMap<String, HashSet<(ProviderKind, String)>> = HashMap::new();

    for fetch in fetches {
        let label = accounts.label_for_key(&fetch.key);
        let project = by_label.entry(label.clone()).or_insert_with(|| {
            order.push(label.clone());
            Project::new(&label)
        });
        match &fetch.result {
            Err(failure) => {
                project.status = failure.status;
                project.error = Some(match project.error.take() {
                    Some(earlier) if earlier.split(" · ").any(|message| message == failure.message) => earlier,
                    Some(earlier) => format!("{earlier} · {}", failure.message),
                    None => failure.message.clone(),
                });
            }
            Ok(data) => {
                let seen = seen_servers.entry(label.clone()).or_default();
                for server in &data.servers {
                    if seen.insert((server.provider, server.id.clone())) {
                        project.servers.push(server.clone());
                    }
                }
                let seen = seen_storage.entry(label.clone()).or_default();
                for storage in &data.storage {
                    if seen.insert((storage.provider, storage.id.clone())) {
                        project.storage.push(storage.clone());
                    }
                }
                if project.storage_error.is_none() {
                    project.storage_error = data.storage_error.clone();
                }
            }
        }
    }

    let rank: HashMap<&str, usize> =
        accounts.iter().enumerate().rev().map(|(index, account)| (account.label.as_str(), index)).collect();
    let mut labels: Vec<(usize, String)> = order.into_iter().enumerate().collect();
    labels.sort_by_key(|(seen_at, label)| (rank.get(label.as_str()).copied().unwrap_or(usize::MAX), *seen_at));
    labels
        .into_iter()
        .map(|(_, label)| {
            let mut project = by_label.remove(&label).expect("every label in order has a project");
            project.servers.sort_by(|a, b| natural_cmp(&a.name, &b.name));
            project.storage.sort_by(|a, b| natural_cmp(&a.name, &b.name));
            project
        })
        .collect()
}

/// A project that failed this round keeps what it showed last round. A read
/// that timed out once was blanking whole groups; the stale list under the
/// error is more use than an empty one, and `can_sync_ssh` still refuses it.
pub fn retaining_previous(next: Vec<Project>, previous: &[Project]) -> Vec<Project> {
    next.into_iter()
        .map(|mut project| {
            if project.is_ok() || !project.servers.is_empty() || !project.storage.is_empty() {
                return project;
            }
            let Some(kept) = previous.iter().find(|p| p.label == project.label) else {
                return project;
            };
            if kept.servers.is_empty() && kept.storage.is_empty() {
                return project;
            }
            project.servers = kept.servers.clone();
            project.storage = kept.storage.clone();
            project.is_stale = true;
            project
        })
        .collect()
}

/// A project that failed to load has no servers, and writing that would
/// delete its hosts over a passing 401 or a dropped network. Only a complete
/// picture is safe to write.
pub fn can_sync_ssh(projects: &[Project]) -> bool {
    !projects.is_empty() && projects.iter().all(Project::is_ok)
}

/// One `Host` per server with a public IPv4, sorted, each alias once.
pub fn ssh_hosts(projects: &[Project]) -> Vec<SshHost> {
    let mut seen = HashSet::new();
    let mut hosts = vec![];
    for project in projects {
        for server in &project.servers {
            let Some(ip) = &server.ipv4 else { continue };
            let alias = ssh_alias(&project.namespace, &server.name);
            if alias.is_empty() || !seen.insert(alias.clone()) {
                continue;
            }
            hosts.push(SshHost::new(alias, ip.clone()));
        }
    }
    hosts.sort_by(|a, b| a.alias.cmp(&b.alias));
    hosts
}

/// Storage reported under several labels stays with the first project that
/// had it rather than being listed twice.
pub fn dedup_storage(projects: Vec<Project>) -> Vec<Project> {
    let mut seen = HashSet::new();
    projects
        .into_iter()
        .map(|mut project| {
            project.storage.retain(|s| seen.insert((s.provider, s.id.clone())));
            project
        })
        .collect()
}

/// The order a person expects: case-insensitive, and runs of digits compared
/// as numbers, so `web-2` comes before `web-10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        digits.push(c);
                        it.next();
                    }
                    digits
                };
                let (x, y) = (take(&mut a), take(&mut b));
                let (tx, ty) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                let ordering = tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty));
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            (Some(x), Some(y)) => {
                let ordering = x.to_lowercase().cmp(y.to_lowercase());
                if ordering != Ordering::Equal {
                    return ordering;
                }
                a.next();
                b.next();
            }
        }
    }
}
