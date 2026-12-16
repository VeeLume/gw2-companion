//! `cargo xtask ci`: what CI checks, run here first, where the build is already warm.
//!
//! Format, clippy (warnings are errors) and the tests, which include the boundaries and
//! the tropes. Every step runs even after one fails, so one run shows everything; the
//! task fails if any did. Run it before pushing: CI is the last check, not the loop.

use std::process::Command;
use std::time::Instant;

use anyhow::{Result, bail};

use crate::workspace_root;

const STEPS: &[(&str, &[&str])] = &[
    ("format", &["fmt", "--all", "--", "--check"]),
    (
        "clippy",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
    ),
    ("tests", &["test", "--workspace", "--locked"]),
];

pub fn run() -> Result<()> {
    let mut failed = Vec::new();
    let mut report = Vec::new();
    for (name, args) in STEPS {
        println!("[xtask] {name}: cargo {}", args.join(" "));
        let started = Instant::now();
        let ok = Command::new(env!("CARGO"))
            .args(*args)
            .current_dir(workspace_root())
            .status()?
            .success();
        let took = started.elapsed().as_secs_f64();
        report.push(format!(
            "{name:<7} {} in {took:.0} s",
            if ok { "ok" } else { "FAILED" }
        ));
        if !ok {
            failed.push(*name);
        }
    }
    println!();
    for line in &report {
        println!("[xtask] {line}");
    }
    if failed.is_empty() {
        Ok(())
    } else {
        bail!("failed: {}", failed.join(", "))
    }
}
