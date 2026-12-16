//! `cargo xtask <task>`: the workspace's own tooling, in Rust so it runs wherever cargo does.
//!
//! - `ci`: format, clippy and tests, as CI runs them; run it before pushing (see [`ci`]).
//! - `boundaries`: check the crate boundaries (see [`boundaries`]).
//! - `measure [rounds]`: the GPUI app's tray cycle (start, close to tray, reopen) under
//!   both tray policies, from a release build; see `xtask/bench/gpui-tray.mjs`.
//! - `tropes`: refuse machine-written text habits in UI strings (see [`tropes`]).
//! - `lifecycle`: close to the tray and reopen under both tray policies, checked (see
//!   [`lifecycle`]).
//! - `package [--require-signature]`: the installer, its signature and `latest.json` in
//!   `target/dist/` (see [`package`]).
//! - `version`: print the app's version (the release workflow checks the tag with it).

mod boundaries;
mod ci;
mod lifecycle;
mod package;
mod tropes;

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, bail};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("ci") => ci::run(),
        Some("boundaries") => boundaries::check(),
        Some("lifecycle") => lifecycle::run(),
        Some("tropes") => tropes::check(),
        Some("package") => package::run(&args[1..]),
        Some("version") => {
            println!("{}", package::app_version()?);
            Ok(())
        }
        Some("measure") => {
            let rounds = args.get(1).map_or("3", String::as_str);
            let status = Command::new("cargo")
                .args(["build", "--release", "-p", "gw2-companion"])
                .current_dir(workspace_root())
                .status()?;
            if !status.success() {
                bail!("the release build failed");
            }
            let exe = workspace_root().join("target/release/gw2-companion.exe");
            node("gpui-tray.mjs", &[&exe.to_string_lossy(), rounds])
        }
        _ => {
            eprintln!(
                "usage: cargo xtask <ci | boundaries | tropes | lifecycle | package [--require-signature] | version | measure [rounds]>"
            );
            bail!("no task given")
        }
    }
}

/// The workspace the task runs on: the one around the current directory (the nearest
/// `Cargo.toml` with a `[workspace]` table, walking up), so a binary built from another
/// checkout (a target directory shared between worktrees) still works on this one;
/// else the one xtask was built in.
fn workspace_root() -> PathBuf {
    std::env::current_dir()
        .ok()
        .and_then(|dir| find_workspace(&dir))
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("xtask sits in the workspace")
                .to_path_buf()
        })
}

/// The nearest directory from `start` up whose `Cargo.toml` has a `[workspace]` table.
fn find_workspace(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|dir| {
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
        manifest
            .lines()
            .any(|line| line.trim() == "[workspace]")
            .then(|| dir.to_path_buf())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workspace_is_found_from_the_current_directory() {
        let root = std::env::temp_dir().join(format!("xtask-workspace-{}", std::process::id()));
        let member = root.join("crates/member/src");
        std::fs::create_dir_all(&member).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates/member/Cargo.toml"),
            "[package]\nname = \"member\"\n",
        )
        .unwrap();
        let found = find_workspace(&member);
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(found, Some(root));
    }

    #[test]
    fn this_workspace_is_found_from_xtask() {
        let xtask = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(find_workspace(xtask).as_deref(), xtask.parent());
    }
}

/// Run one of the bench scripts in `xtask/bench` with node.
fn node(script: &str, args: &[&str]) -> Result<()> {
    let path = workspace_root().join("xtask/bench").join(script);
    let status = Command::new("node")
        .arg(&path)
        .args(args)
        .status()
        .context("node is not on PATH")?;
    if !status.success() {
        bail!("{script} failed: {status}");
    }
    Ok(())
}
