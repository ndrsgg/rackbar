//! What the Hetzner API sends, and how it maps onto Rackbar's model.
//!
//! Every field optional: a field Hetzner drops tomorrow must not take a whole
//! project off the list. A field that changes type does, and says so.

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;

use crate::accounts::ProviderKind;
use crate::fleet::natural_cmp;
use crate::model::{Detail, DetailValue, Server as ModelServer, Storage, Tone, Volume as ModelVolume};

#[derive(Debug, Deserialize)]
pub(crate) struct Server {
    pub id: u64,
    name: Option<String>,
    status: Option<String>,
    created: Option<String>,
    locked: Option<bool>,
    backup_window: Option<String>,
    outgoing_traffic: Option<u64>,
    ingoing_traffic: Option<u64>,
    included_traffic: Option<u64>,
    rescue_enabled: Option<bool>,
    public_net: Option<PublicNet>,
    private_net: Option<Vec<PrivateNet>>,
    server_type: Option<ServerType>,
    /// Where the server is. Older answers carried it only inside
    /// `datacenter`, which Hetzner has since dropped from the server.
    location: Option<Location>,
    datacenter: Option<Datacenter>,
    image: Option<Image>,
    placement_group: Option<Named>,
    protection: Option<Protection>,
    labels: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Deserialize)]
struct PublicNet {
    ipv4: Option<Address>,
    /// A /64 has no single reverse name: its `dns_ptr` is a list of
    /// `{ip, dns_ptr}`, so only the network is read.
    ipv6: Option<Network>,
    firewalls: Option<Vec<Firewall>>,
}

