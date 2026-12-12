use rackbar_core::fleet::{self, natural_cmp};
use rackbar_core::providers::hetzner::demo;
use rackbar_core::ssh::SshHost;
use rackbar_core::{
    Account, Credential, DetailValue, FetchFailure, KeyFetch, Project, ProjectData, ProviderKind, Server, Tone,
};

fn server(id: u64, name: &str, ipv4: Option<&str>) -> Server {
    Server {
        id: id.to_string(),
        name: name.into(),
        status: "running".into(),
        tone: Tone::Live,
        ipv4: ipv4.map(Into::into),
        ..Default::default()
    }
}

fn project(label: &str, servers: Vec<Server>, error: Option<&str>) -> Project {
    let mut project = Project::new(label);
    project.servers = servers;
    project.error = error.map(Into::into);
    project.status = if error.is_some() { 401 } else { 200 };
    project
}

fn ok(key: &str, servers: Vec<Server>) -> KeyFetch {
    KeyFetch { key: key.into(), result: Ok(ProjectData { servers, ..Default::default() }) }
}

fn accounts() -> Vec<Account> {
    let hetzner = |key: &str| Credential::new(key, ProviderKind::Hetzner);
    vec![
        Account::new("acme", vec![hetzner("acme"), hetzner("acme-2")]),
        Account::new("staging", vec![hetzner("staging")]),
    ]
}

fn names(project: &Project) -> Vec<&str> {
    project.servers.iter().map(|s| s.name.as_str()).collect()
}

#[test]
fn credentials_under_one_label_are_pooled_without_duplicates() {
    let projects = fleet::merge(
        &[
            ok("acme", vec![server(2, "web-2", None), server(1, "web-10", None)]),
            ok("acme-2", vec![server(2, "web-2", None), server(3, "db-1", None)]),
            ok("staging", vec![]),
        ],
        &accounts(),
    );
    let labels: Vec<&str> = projects.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["acme", "staging"]);
    // Natural order: web-2 before web-10.
    assert_eq!(names(&projects[0]), ["db-1", "web-2", "web-10"]);
    assert!(projects.iter().all(Project::is_ok));
}

#[test]
fn labels_keep_the_order_of_the_accounts() {
    let projects = fleet::merge(&[ok("staging", vec![]), ok("acme", vec![])], &accounts());
    let labels: Vec<&str> = projects.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["acme", "staging"]);
}

#[test]
fn one_failing_credential_marks_its_label_but_keeps_the_others_servers() {
    let projects = fleet::merge(
        &[
            ok("acme", vec![server(1, "web-1", None)]),
            KeyFetch { key: "acme-2".into(), result: Err(FetchFailure::new(401, "Token invalid or revoked")) },
        ],
        &accounts(),
    );
    assert_eq!(names(&projects[0]), ["web-1"]);
    assert_eq!(projects[0].error.as_deref(), Some("Token invalid or revoked"));
    assert_eq!(projects[0].status, 401);
    assert!(!fleet::can_sync_ssh(&projects));
}

#[test]
fn credentials_failing_alike_give_their_label_one_message() {
    let failed = |key: &str, message: &str| KeyFetch { key: key.into(), result: Err(FetchFailure::new(0, message)) };
    let hetzner = |key: &str| Credential::new(key, ProviderKind::Hetzner);
    let accounts = vec![Account::new("acme", vec![hetzner("a"), hetzner("b"), hetzner("c")])];

    let same = fleet::merge(&[failed("a", "keyring locked"), failed("b", "keyring locked")], &accounts);
    assert_eq!(same[0].error.as_deref(), Some("keyring locked"));

    let mixed = fleet::merge(
        &[failed("a", "keyring locked"), failed("b", "timeout"), failed("c", "keyring locked")],
        &accounts,
    );
    assert_eq!(mixed[0].error.as_deref(), Some("keyring locked · timeout"));
}

#[test]
fn a_failed_project_keeps_last_rounds_list_but_is_never_synced() {
    let last_good = vec![project("acme", vec![server(1, "web-1", Some("203.0.113.10"))], None)];
    let this_round = vec![project("acme", vec![], Some("Hetzner did not answer in time"))];

    let retained = fleet::retaining_previous(this_round.clone(), &last_good);
    assert_eq!(names(&retained[0]), ["web-1"]);
    assert!(retained[0].is_stale);
    assert_eq!(retained[0].error.as_deref(), Some("Hetzner did not answer in time"));
    assert!(!fleet::can_sync_ssh(&retained));

    assert!(fleet::retaining_previous(this_round.clone(), &[])[0].servers.is_empty());
    assert_eq!(fleet::retaining_previous(last_good, &this_round)[0].servers.len(), 1);
}

