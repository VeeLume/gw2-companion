//! `cargo xtask lifecycle`: the shell's window lifecycle, checked on the real app.
//!
//! Builds the app, starts it as an isolated test window driven by `--control` (see
//! veelume-shell's `control` module) and checks that closing to the tray and reopening
//! work under both tray policies: "Keep state" reopens on the kept views, "Release all"
//! on new ones. Needs a desktop session, so it is not part of `cargo test`. The test
//! window opens on the monitor `VEELUME_TEST_DISPLAY` names (see veelume_kit::dev).

use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail};

use crate::workspace_root;

pub fn run() -> Result<()> {
    let status = Command::new("cargo")
        .args(["build", "-p", "gw2-companion"])
        .current_dir(workspace_root())
        .status()?;
    if !status.success() {
        bail!("the build failed");
    }
    let mut app = Command::new(workspace_root().join("target/debug/gw2-companion.exe"))
        .args(["--control", "--test-window"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("starting the app")?;
    let result = drive(&mut app);
    let _ = app.kill();
    let _ = app.wait();
    result
}

fn drive(app: &mut std::process::Child) -> Result<()> {
    let mut input = app.stdin.take().context("no stdin")?;
    let mut lines = BufReader::new(app.stdout.take().context("no stdout")?).lines();
    let mut reply = || -> Result<String> {
        loop {
            let line = lines.next().context("the app exited")??;
            if let Some(reply) = line.strip_prefix("[shell] ") {
                if reply.starts_with("error") {
                    bail!("the app reported: {reply}");
                }
                return Ok(reply.to_string());
            }
        }
    };
    let ready = reply()?;
    if ready != "ready" {
        bail!("expected `ready`, got `{ready}`");
    }
    let mut step = |name: &str| -> Result<String> {
        writeln!(input, "{name}")?;
        input.flush()?;
        let answer = reply()?;
        if !answer.starts_with(name) {
            bail!("sent `{name}`, got `{answer}`");
        }
        Ok(answer)
    };
    for (policy, expected) in [("keep", "kept"), ("release", "new")] {
        step(policy)?;
        step("close")?;
        let opened = step("open")?;
        if !opened.ends_with(expected) {
            bail!("{policy}: reopening gave `{opened}`, expected the views to be {expected}");
        }
        println!("[xtask] {policy}: close and reopen ok ({opened})");
    }
    writeln!(input, "quit")?;
    println!("[xtask] lifecycle ok");
    Ok(())
}
