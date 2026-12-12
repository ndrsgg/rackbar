//! An invented fleet for previews, screenshots and a first look without a
//! token. Addresses are from the RFC 5737 and RFC 3849 documentation ranges;
//! nothing here exists. The same file as the macOS app's and the Omarchy
//! plugin's, in the shape the Hetzner API sends.

use std::collections::HashMap;

use serde::Deserialize;

use super::api;
use crate::accounts::{Account, Credential, ProviderKind};
use crate::fleet;
use crate::model::{KeyFetch, Project, ProjectData};

const FLEET: &str = include_str!("demo-fleet.json");

pub fn accounts() -> Vec<Account> {
    ["production", "staging"]
        .into_iter()
        .map(|label| Account::new(label, vec![Credential::new(label, ProviderKind::Hetzner)]))
        .collect()
}

pub fn projects() -> Vec<Project> {
    #[derive(Deserialize)]
    struct File {
        projects: HashMap<String, Entry>,
    }
    #[derive(Deserialize, Default)]
    struct Entry {
        #[serde(default)]
        servers: Vec<api::Server>,
        #[serde(default)]
        volumes: Vec<api::Volume>,
        #[serde(default)]
        storage_boxes: Vec<api::StorageBox>,
    }
    let Ok(mut file) = serde_json::from_str::<File>(FLEET) else { return vec![] };
    let accounts = accounts();
    let fetches: Vec<KeyFetch> = accounts
        .iter()
        .map(|account| {
            let entry = file.projects.remove(&account.label).unwrap_or_default();
            KeyFetch {
                key: account.label.clone(),
                result: Ok(ProjectData {
                    servers: api::join_volumes(&entry.servers, &entry.volumes),
                    storage: entry.storage_boxes.iter().map(api::StorageBox::storage).collect(),
                    storage_error: None,
                }),
            }
        })
        .collect();
    fleet::merge(&fetches, &accounts)
}
