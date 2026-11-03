//! Everything Rackbar knows that is not a user interface: the providers'
//! APIs, the merge of several credentials under one label, and the ssh config
//! it writes.

pub mod accounts;
pub mod fleet;
pub mod http;
pub mod model;
pub mod providers;
pub mod ssh;
pub mod state;

pub use accounts::{Account, Accounts, Credential, ProviderKind, ssh_alias, ssh_namespace};
pub use model::{Detail, DetailValue, FetchFailure, KeyFetch, Project, ProjectData, Server, Storage, Tone, Volume};
pub use providers::{Provider, Providers};
