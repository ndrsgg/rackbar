use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rackbar_core::ssh::{
    SshConfigError, SshConfigWriter, SshHost, WriteOutcome, append_command, include_directive, include_path, render,
};

fn hosts() -> Vec<SshHost> {
    vec![SshHost::new("acme/web-1", "203.0.113.10"), SshHost::new("acme/db-1", "203.0.113.11")]
}

#[test]
fn renders_sorted_hosts_with_user_and_key() {
    let text = render(&hosts(), "root", "~/.ssh/work_ed25519").unwrap();
    assert!(text.ends_with(
        "\n\
         Host acme/db-1\n    HostName 203.0.113.11\n    User root\n    IdentityFile ~/.ssh/work_ed25519\n\
         \n\
         Host acme/web-1\n    HostName 203.0.113.10\n    User root\n    IdentityFile ~/.ssh/work_ed25519\n"
    ));
    assert!(text.starts_with("# Written by Rackbar"));
}

#[test]
fn leaves_out_empty_user_and_key() {
    let text = render(&hosts()[..1], "", "").unwrap();
    assert!(!text.contains("User"));
    assert!(!text.contains("IdentityFile"));
}

#[test]
fn an_unchanged_fleet_renders_the_same_bytes() {
    let mut reversed = hosts();
    reversed.reverse();
    assert_eq!(render(&hosts(), "root", "").unwrap(), render(&reversed, "root", "").unwrap());
}

#[test]
fn anything_that_would_not_survive_as_one_host_line_is_refused() {
    for alias in ["acme/web\nProxyCommand evil", "acme/web 1", "-oProxyCommand=evil", "/web", "acme/wéb", ""] {
        assert_eq!(
            render(&[SshHost::new(alias, "203.0.113.10")], "root", ""),
            Err(SshConfigError::InvalidAlias(alias.into())),
            "{alias:?}"
        );
    }
}

#[test]
fn a_host_name_that_is_not_an_address_is_refused() {
    for address in ["evil.example", "203.0.113.10\nProxyCommand evil", "203.0.113", ""] {
        assert_eq!(
            render(&[SshHost::new("acme/web-1", address)], "root", ""),
            Err(SshConfigError::InvalidAddress { alias: "acme/web-1".into(), address: address.into() }),
            "{address:?}"
        );
    }
}

#[test]
fn accepts_ipv6() {
    render(&[SshHost::new("acme/web-1", "2001:db8::1")], "", "").unwrap();
}

#[test]
fn refuses_user_and_key_that_would_break_the_line() {
    assert_eq!(
        render(&hosts(), "root\nProxyCommand evil", ""),
        Err(SshConfigError::InvalidUser("root\nProxyCommand evil".into()))
    );
    assert_eq!(render(&hosts(), "deploy user", ""), Err(SshConfigError::InvalidUser("deploy user".into())));
    assert_eq!(render(&hosts(), "root", "~/my key"), Err(SshConfigError::InvalidIdentityFile("~/my key".into())));
}

#[test]
fn include_path_is_relative_inside_dot_ssh() {
    let home = Path::new("/home/jane");
    assert_eq!(include_path(&home.join(".ssh/rackbar"), home), "rackbar/config");
    assert_eq!(include_path(&home.join("dotfiles/ssh/rackbar"), home), "~/dotfiles/ssh/rackbar/config");
    assert_eq!(include_path(&home.join("My Files/ssh"), home), "\"~/My Files/ssh/config\"");
    assert_eq!(include_path(Path::new("/opt/ssh"), home), "/opt/ssh/config");
    // A sibling whose name merely starts like the home folder is not inside it.
    assert_eq!(include_path(Path::new("/home/janet/ssh"), home), "/home/janet/ssh/config");
    assert_eq!(include_directive(&home.join(".ssh/rackbar"), home), "Match all\nInclude rackbar/config");
}

#[test]
fn append_command_starts_with_a_newline_and_survives_odd_folder_names() {
    let home = Path::new("/home/jane");
    assert_eq!(
        append_command(&home.join(".ssh/rackbar"), home),
        r"printf '\nMatch all\nInclude rackbar/config\n' >> ~/.ssh/config"
    );
    assert_eq!(
        append_command(&home.join(".ssh/it's 100%"), home),
        r#"printf '\nMatch all\nInclude "it'\''s 100%%/config"\n' >> ~/.ssh/config"#
    );
}

#[test]
fn writes_mode_600_and_leaves_nothing_else_behind() {
    let folder = tempfile::tempdir().unwrap();
    let writer = SshConfigWriter::new(folder.path());

    assert_eq!(writer.write("Host a\n"), Ok(WriteOutcome::Written));
    assert_eq!(std::fs::read_to_string(writer.file_path()).unwrap(), "Host a\n");
    let mode = std::fs::metadata(writer.file_path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let entries: Vec<String> =
        std::fs::read_dir(folder.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(entries, ["config"]);
}

#[test]
fn an_unchanged_file_is_not_rewritten() {
    let folder = tempfile::tempdir().unwrap();
    let writer = SshConfigWriter::new(folder.path());
    assert_eq!(writer.write("Host a\n"), Ok(WriteOutcome::Written));
    assert_eq!(writer.write("Host a\n"), Ok(WriteOutcome::Unchanged));
    assert_eq!(writer.write("Host b\n"), Ok(WriteOutcome::Written));
    assert_eq!(std::fs::read_to_string(writer.file_path()).unwrap(), "Host b\n");
}

#[test]
fn refuses_to_read_an_oversized_file() {
    let folder = tempfile::tempdir().unwrap();
    let writer = SshConfigWriter::new(folder.path());
    std::fs::write(writer.file_path(), vec![0u8; SshConfigWriter::MAX_EXISTING + 1]).unwrap();
    assert_eq!(writer.write("Host a\n"), Err(SshConfigError::ExistingFileTooLarge));
}

#[test]
fn a_missing_folder_is_an_error_not_a_crash() {
    let writer = SshConfigWriter::new("/nonexistent/rackbar-test");
    assert!(matches!(writer.write("Host a\n"), Err(SshConfigError::WriteFailed(_))));
}
