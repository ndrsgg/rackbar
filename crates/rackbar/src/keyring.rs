//! Tokens in the Secret Service — gnome-keyring, KeePassXC, KWallet's
//! bridge — one item per key.
//!
//! The token goes nowhere else: not into the config, not onto a command line,
//! not over Rackbar's socket, not into a log. Only the providers' HTTP
//! requests carry it.

use std::collections::HashMap;

use anyhow::{Context, Result};
use rackbar_core::{Credential, ProviderKind};

use crate::paths::Paths;

pub struct Keyring {
    inner: oo7::Keyring,
    application: String,
}

impl Keyring {
    pub async fn open(paths: &Paths) -> Result<Self> {
        let inner = oo7::Keyring::new()
            .await
            .context("cannot reach the keyring — is a Secret Service (gnome-keyring, KeePassXC) running?")?;
        Ok(Self { inner, application: paths.keyring_application() })
    }

    fn attributes<'a>(&'a self, key: &'a str) -> HashMap<&'a str, &'a str> {
        HashMap::from([("application", self.application.as_str()), ("key", key)])
    }

    pub async fn token(&self, key: &str) -> Result<Option<String>> {
        let items = self.inner.search_items(&self.attributes(key)).await.context("cannot search the keyring")?;
        let Some(item) = items.first() else { return Ok(None) };
        if item.is_locked().await.unwrap_or(false) {
            item.unlock().await.context("the keyring is locked")?;
        }
        let secret = item.secret().await.context("cannot read from the keyring")?;
        Ok(String::from_utf8(secret.to_vec()).ok())
    }

    pub async fn store(&self, credential: &Credential, label: &str, token: &str) -> Result<()> {
        let mut attributes = self.attributes(&credential.key);
        attributes.insert("provider", credential.provider.id());
        let name = format!("Rackbar – {} ({label})", credential.provider.display_name());
        self.inner.unlock().await.context("the keyring is locked")?;
        self.inner.create_item(&name, &attributes, token, true).await.context("cannot write to the keyring")
    }

    pub async fn remove(&self, key: &str) -> Result<()> {
        self.inner.delete(&self.attributes(key)).await.context("cannot delete from the keyring")
    }

    /// Every credential with its token, or `None` where the keyring has none.
    pub async fn tokens(&self, credentials: Vec<Credential>) -> Result<Vec<(Credential, Option<String>)>> {
        let mut out = Vec::with_capacity(credentials.len());
        for credential in credentials {
            let token = self.token(&credential.key).await?;
            out.push((credential, token));
        }
        Ok(out)
    }
}

pub fn provider_from_arg(id: &str) -> Result<ProviderKind> {
    ProviderKind::from_id(id).with_context(|| {
        let known: Vec<&str> = ProviderKind::ALL.iter().map(|k| k.id()).collect();
        format!("unknown provider {id:?}; known: {}", known.join(", "))
    })
}
