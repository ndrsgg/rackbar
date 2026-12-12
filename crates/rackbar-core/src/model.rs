//! What Rackbar shows, whichever provider it came from.
//!
//! Every provider maps its own answer onto these types. What all of them have
//! in common is a field; what only one of them knows goes into `details`, so a
//! frontend can show it without knowing that provider.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::accounts::{ProviderKind, ssh_namespace};

/// The four ways a state is shown. Named after what a state *is*, not what it
/// looks like, so a theme change cannot make two of them mean the same thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Live,
    #[default]
    Off,
    Busy,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    pub name: String,
    pub size_gb: u64,
    pub device: String,
    pub format: String,
    pub status: String,
}

/// A provider-specific fact, grouped for display: "Traffic", "Protection", …
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub group: String,
    pub label: String,
    pub value: DetailValue,
}

impl Detail {
    pub fn new(group: &str, label: &str, value: DetailValue) -> Self {
        Self { group: group.into(), label: label.into(), value }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DetailValue {
    Text {
        text: String,
    },
    Flag {
        on: bool,
    },
    Bytes {
        bytes: u64,
    },
    /// `used` of `total` bytes, e.g. traffic against the included allowance.
    Meter {
        used: u64,
        total: u64,
    },
}

impl DetailValue {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text { text: value.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub provider: ProviderKind,
    /// Unique within its provider, not across providers.
    pub id: String,
    pub name: String,
    /// The provider's own word for the state, as it sent it.
    pub status: String,
    pub tone: Tone,
    pub ipv4: Option<String>,
    pub reverse_dns: Option<String>,
    /// A single address or a network, `2a01:…::/64` at Hetzner.
    pub ipv6: Option<String>,
    pub private_ips: Vec<String>,
    /// The size or plan, `cx22`.
    pub plan: String,
    pub cores: Option<u32>,
    pub memory_gb: Option<f64>,
    pub disk_gb: Option<u64>,
    pub image: String,
    /// `ubuntu`, `debian`, … for a distribution mark.
    pub os_flavor: Option<String>,
    pub location: String,
    pub created: String,
    pub labels: BTreeMap<String, String>,
    pub volumes: Vec<Volume>,
    pub details: Vec<Detail>,
}

impl Server {
    pub fn private_ip(&self) -> Option<&str> {
        self.private_ips.first().map(String::as_str)
    }

    pub fn matches(&self, query: &str) -> bool {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return true;
        }
        let mut haystack = vec![
            self.name.clone(),
            self.status.clone(),
            self.ipv4.clone().unwrap_or_default(),
            self.ipv6.clone().unwrap_or_default(),
            self.private_ips.join(" "),
            self.plan.clone(),
            self.location.clone(),
            self.image.clone(),
        ];
        haystack.extend(self.labels.iter().map(|(key, value)| format!("{key}={value}")));
        haystack.join(" ").to_lowercase().contains(&needle)
    }
}

/// Storage you reach over the network rather than mount on one server:
/// a Hetzner Storage Box.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Storage {
    pub provider: ProviderKind,
    pub id: String,
    pub name: String,
    pub username: String,
    /// The hostname to connect to, `u123456.your-storagebox.de`.
    pub host: String,
    pub status: String,
    pub tone: Tone,
    pub product: String,
    pub location: String,
    pub quota_bytes: u64,
    pub used_bytes: u64,
    pub services: Vec<String>,
    pub details: Vec<Detail>,
}

impl Storage {
    /// How full it is, 0…1.
    pub fn fill(&self) -> f64 {
        if self.quota_bytes == 0 {
            return 0.0;
        }
        (self.used_bytes as f64 / self.quota_bytes as f64).min(1.0)
    }

    pub fn ssh_target(&self) -> Option<String> {
        (!self.username.is_empty() && !self.host.is_empty()).then(|| format!("{}@{}", self.username, self.host))
    }

    pub fn matches(&self, query: &str) -> bool {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return true;
        }
        [&self.name, &self.host, &self.username, &self.product, &self.location]
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
            .contains(&needle)
    }
}

/// What one credential returned.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProjectData {
    pub servers: Vec<Server>,
    pub storage: Vec<Storage>,
    /// Storage may live on another host and fail on its own; the list does not.
    pub storage_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct FetchFailure {
    /// The HTTP status, or 0 when there was none.
    pub status: u16,
    pub message: String,
}

impl FetchFailure {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Self { status, message: message.into() }
    }
}

/// One credential's key and what came back for it.
#[derive(Debug, Clone)]
pub struct KeyFetch {
    pub key: String,
    pub result: Result<ProjectData, FetchFailure>,
}

/// A label with everything its credentials returned, merged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub label: String,
    pub namespace: String,
    pub servers: Vec<Server>,
    pub storage: Vec<Storage>,
    /// Set when any credential under the label failed. The servers the others
    /// returned are still here.
    pub error: Option<String>,
    pub status: u16,
    pub storage_error: Option<String>,
    /// Failed this round and shows last round's list under the error.
    pub is_stale: bool,
}

impl Project {
    pub fn new(label: &str) -> Self {
        Self {
            label: label.to_string(),
            namespace: ssh_namespace(label),
            servers: vec![],
            storage: vec![],
            error: None,
            status: 200,
            storage_error: None,
            is_stale: false,
        }
    }

    pub fn is_ok(&self) -> bool {
        self.error.is_none()
    }
}
