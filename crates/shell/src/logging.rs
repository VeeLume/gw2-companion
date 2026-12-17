//! Logging: a daily file under the logs directory (seven kept), stderr in debug
//! builds, panics logged. The level is `info`, or `debug` with the user's Detailed
//! logging setting, switched while the app runs; `RUST_LOG` overrides both.
//!
//! A panic also leaves a marker beside the log files (not in test and control runs),
//! so the next start can say the app closed unexpectedly and point to the log.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{
    EnvFilter, Layer as _, Registry, layer::SubscriberExt as _, reload,
    util::SubscriberInitExt as _,
};

static GUARD: OnceLock<WorkerGuard> = OnceLock::new();
static LEVEL: OnceLock<reload::Handle<EnvFilter, Registry>> = OnceLock::new();

/// The marker a panic leaves in the logs directory: the panic's text.
const CRASH_FILE: &str = "last-run-crashed.txt";

/// Libraries that say too much at `debug` for a user's log: they stay at `info`.
const QUIET: &[&str] = &[
    "h2",
    "hyper",
    "hyper_util",
    "reqwest",
    "rustls",
    "mio",
    "tokio",
    "naga",
    "wgpu_core",
    "wgpu_hal",
    "cosmic_text",
    "usvg",
];

/// The filter: `RUST_LOG` if set, else `info`, or `debug` (with [`QUIET`] at `info`)
/// when `detailed`.
fn filter(detailed: bool) -> EnvFilter {
    if let Ok(filter) = EnvFilter::try_from_default_env() {
        return filter;
    }
    EnvFilter::new(directives(detailed))
}

fn directives(detailed: bool) -> String {
    if !detailed {
        return "info".into();
    }
    std::iter::once("debug".to_string())
        .chain(QUIET.iter().map(|target| format!("{target}=info")))
        .collect::<Vec<_>>()
        .join(",")
}

/// Start logging to `dir`. `persist` is false for test and control runs: their
/// panics leave no marker for the user's next start.
pub fn init(dir: &Path, name: &str, detailed: bool, persist: bool) {
    let appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix(name)
        .filename_suffix("log")
        .max_log_files(7)
        .build(dir);
    let file = match appender {
        Ok(appender) => {
            let (writer, guard) = tracing_appender::non_blocking(appender);
            let _ = GUARD.set(guard);
            Some(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(writer),
            )
        }
        Err(error) => {
            eprintln!("[shell] no log file in {}: {error}", dir.display());
            None
        }
    };
    let (level, handle) = reload::Layer::new(filter(detailed));
    let _ = LEVEL.set(handle);
    let stderr = cfg!(debug_assertions)
        .then(|| tracing_subscriber::fmt::layer().with_writer(std::io::stderr));
    let _ = tracing_subscriber::registry()
        .with(level)
        .with(file.map(|layer| layer.boxed()))
        .with(stderr.map(|layer| layer.boxed()))
        .try_init();

    let marker = persist.then(|| crash_file(dir));
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "panic");
        if let Some(marker) = &marker {
            let _ = std::fs::write(marker, info.to_string());
        }
        default_hook(info);
    }));
}

/// Switch between `info` and `debug` while the app runs (`RUST_LOG`, if set, stays).
pub fn set_detailed(detailed: bool) {
    let Some(handle) = LEVEL.get() else { return };
    if let Err(error) = handle.reload(filter(detailed)) {
        tracing::warn!(%error, "could not change the log level");
        return;
    }
    tracing::info!(detailed, "log level changed");
}

fn crash_file(dir: &Path) -> PathBuf {
    dir.join(CRASH_FILE)
}

/// What the last run's panic said, if it ended in one; the marker is removed, so the
/// next start says it once.
pub fn take_crash(dir: &Path) -> Option<String> {
    let marker = crash_file(dir);
    let text = std::fs::read_to_string(&marker).ok()?;
    if let Err(error) = std::fs::remove_file(&marker) {
        tracing::warn!(%error, "could not remove the crash marker");
    }
    Some(text)
}

/// Show `dir` in the file manager.
pub fn open_folder(dir: &Path) {
    if let Err(error) = std::fs::create_dir_all(dir) {
        tracing::warn!(%error, dir = %dir.display(), "no log folder");
    }
    // Explorer's exit code says nothing about whether it opened the folder.
    if let Err(error) = std::process::Command::new("explorer").arg(dir).spawn() {
        tracing::error!(%error, dir = %dir.display(), "could not open the folder");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detailed_logging_is_debug_with_chatty_libraries_kept_at_info() {
        assert_eq!(directives(false), "info");
        let detailed = directives(true);
        assert!(detailed.starts_with("debug,"), "{detailed}");
        assert!(detailed.contains("hyper=info"), "{detailed}");
        // Every directive parses.
        EnvFilter::try_new(&detailed).unwrap();
    }

    #[test]
    fn a_crash_marker_is_read_once() {
        let dir = std::env::temp_dir().join(format!("shell-crash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(take_crash(&dir), None);
        std::fs::write(crash_file(&dir), "panicked at src/main.rs:1:1").unwrap();
        assert_eq!(
            take_crash(&dir).as_deref(),
            Some("panicked at src/main.rs:1:1")
        );
        assert_eq!(take_crash(&dir), None, "a second start says nothing");
        std::fs::remove_dir_all(&dir).ok();
    }
}
