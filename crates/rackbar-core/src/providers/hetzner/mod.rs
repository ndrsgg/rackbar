//! Read-only access to Hetzner Cloud for one project token.
//!
//! A refresh costs three requests per token — the servers, the volumes and
//! the Storage Boxes — made side by side, so it takes as long as the slowest.

mod api;
pub mod demo;

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::Provider;
use crate::accounts::ProviderKind;
use crate::http::{Transport, TransportError};
use crate::model::{FetchFailure, ProjectData};

pub const CLOUD_API: &str = "https://api.hetzner.cloud/v1";
/// Storage Boxes are absent from the Cloud API; Hetzner's newer API serves
/// them to the same project token.
pub const UNIFIED_API: &str = "https://api.hetzner.com/v1";

/// Hetzner answers in well under a second; past this the network is gone.
/// One slow answer is retried once before it counts.
const TIMEOUT: Duration = Duration::from_secs(15);
const ATTEMPTS: u32 = 2;
/// Boxes are the least of what the panel shows and must not hold the list.
const BOX_TIMEOUT: Duration = Duration::from_secs(6);
const BOX_ATTEMPTS: u32 = 1;

const PER_PAGE: u32 = 100;
const MAX_PAGES: u32 = 50;
pub const MAX_ITEMS: usize = 2000;
const MAX_BODY: usize = 4 * 1024 * 1024;
const MAX_ERROR_BODY: usize = 64 * 1024;

pub struct Hetzner<T: Transport> {
    transport: Arc<T>,
}

impl<T: Transport> Hetzner<T> {
    pub fn new(transport: Arc<T>) -> Self {
        Self { transport }
    }

    async fn fetch_all<Item: DeserializeOwned>(
        &self,
        base: &str,
        key: &str,
        token: &str,
        timeout: Duration,
        attempts: u32,
    ) -> Result<Vec<Item>, Error> {
        let mut items = Vec::new();
        let mut page = 1;
        for _ in 0..MAX_PAGES {
            let url = format!("{base}/{key}?per_page={PER_PAGE}&page={page}");
            let body = self.get(&url, token, timeout, attempts).await?;
            let decoded = decode_page::<Item>(&body, key)?;
            items.extend(decoded.items);
            if items.len() > MAX_ITEMS {
                return Err(Error::Failure(FetchFailure::new(
                    0,
                    format!("More than {MAX_ITEMS} {key} in one project"),
                )));
            }
            // A runaway next_page would otherwise loop against a broken API.
            match decoded.next_page {
                Some(next) if next > page => page = next,
                _ => break,
            }
        }
        Ok(items)
    }

    async fn get(&self, url: &str, token: &str, timeout: Duration, attempts: u32) -> Result<Vec<u8>, Error> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            match self.transport.get(url, token, timeout, MAX_BODY).await {
                Ok(response) if (200..300).contains(&response.status) => return Ok(response.body),
                Ok(response) => return Err(Error::Status { code: response.status, body: response.body }),
                Err(TransportError::Timeout) if attempt < attempts => continue,
                Err(error) => return Err(Error::Transport(error)),
            }
        }
    }
}

impl<T: Transport> Provider for Hetzner<T> {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Hetzner
    }

    async fn project(&self, token: &str) -> Result<ProjectData, FetchFailure> {
        let (servers, volumes, boxes) = futures::join!(
            self.fetch_all::<api::Server>(CLOUD_API, "servers", token, TIMEOUT, ATTEMPTS),
            self.fetch_all::<api::Volume>(CLOUD_API, "volumes", token, TIMEOUT, ATTEMPTS),
            self.fetch_all::<api::StorageBox>(UNIFIED_API, "storage_boxes", token, BOX_TIMEOUT, BOX_ATTEMPTS),
        );
        let servers = servers.map_err(Error::into_failure)?;
        // Volumes are detail; the list is worth showing without them.
        let volumes = volumes.unwrap_or_default();
        let (storage, storage_error) = match boxes {
            Ok(list) => (list.iter().map(api::StorageBox::storage).collect(), None),
            Err(error) => (vec![], Some(error.into_failure().message)),
        };
        Ok(ProjectData { servers: api::join_volumes(&servers, &volumes), storage, storage_error })
    }
}

/// `{ "<key>": [...], "meta": { "pagination": { "next_page": n } } }`
struct Page<Item> {
    items: Vec<Item>,
    next_page: Option<u32>,
}

fn decode_page<Item: DeserializeOwned>(body: &[u8], key: &str) -> Result<Page<Item>, Error> {
    #[derive(Deserialize)]
    struct Meta {
        pagination: Option<Pagination>,
    }
    #[derive(Deserialize)]
    struct Pagination {
        next_page: Option<u32>,
    }
    let mut object: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(body).map_err(|_| Error::Decode)?;
    let items = match object.remove(key) {
        Some(list) => serde_json::from_value(list).map_err(|_| Error::Decode)?,
        None => vec![],
    };
    let next_page = match object.remove("meta") {
        Some(meta) => {
            serde_json::from_value::<Meta>(meta).map_err(|_| Error::Decode)?.pagination.and_then(|p| p.next_page)
        }
        None => None,
    };
    Ok(Page { items, next_page })
}

#[derive(Debug)]
enum Error {
    Transport(TransportError),
    Status { code: u16, body: Vec<u8> },
    Decode,
    Failure(FetchFailure),
}

impl Error {
    /// Turns a failure into something the panel can show as it is.
    fn into_failure(self) -> FetchFailure {
        match self {
            Error::Failure(failure) => failure,
            Error::Status { code, body } => {
                let body = &body[..body.len().min(MAX_ERROR_BODY)];
                let fallback = match code {
                    401 => "Token invalid or revoked".to_string(),
                    403 => "Token lacks permission for this project".to_string(),
                    429 => "Rate limited by Hetzner — try again shortly".to_string(),
                    500.. => format!("Hetzner Cloud API is unavailable ({code})"),
                    _ => format!("Hetzner Cloud API error {code}"),
                };
                FetchFailure::new(code, hetzner_message(body).unwrap_or(fallback))
            }
            Error::Transport(TransportError::Timeout) => FetchFailure::new(0, "Hetzner did not answer in time"),
            Error::Transport(TransportError::TooLarge) => {
                FetchFailure::new(0, "Hetzner's answer was larger than Rackbar reads")
            }
            Error::Transport(TransportError::Connection(reason)) => {
                FetchFailure::new(0, format!("No connection to Hetzner ({reason})"))
            }
            Error::Decode => FetchFailure::new(0, "Hetzner answered in a shape Rackbar does not understand"),
        }
    }
}

/// Hetzner's own words for what went wrong, when it sent any.
fn hetzner_message(body: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Envelope {
        error: Option<Inner>,
    }
    #[derive(Deserialize)]
    struct Inner {
        message: Option<String>,
    }
    let message = serde_json::from_slice::<Envelope>(body).ok()?.error?.message?;
    (!message.is_empty()).then(|| message.chars().take(256).collect())
}
