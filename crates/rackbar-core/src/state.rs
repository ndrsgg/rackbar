//! What the engine hands to every frontend: the DMS plugin, a bar module, the
//! `--json` output. Versioned, because a frontend installed separately may be
//! older or newer than the engine.

use serde::Serialize;

use crate::model::Project;

pub const STATE_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub version: u32,
    /// Seconds since the epoch of the last refresh.
    pub updated_at: u64,
    pub demo: bool,
    pub projects: Vec<Project>,
}

impl State {
    pub fn new(projects: Vec<Project>, updated_at: u64, demo: bool) -> Self {
        Self { version: STATE_VERSION, updated_at, demo, projects }
    }
}