#[derive(Debug, Deserialize)]
struct Address {
    ip: Option<String>,
    dns_ptr: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Network {
    ip: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Firewall {
    status: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PrivateNet {
    ip: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ServerType {
    name: Option<String>,
    cores: Option<u32>,
    memory: Option<f64>,
    disk: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct Location {
    name: Option<String>,
    city: Option<String>,
    country: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Datacenter {
    name: Option<String>,
    location: Option<Location>,
}

#[derive(Debug, Deserialize)]
struct Image {
    name: Option<String>,
    description: Option<String>,
    os_flavor: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Named {
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Protection {
    delete: Option<bool>,
    rebuild: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Volume {
    server: Option<u64>,
    name: Option<String>,
    size: Option<u64>,
    linux_device: Option<String>,
    format: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct StorageBox {
    id: u64,
    username: Option<String>,
    status: Option<String>,
    name: Option<String>,
    server: Option<String>,
    system: Option<String>,
    created: Option<String>,
    storage_box_type: Option<BoxType>,
    location: Option<Location>,
    stats: Option<Stats>,
    access_settings: Option<Access>,
    protection: Option<BoxProtection>,
}

#[derive(Debug, Deserialize)]
struct BoxType {
    name: Option<String>,
    description: Option<String>,
    size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct Stats {
    size: Option<u64>,
    size_data: Option<u64>,
    size_snapshots: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct Access {
    ssh_enabled: Option<bool>,
    samba_enabled: Option<bool>,
    webdav_enabled: Option<bool>,
    zfs_enabled: Option<bool>,
    reachable_externally: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct BoxProtection {
    delete: Option<bool>,
}

/// Hetzner's server states, in Rackbar's four.
fn tone(status: &str) -> Tone {
    match status.to_lowercase().as_str() {
        "running" => Tone::Live,
        "off" => Tone::Off,
        "starting" | "stopping" | "initializing" | "migrating" | "rebuilding" | "deleting" => Tone::Busy,
        _ => Tone::Bad,
    }
}

fn non_empty(value: &Option<String>) -> Option<String> {
    value.as_ref().filter(|s| !s.is_empty()).cloned()
}

fn place(location: Option<&Location>) -> String {
    let city = location.and_then(|l| l.city.clone()).unwrap_or_default();
    let country = location.and_then(|l| l.country.clone()).unwrap_or_default();
    match (city.is_empty(), country.is_empty()) {
        (false, false) => format!("{city}, {country}"),
        (false, true) => city,
        (true, false) => country,
        (true, true) => location.and_then(|l| l.name.clone()).unwrap_or_default(),
    }
}

impl Server {
    fn to_model(&self, mut volumes: Vec<ModelVolume>) -> ModelServer {
        let firewalls = self.public_net.as_ref().and_then(|n| n.firewalls.as_deref()).unwrap_or(&[]);
        let status = non_empty(&self.status).unwrap_or_else(|| "unknown".into());
        let locked = self.locked == Some(true);
        let location = self.location.as_ref().or(self.datacenter.as_ref().and_then(|d| d.location.as_ref()));
        let datacenter = self.datacenter.as_ref().and_then(|d| non_empty(&d.name));
        volumes.sort_by(|a, b| natural_cmp(&a.name, &b.name));

        let mut details = vec![];
        let mut text = |group: &str, label: &str, value: Option<String>| {
            if let Some(value) = value.filter(|v| !v.is_empty()) {
                details.push(Detail::new(group, label, DetailValue::text(value)));
            }
        };
        text("Machine", "Datacenter", datacenter.clone());
        text("Machine", "Created", non_empty(&self.created));
        text("Machine", "Backup window", non_empty(&self.backup_window));
        text("Machine", "Placement group", self.placement_group.as_ref().and_then(|p| non_empty(&p.name)));
        if !firewalls.is_empty() {
            let pending = firewalls.iter().filter(|f| f.status.as_deref() != Some("applied")).count();
            let summary = match pending {
                0 => format!("{} applied", firewalls.len()),
                n => format!("{} ({n} pending)", firewalls.len()),
            };
            text("Network", "Firewalls", Some(summary));
        }
        if let (Some(used), Some(total)) = (self.outgoing_traffic, self.included_traffic) {
            details.push(Detail::new("Traffic", "Outgoing", DetailValue::Meter { used, total }));
        }
        if let Some(bytes) = self.ingoing_traffic {
            details.push(Detail::new("Traffic", "Incoming", DetailValue::Bytes { bytes }));
        }
        let protection = self.protection.as_ref();
        for (label, on) in [
            ("Delete protection", protection.and_then(|p| p.delete)),
            ("Rebuild protection", protection.and_then(|p| p.rebuild)),
            ("Rescue system", self.rescue_enabled),
            ("Locked", self.locked),
        ] {
            details.push(Detail::new("Protection", label, DetailValue::Flag { on: on == Some(true) }));
        }

        let public = self.public_net.as_ref();
        ModelServer {
            provider: ProviderKind::Hetzner,
            id: self.id.to_string(),
            name: non_empty(&self.name).unwrap_or_else(|| "Unnamed".into()),
            tone: if locked { Tone::Bad } else { tone(&status) },
            status,
            ipv4: public.and_then(|n| n.ipv4.as_ref()).and_then(|a| non_empty(&a.ip)),
            reverse_dns: public.and_then(|n| n.ipv4.as_ref()).and_then(|a| non_empty(&a.dns_ptr)),
            ipv6: public.and_then(|n| n.ipv6.as_ref()).and_then(|a| non_empty(&a.ip)),
            private_ips: self.private_net.iter().flatten().filter_map(|n| non_empty(&n.ip)).collect(),
            plan: self.server_type.as_ref().and_then(|t| t.name.clone()).unwrap_or_default(),
            cores: self.server_type.as_ref().and_then(|t| t.cores),
            memory_gb: self.server_type.as_ref().and_then(|t| t.memory),
            disk_gb: self.server_type.as_ref().and_then(|t| t.disk),
            image: self
                .image
                .as_ref()
                .and_then(|i| non_empty(&i.description).or_else(|| i.name.clone()))
                .unwrap_or_default(),
            os_flavor: self.image.as_ref().and_then(|i| non_empty(&i.os_flavor)),
            location: match place(location) {
                place if place.is_empty() => datacenter.unwrap_or_default(),
                place => place,
            },
            created: self.created.clone().unwrap_or_default(),
            labels: self.labels.clone().unwrap_or_default(),
            volumes,
            details,
        }
    }
}

impl Volume {
    fn to_model(&self) -> ModelVolume {
        ModelVolume {
            name: self.name.clone().unwrap_or_default(),
            size_gb: self.size.unwrap_or(0),
            device: self.linux_device.clone().unwrap_or_default(),
            format: self.format.clone().unwrap_or_default(),
            status: self.status.clone().unwrap_or_default(),
        }
    }
}

impl StorageBox {
    pub(crate) fn storage(&self) -> Storage {
        let access = self.access_settings.as_ref();
        let services = [
            ("SSH", access.and_then(|a| a.ssh_enabled)),
            ("Samba", access.and_then(|a| a.samba_enabled)),
            ("WebDAV", access.and_then(|a| a.webdav_enabled)),
            ("ZFS", access.and_then(|a| a.zfs_enabled)),
        ]
        .into_iter()
        .filter(|(_, on)| *on == Some(true))
        .map(|(name, _)| name.to_string())
        .collect();
        let status = non_empty(&self.status).unwrap_or_else(|| "unknown".into());
        let quota_bytes = self.storage_box_type.as_ref().and_then(|t| t.size).unwrap_or(0);
        let used_bytes = self.stats.as_ref().and_then(|s| s.size).unwrap_or(0);

        let mut details = vec![];
        if let Some(stats) = &self.stats {
            if let Some(bytes) = stats.size_data {
                details.push(Detail::new("Usage", "Data", DetailValue::Bytes { bytes }));
            }
            if let Some(bytes) = stats.size_snapshots {
                details.push(Detail::new("Usage", "Snapshots", DetailValue::Bytes { bytes }));
            }
        }
        for (label, value) in [("System", &self.system), ("Created", &self.created)] {
            if let Some(value) = non_empty(value) {
                details.push(Detail::new("Box", label, DetailValue::text(value)));
            }
        }
        details.push(Detail::new(
            "Protection",
            "Delete protection",
            DetailValue::Flag { on: self.protection.as_ref().and_then(|p| p.delete) == Some(true) },
        ));
        details.push(Detail::new(
            "Access",
            "Reachable externally",
            DetailValue::Flag { on: access.and_then(|a| a.reachable_externally) == Some(true) },
        ));

        let mut storage = Storage {
            provider: ProviderKind::Hetzner,
            id: self.id.to_string(),
            name: non_empty(&self.name).or_else(|| non_empty(&self.username)).unwrap_or_else(|| "Storage Box".into()),
            username: self.username.clone().unwrap_or_default(),
            host: self.server.clone().unwrap_or_default(),
            tone: Tone::Live,
            status,
            product: self
                .storage_box_type
                .as_ref()
                .and_then(|t| non_empty(&t.description).or_else(|| t.name.clone()))
                .unwrap_or_default(),
            location: place(self.location.as_ref()),
            quota_bytes,
            used_bytes,
            services,
            details,
        };
        let fill = storage.fill();
        storage.tone = if storage.status != "active" || fill >= 0.9 {
            Tone::Bad
        } else if fill >= 0.75 {
            Tone::Busy
        } else {
            Tone::Live
        };
        storage
    }
}

/// Every server, with each volume hung off the server it is mounted on. The
/// server object only carries volume ids, and the sizes and device paths are
/// what anyone actually wants to see.
pub(crate) fn join_volumes(servers: &[Server], volumes: &[Volume]) -> Vec<ModelServer> {
    let mut by_server: HashMap<u64, Vec<ModelVolume>> = HashMap::new();
    for volume in volumes {
        if let Some(owner) = volume.server {
            by_server.entry(owner).or_default().push(volume.to_model());
        }
    }
    servers.iter().map(|server| server.to_model(by_server.remove(&server.id).unwrap_or_default())).collect()
}
