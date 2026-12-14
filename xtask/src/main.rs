//! `cargo xtask <task>`: the workspace's own tooling, in Rust so it runs wherever cargo does.
//!
//! - `boundaries`: check the crate boundaries (see [`boundaries`]).
//! - `measure [rounds]`: the GPUI app's tray cycle (start, close to tray, reopen) under
//!   both tray policies, from a release build; see `xtask/bench/gpui-tray.mjs`.
//! - `measure-tauri <exe> [rounds]`: the same for the Tauri baseline build (the app is
//!   gone; the script stays so the baseline can be re-run from a kept build).
//!
//! - `package [--require-signature]`: the installer, its signature and `latest.json` in
//!   `target/dist/` (see [`package`]).
//! - `version`: print the app's version (the release workflow checks the tag with it).

mod boundaries;
mod package;

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, bail};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("boundaries") => boundaries::check(),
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
        Some("measure-tauri") => {
            let exe = args
                .get(1)
                .context("usage: cargo xtask measure-tauri <exe> [rounds]")?;
            node(
                "tauri-tray.mjs",
                &[exe.as_str(), args.get(2).map_or("3", String::as_str)],
            )
        }
        _ => {
            eprintln!(
                "usage: cargo xtask <boundaries | package [--require-signature] | version | measure [rounds] | measure-tauri <exe> [rounds]>"
            );
            bail!("no task given")
        }
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits in the workspace")
        .to_path_buf()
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
