use rackbar_core::{Account, Accounts, Credential, ProviderKind, ssh_alias, ssh_namespace};

fn hetzner(key: &str) -> Credential {
    Credential::new(key, ProviderKind::Hetzner)
}

#[test]
fn a_label_folds_into_an_ssh_namespace() {
    for (label, expected) in [
        ("acme", "acme"),
        ("K8S", "k8s"),
        ("Zeta Produktion", "zeta-produktion"),
        ("kunde/alt", "kunde-alt"),
        ("Räume", "raeume"),
        ("Zürich", "zuerich"),
        ("  --x--  ", "x"),
        ("a -- b", "a-b"),
        ("", "project"),
        ("🙂", "project"),
    ] {
        assert_eq!(ssh_namespace(label), expected, "{label:?}");
    }
}

#[test]
fn alias_joins_namespace_and_server() {
    assert_eq!(ssh_alias("acme", "web-1"), "acme/web-1");
    assert_eq!(ssh_alias("", "web-1"), "web-1");
    assert_eq!(ssh_alias("acme", ""), "");
}

#[test]
fn first_key_is_the_label_and_later_ones_count_up() {
    let mut accounts: Vec<Account> = vec![];
    assert_eq!(accounts.next_key("acme").as_deref(), Some("acme"));
    accounts = accounts.adding(hetzner("acme"), "acme");
    assert_eq!(accounts.next_key("acme").as_deref(), Some("acme-2"));
    accounts = accounts.adding(hetzner("acme-2"), "acme");
    assert_eq!(accounts.next_key("acme").as_deref(), Some("acme-3"));
    assert_eq!(accounts.next_key("  "), None);
}

#[test]
fn a_second_credential_joins_its_label() {
    let accounts = [Account::new("acme", vec![hetzner("acme")])]
        .adding(hetzner("acme-2"), "acme")
        .adding(hetzner("staging"), "staging");
    assert_eq!(
        accounts,
        vec![
            Account::new("acme", vec![hetzner("acme"), hetzner("acme-2")]),
            Account::new("staging", vec![hetzner("staging")]),
        ]
    );
    let keys: Vec<String> = accounts.all_credentials().into_iter().map(|c| c.key).collect();
    assert_eq!(keys, ["acme", "acme-2", "staging"]);
    assert_eq!(accounts.label_for_key("acme-2"), "acme");
    assert_eq!(accounts.label_for_key("unknown"), "unknown");
}

#[test]
fn removing_a_label_takes_every_credential() {
    let accounts = [
        Account::new("acme", vec![hetzner("acme"), hetzner("acme-2")]),
        Account::new("staging", vec![hetzner("staging")]),
    ];
    assert_eq!(accounts.removing("acme"), vec![Account::new("staging", vec![hetzner("staging")])]);
}

#[test]
fn a_config_without_a_provider_reads_as_hetzner() {
    let account: Account = serde_json::from_str(r#"{"label":"acme","credentials":[{"key":"acme"}]}"#).unwrap();
    assert_eq!(account.credentials, vec![hetzner("acme")]);
}
