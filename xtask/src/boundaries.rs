//! The crate boundaries, checked against `cargo metadata`:
//!
//! - the app reaches GPUI only through veelume-kit (no direct gpui dependency), and its
//!   data only through gw2-core (no gw2-db, no gw2-mystic-forge, no gw2-wiki-data);
//! - veelume-kit and veelume-shell know nothing about GW2, and the kit depends on no
//!   other workspace crate, so both split into their own repo unchanged;
//! - gw2-core has no UI.

use anyhow::{Context as _, Result, bail};
use serde_json::Value;
use std::process::Command;

const GPUI: &[&str] = &[
    "gpui",
    "gpui-kit",
    "gpui_platform",
    "gpui-component",
    "gpui-base",
];

struct Rule {
    package: &'static str,
    forbidden: fn(&str) -> bool,
    why: &'static str,
}

const RULES: &[Rule] = &[
    Rule {
        package: "gw2-companion",
        forbidden: |dep| {
            GPUI.contains(&dep) || matches!(dep, "gw2-db" | "gw2-mystic-forge" | "gw2-wiki-data")
        },
        why: "the app reaches GPUI only through veelume_kit::gpui and its data only through gw2-core",
    },
    Rule {
        package: "veelume-kit",
        forbidden: |dep| dep.starts_with("gw2") || dep.starts_with("veelume-"),
        why: "the kit knows no app and no other workspace crate (it splits out unchanged)",
    },
    Rule {
        package: "veelume-shell",
        forbidden: |dep| {
            dep.starts_with("gw2")
                || (dep.starts_with("veelume-") && dep != "veelume-kit")
                || GPUI.contains(&dep)
        },
        why: "the shell knows no app and reaches GPUI only through veelume-kit",
    },
    Rule {
        package: "gw2-core",
        forbidden: |dep| GPUI.contains(&dep) || dep.starts_with("veelume-"),
        why: "core has no UI",
    },
];

pub fn check() -> Result<()> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .context("cargo metadata")?;
    if !output.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let packages = metadata["packages"].as_array().context("no packages")?;

    let mut broken = Vec::new();
    for rule in RULES {
        let package = packages
            .iter()
            .find(|p| p["name"] == rule.package)
            .with_context(|| format!("{} is not in the workspace", rule.package))?;
        for dep in package["dependencies"].as_array().into_iter().flatten() {
            // Dev-dependencies count too: a test that needs GPUI belongs in a crate that may have it.
            let name = dep["name"].as_str().unwrap_or_default();
            if (rule.forbidden)(name) {
                broken.push(format!("{} depends on {name}: {}", rule.package, rule.why));
            }
        }
    }
    if broken.is_empty() {
        println!("boundaries hold ({} rules)", RULES.len());
        Ok(())
    } else {
        for line in &broken {
            eprintln!("boundary broken: {line}");
        }
        bail!("{} boundary violation(s)", broken.len())
    }
}

#[cfg(test)]
mod tests {
    /// So `cargo test` (and CI) checks the boundaries too.
    #[test]
    fn the_boundaries_hold() {
        super::check().unwrap();
    }
}