#[test]
fn only_a_complete_picture_is_synced() {
    let ok = vec![project("acme", vec![], None)];
    assert!(fleet::can_sync_ssh(&ok));
    assert!(!fleet::can_sync_ssh(&[]));
    let mut broken = ok.clone();
    broken.push(project("broken", vec![], Some("401")));
    assert!(!fleet::can_sync_ssh(&broken));
}

#[test]
fn hosts_are_namespaced_sorted_and_only_with_an_ipv4() {
    let hosts = fleet::ssh_hosts(&[
        project(
            "Zeta Produktion",
            vec![server(1, "web-1", Some("203.0.113.10")), server(2, "private-only", None)],
            None,
        ),
        project("staging", vec![server(3, "app-1", Some("198.51.100.20"))], None),
    ]);
    assert_eq!(
        hosts,
        [SshHost::new("staging/app-1", "198.51.100.20"), SshHost::new("zeta-produktion/web-1", "203.0.113.10")]
    );
}

#[test]
fn two_labels_folding_to_one_namespace_write_each_alias_once() {
    let hosts = fleet::ssh_hosts(&[
        project("Acme", vec![server(1, "web-1", Some("203.0.113.10"))], None),
        project("acme", vec![server(2, "web-1", Some("203.0.113.99"))], None),
    ]);
    assert_eq!(hosts, [SshHost::new("acme/web-1", "203.0.113.10")]);
}

#[test]
fn natural_order_reads_numbers_as_numbers() {
    let mut names = vec!["web-10", "Web-2", "db-1", "web-1", "web-02a"];
    names.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(names, ["db-1", "web-1", "Web-2", "web-02a", "web-10"]);
}

#[test]
fn the_demo_fleet_decodes_like_the_api() {
    let projects = demo::projects();
    let labels: Vec<&str> = projects.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["production", "staging"]);
    let production = &projects[0];
    assert_eq!(production.servers.len(), 6);
    assert_eq!(production.storage.len(), 1);

    let db = production.servers.iter().find(|s| s.name == "db-1").unwrap();
    assert_eq!(db.ipv4.as_deref(), Some("203.0.113.11"));
    let volumes: Vec<&str> = db.volumes.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(volumes, ["pg-data"]);
    assert_eq!(db.tone, Tone::Live);

    let bastion = production.servers.iter().find(|s| s.name == "bastion").unwrap();
    assert!(bastion.details.iter().any(|d| d.label == "Locked" && d.value == DetailValue::Flag { on: true }));
    assert_eq!(bastion.tone, Tone::Bad);
    let tone = |name: &str| production.servers.iter().find(|s| s.name == name).map(|s| s.tone);
    assert_eq!(tone("worker-1"), Some(Tone::Busy));
    assert_eq!(tone("cache-1"), Some(Tone::Off));

    let web = production.servers.iter().find(|s| s.name == "web-1").unwrap();
    assert_eq!(web.location, "Falkenstein, DE");
    assert!(web.details.iter().any(|d| d.label == "Outgoing" && matches!(d.value, DetailValue::Meter { .. })));

    let storage = &production.storage[0];
    assert_eq!(storage.host, "u123456.your-storagebox.de");
    assert_eq!(storage.ssh_target().as_deref(), Some("u123456@u123456.your-storagebox.de"));
    assert_eq!(storage.services, ["SSH", "Samba"]);
    assert!(storage.fill() > 0.28 && storage.fill() < 0.29);

    assert_eq!(fleet::ssh_hosts(&projects).len(), 9);
}

#[test]
fn the_state_serialises_with_camel_case_keys() {
    let json = serde_json::to_value(&demo::projects()[0]).unwrap();
    assert_eq!(json["namespace"], "production");
    assert_eq!(json["isStale"], false);
    let server = &json["servers"][0];
    assert_eq!(server["provider"], "hetzner");
    assert!(server.get("privateIps").is_some());
    assert!(server["tone"].is_string());
}
