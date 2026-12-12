//! `rackbar --version` names the commit it was built from, so a test always
//! knows which build it is looking at: `0.1.0 (8425813)`, `0.1.0 (8425813,
//! dirty)`. A package build without `.git` passes `RACKBAR_GIT_COMMIT`.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?.trim().to_string();
    output.status.success().then_some(text)
}

fn main() {
    println!("cargo:rerun-if-env-changed=RACKBAR_GIT_COMMIT");
    let package = env!("CARGO_PKG_VERSION");

    let (commit, dirty) = match std::env::var("RACKBAR_GIT_COMMIT").ok().filter(|c| !c.is_empty()) {
        Some(commit) => (Some(commit), false),
        None => {
            if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
                println!("cargo:rerun-if-changed={dir}/HEAD");
                println!("cargo:rerun-if-changed={dir}/index");
            }
            let commit = git(&["rev-parse", "--short=7", "HEAD"]);
            let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
            (commit, dirty)
        }
    };
    let version = match commit {
        Some(commit) if dirty => format!("{package} ({commit}, dirty)"),
        Some(commit) => format!("{package} ({commit})"),
        None => package.to_string(),
    };
    println!("cargo:rustc-env=RACKBAR_VERSION={version}");
}
