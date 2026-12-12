//! Where servers come from. Each provider turns one credential into
//! `ProjectData`; everything after that — merging, the ssh config, what the
//! frontends show — does not know which provider it was.

pub mod hetzner;

use std::future::Future;
use std::sync::Arc;

use futures::StreamExt;

use crate::accounts::{Credential, ProviderKind};
use crate::http::{HttpTransport, Transport, TransportError};
use crate::model::{FetchFailure, KeyFetch, ProjectData};

pub trait Provider: Send + Sync {
    fn kind(&self) -> ProviderKind;

    /// Everything one credential can see. A failure is something to show
    /// under the project's heading, not a reason to stop.
    fn project(&self, token: &str) -> impl Future<Output = Result<ProjectData, FetchFailure>> + Send;
}

/// At most this many credentials are asked at once.
const PARALLEL: usize = 4;

/// Every provider Rackbar knows, over one transport.
pub struct Providers<T: Transport> {
    hetzner: hetzner::Hetzner<T>,
}

impl Providers<HttpTransport> {
    pub fn new() -> Result<Self, TransportError> {
        Ok(Self::with_transport(Arc::new(HttpTransport::new()?)))
    }
}

impl<T: Transport> Providers<T> {
    pub fn with_transport(transport: Arc<T>) -> Self {
        Self { hetzner: hetzner::Hetzner::new(transport) }
    }

    pub async fn project(&self, kind: ProviderKind, token: &str) -> Result<ProjectData, FetchFailure> {
        match kind {
            ProviderKind::Hetzner => self.hetzner.project(token).await,
        }
    }

    /// Every credential's answer, a few at a time, in the order given. A
    /// credential whose token could not be found fails on its own.
    pub async fn fleet(&self, credentials: Vec<(Credential, Option<String>)>) -> Vec<KeyFetch> {
        futures::stream::iter(credentials)
            .map(|(credential, token)| async move {
                let result = match token {
                    Some(token) => self.project(credential.provider, &token).await,
                    None => Err(FetchFailure::new(0, format!("No token in the keyring for {:?}", credential.key))),
                };
                KeyFetch { key: credential.key, result }
            })
            .buffered(PARALLEL)
            .collect()
            .await
    }
}
