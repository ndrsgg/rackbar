use std::os::unix::fs::PermissionsExt;

use rackbar_core::providers::hetzner::demo;
use rackbar_core::state::{SshSettings, SshState, SshStatus, State, sync_ssh};
use rackbar_core::{Project, Server};

const ON: SshSettings = SshSettings { enabled: true, user: "root", identity_file: "" };

fn project(label: &str, ipv4: Option<&str>, error: Option<&str>) -> Project {
    let mut project = Project::new(label);
    project.servers =
        vec![Server { id: "1".into(), name: "web-1".into(), ipv4: ipv4.map(Into::into), ..Default::default() }];
    project.error = error.map(Into::into);
    project
}

#[test]
fn off_and_demo_write_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("rackbar");
    let off = SshSettings { enabled: false, ..ON };
    assert_eq!(sync_ssh(&off, &target, false, true, &[], 1), SshStatus::Off);
    assert_eq!(sync_ssh(&ON, &target, true, true, &demo::projects(), 1), SshStatus::Demo);
    assert!(!target.exists());
}

#[test]
fn a_failed_project_stops_the_write_and_names_itself() {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("rackbar");
    let projects = [project("acme", Some("203.0.113.10"), None), project("broken", None, Some("401"))];
    assert_eq!(
        sync_ssh(&ON, &target, false, true, &projects, 1),
        SshStatus::Incomplete { labels: vec!["broken".into()] }
    );
    assert_eq!(sync_ssh(&ON, &target, false, true, &[], 1), SshStatus::Waiting);
    assert!(!target.exists());
}

#[test]
fn a_complete_picture_is_written_into_a_private_folder() {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("rackbar");
    let projects = [project("acme", Some("203.0.113.10"), None)];
    assert_eq!(sync_ssh(&ON, &target, false, true, &projects, 7), SshStatus::Synced { hosts: 1, at: 7, changed: true });
    assert_eq!(
        sync_ssh(&ON, &target, false, true, &projects, 8),
        SshStatus::Synced { hosts: 1, at: 8, changed: false }
    );
    assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o700);
    assert!(std::fs::read_to_string(target.join("config")).unwrap().contains("Host acme/web-1"));
}

#[test]
fn removing_the_last_label_empties_the_file() {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("rackbar");
    sync_ssh(&ON, &target, false, true, &[project("acme", Some("203.0.113.10"), None)], 1);
    assert_eq!(sync_ssh(&ON, &target, false, false, &[], 2), SshStatus::Synced { hosts: 0, at: 2, changed: true });
    assert!(!std::fs::read_to_string(target.join("config")).unwrap().contains("Host"));
}

#[test]
fn the_state_flags_a_problem_for_the_bar_icon() {
    let ssh = |status| SshState {
        status,
        folder: String::new(),
        include: String::new(),
        append_command: String::new(),
        included: false,
    };
    assert!(!State::new("t", demo::projects(), ssh(SshStatus::Off), None).problem);
    assert!(State::new("t", vec![project("broken", None, Some("401"))], ssh(SshStatus::Off), None).problem);
    assert!(State::new("t", vec![], ssh(SshStatus::Failed { message: "x".into() }), None).problem);
    let no_keyring = State::new("t", vec![], ssh(SshStatus::Off), Some("no Secret Service".into()));
    assert!(no_keyring.problem);

    let json =
        serde_json::to_value(State::new("t", vec![], ssh(SshStatus::Synced { hosts: 2, at: 3, changed: true }), None))
            .unwrap();
    assert_eq!(json["version"], 1);
    assert!(json["keyringError"].is_null());
    assert_eq!(serde_json::to_value(no_keyring).unwrap()["keyringError"], "no Secret Service");
    assert_eq!(json["ssh"]["status"]["state"], "synced");
    assert_eq!(json["ssh"]["status"]["hosts"], 2);
    assert!(json.get("refreshInterval").is_some());
}
