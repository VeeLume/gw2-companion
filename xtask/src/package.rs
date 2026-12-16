//! `cargo xtask package`: the NSIS installer, its signature and the update manifest.
//!
//! cargo-packager (0.11.8, `cargo install cargo-packager --version 0.11.8 --locked`)
//! builds the per-user installer configured in `app/Cargo.toml`, and signs it when
//! `CARGO_PACKAGER_SIGN_PRIVATE_KEY` (the key itself or a path to it) and
//! `CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD` are set. This task then puts what a
//! release publishes into `target/dist/`:
//!
//! - `gw2-companion_<version>_x64-setup.exe` and its `.sig` (named after the crate, so
//!   no space reaches the URL: GitHub would turn it into a dot);
//! - `latest.json`, the manifest the app's updater reads from the latest release.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result, bail};
use serde_json::json;

use crate::workspace_root;

const REPOSITORY: &str = "VeeLume/gw2-companion";
const ASSET: &str = "gw2-companion";

pub fn run(args: &[String]) -> Result<()> {
    let require_signature = args.iter().any(|a| a == "--require-signature");
    let root = workspace_root();
    let version = app_version()?;
    let signing =
        std::env::var_os("CARGO_PACKAGER_SIGN_PRIVATE_KEY").is_some_and(|k| !k.is_empty());
    if !signing {
        if require_signature {
            bail!("CARGO_PACKAGER_SIGN_PRIVATE_KEY is not set: a release must be signed");
        }
        eprintln!(
            "[xtask] no signing key set: the installer is built unsigned and no manifest is written"
        );
    }
    if signing
        && fs::read_to_string(root.join("app/updater.pub"))
            .unwrap_or_default()
            .trim()
            .is_empty()
    {
        bail!("app/updater.pub is empty: the app would not accept its own updates");
    }

    let status = Command::new("cargo")
        .args(["packager", "-p", "gw2-companion", "--release", "--formats", "nsis"])
        .current_dir(&root)
        .status()
        .context("cargo-packager is not installed (cargo install cargo-packager --version 0.11.8 --locked)")?;
    if !status.success() {
        bail!("cargo packager failed: {status}");
    }

    let built = root.join(format!("target/release/{ASSET}_{version}_x64-setup.exe"));
    let dist = root.join("target/dist");
    if dist.exists() {
        fs::remove_dir_all(&dist)?;
    }
    fs::create_dir_all(&dist)?;
    let installer = format!("{ASSET}_{version}_x64-setup.exe");
    copy(&built, &dist.join(&installer))?;
    if signing {
        let signature =
            fs::read_to_string(with_sig(&built)).context("the installer was not signed")?;
        fs::write(dist.join(format!("{installer}.sig")), &signature)?;
        let manifest = json!({
            "version": version,
            "pub_date": rfc3339_now(),
            "platforms": {
                "windows-x86_64": {
                    "url": format!("https://github.com/{REPOSITORY}/releases/download/v{version}/{installer}"),
                    "signature": signature.trim(),
                    "format": "nsis",
                }
            }
        });
        fs::write(
            dist.join("latest.json"),
            serde_json::to_string_pretty(&manifest)? + "\n",
        )?;
    }
    println!("[xtask] {} ready:", dist.display());
    for entry in fs::read_dir(&dist)? {
        println!("  {}", entry?.file_name().to_string_lossy());
    }
    Ok(())
}

fn with_sig(path: &Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".sig");
    name.into()
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to).with_context(|| format!("copying {}", from.display()))?;
    Ok(())
}

/// The app's version, from `cargo metadata`.
pub fn app_version() -> Result<String> {
    let output = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(workspace_root())
        .output()?;
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    metadata["packages"]
        .as_array()
        .and_then(|packages| packages.iter().find(|p| p["name"] == "gw2-companion"))
        .and_then(|p| p["version"].as_str())
        .map(str::to_string)
        .context("gw2-companion is not in the workspace")
}

/// Now, as RFC 3339 in UTC (`2026-12-14T19:08:04Z`).
fn rfc3339_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn rfc3339_looks_right() {
        let now = super::rfc3339_now();
        assert_eq!(now.len(), 20, "{now}");
        assert!(now.starts_with("20") && now.ends_with('Z'), "{now}");
    }
}
