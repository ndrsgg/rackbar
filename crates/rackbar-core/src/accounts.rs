//! Labels, the credentials filed under them, and the ssh namespace a label
//! becomes.
//!
//! A Hetzner Cloud token is scoped to one project and the API has no
//! `/projects`, so "all my projects" means one token per project. A label is
//! what they are grouped under: the heading in the list and the namespace in
//! the ssh config. One customer spread over three projects — or over two
//! providers — is one label, and `ssh acme/web-1` stops caring where a
//! machine came from.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    #[default]
    Hetzner,
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 1] = [ProviderKind::Hetzner];

    /// The name on the command line and in the keyring.
    pub fn id(self) -> &'static str {
        match self {
            ProviderKind::Hetzner => "hetzner",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ProviderKind::Hetzner => "Hetzner Cloud",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }
}

/// One token: the key it is stored under in the keyring, and whose it is.
/// The token itself is never in here.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Credential {
    pub key: String,
    #[serde(default)]
    pub provider: ProviderKind,
}

impl Credential {
    pub fn new(key: impl Into<String>, provider: ProviderKind) -> Self {
        Self { key: key.into(), provider }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub label: String,
    pub credentials: Vec<Credential>,
}

impl Account {
    pub fn new(label: impl Into<String>, credentials: Vec<Credential>) -> Self {
        Self { label: label.into(), credentials }
    }

    /// What this label becomes in front of the slash in `ssh label/server`.
    pub fn namespace(&self) -> String {
        ssh_namespace(&self.label)
    }
}

/// Operations on the list of accounts as it is kept in the config.
pub trait Accounts {
    /// Every credential, in the order the providers should be asked.
    fn all_credentials(&self) -> Vec<Credential>;
    fn label_for_key(&self, key: &str) -> String;
    fn account_labelled(&self, label: &str) -> Option<&Account>;
    /// A fresh keyring key for another credential under `label`. The first is
    /// the label itself; later ones count up from `label-2`.
    fn next_key(&self, label: &str) -> Option<String>;
    fn adding(&self, credential: Credential, label: &str) -> Vec<Account>;
    /// Dropping a label drops every credential under it, and its namespace.
    fn removing(&self, label: &str) -> Vec<Account>;
}

impl Accounts for [Account] {
    fn all_credentials(&self) -> Vec<Credential> {
        self.iter().flat_map(|account| account.credentials.iter().cloned()).collect()
    }

    fn label_for_key(&self, key: &str) -> String {
        self.iter()
            .find(|account| account.credentials.iter().any(|c| c.key == key))
            .map_or_else(|| key.to_string(), |account| account.label.clone())
    }

    fn account_labelled(&self, label: &str) -> Option<&Account> {
        let label = label.trim();
        self.iter().find(|account| account.label == label)
    }

    fn next_key(&self, label: &str) -> Option<String> {
        let name = label.trim();
        if name.is_empty() {
            return None;
        }
        let taken: Vec<String> = self.all_credentials().into_iter().map(|c| c.key).collect();
        if !taken.iter().any(|key| key == name) {
            return Some(name.to_string());
        }
        (2..1000).map(|n| format!("{name}-{n}")).find(|candidate| !taken.contains(candidate))
    }

    fn adding(&self, credential: Credential, label: &str) -> Vec<Account> {
        let name = label.trim();
        let mut next = self.to_vec();
        if name.is_empty() || credential.key.is_empty() {
            return next;
        }
        match next.iter_mut().find(|account| account.label == name) {
            Some(account) => {
                if !account.credentials.iter().any(|c| c.key == credential.key) {
                    account.credentials.push(credential);
                }
            }
            None => next.push(Account::new(name, vec![credential])),
        }
        next
    }

    fn removing(&self, label: &str) -> Vec<Account> {
        self.iter().filter(|account| account.label != label).cloned().collect()
    }
}

/// One name, not two: the label is what you call the project here and what
/// you ssh to. A label may carry spaces, capitals or a slash, an ssh `Host`
/// pattern had better not, so the namespace is derived rather than typed a
/// second time. `Zeta Produktion` becomes `zeta-produktion`.
pub fn ssh_namespace(label: &str) -> String {
    let mut alias = label.to_lowercase();
    // Fold the letters a German or French project name is likely to carry,
    // rather than dropping them and turning "Räume" into "r-ume".
    for (from, to) in ALIAS_FOLD {
        alias = alias.replace(from, to);
    }
    let mut folded = String::with_capacity(alias.len());
    let mut last_was_dash = false;
    for c in alias.chars() {
        // The slash separates namespace and server, so a slash inside a label
        // becomes a dash like any other foreign character.
        let kept = if is_alias_char(c) && c != '/' { c } else { '-' };
        if kept == '-' && last_was_dash {
            continue;
        }
        folded.push(kept);
        last_was_dash = kept == '-';
    }
    let trimmed = folded.trim_matches(|c| c == '-' || c == '.');
    if trimmed.is_empty() { "project".into() } else { trimmed.into() }
}

/// `namespace/server`, or just the server when there is no namespace.
pub fn ssh_alias(namespace: &str, server: &str) -> String {
    match (namespace.is_empty(), server.is_empty()) {
        (_, true) => String::new(),
        (true, false) => server.to_string(),
        (false, false) => format!("{namespace}/{server}"),
    }
}

const ALIAS_FOLD: [(&str, &str); 13] = [
    ("ä", "ae"),
    ("ö", "oe"),
    ("ü", "ue"),
    ("ß", "ss"),
    ("á", "a"),
    ("à", "a"),
    ("é", "e"),
    ("è", "e"),
    ("í", "i"),
    ("ó", "o"),
    ("ú", "u"),
    ("ñ", "n"),
    ("ç", "c"),
];

/// `[A-Za-z0-9._/-]`: what may stand in an ssh `Host` line Rackbar writes.
pub(crate) fn is_alias_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-')
}
