//! Self-update from signed releases (cargo-packager-updater).
//!
//! The app names where its update manifest lives and the public half of its signing
//! key ([`UpdateSource`]). The shell checks shortly after start and then every few
//! hours (unless turned off in Desktop settings), and on "Check now". An update found
//! is offered on the Desktop page; installing downloads it, verifies the signature,
//! saves the window state, and hands over to the installer, which closes the app,
//! updates it and starts it again.
//!
//! cargo-packager-updater is blocking, so every request runs on its own thread.

use std::time::Duration;

use cargo_packager_updater::{
    Config, Update, UpdaterBuilder, WindowsConfig, WindowsUpdateInstallMode, semver::Version,
};
use futures::channel::oneshot;
use veelume_kit::gpui::{App, AsyncApp};

use crate::{shell, shell_mut};

/// Where the app's updates come from.
#[derive(Clone, Copy, Debug)]
pub struct UpdateSource {
    /// The manifest URL, e.g. a GitHub release's `latest.json`.
    pub endpoint: &'static str,
    /// The public key (the `.pub` file's content). Empty: updates are off, as for a
    /// build made before a signing key existed.
    pub pubkey: &'static str,
}

/// How far the updater is.
#[derive(Clone, Debug, Default)]
pub enum UpdateState {
    /// Nothing checked yet this run.
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Box<Update>),
    Downloading,
    Failed(String),
}

impl UpdateState {
    pub fn busy(&self) -> bool {
        matches!(self, Self::Checking | Self::Downloading)
    }
}

/// How often a running app checks again.
const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// The first check waits until start-up is over.
const FIRST_CHECK: Duration = Duration::from_secs(10);

/// Whether this build can update itself.
pub fn enabled(cx: &App) -> bool {
    shell(cx)
        .spec
        .updates
        .is_some_and(|s| !s.pubkey.trim().is_empty() && !s.endpoint.is_empty())
}

pub fn state(cx: &App) -> UpdateState {
    shell(cx).update.clone()
}

fn set_state(state: UpdateState, cx: &mut App) {
    shell_mut(cx).update = state;
    cx.refresh_windows();
}

/// `--update-endpoint <url>`, honoured in test windows only: a local manifest to check
/// the updater's flow against. The public key is still the app's, so a manifest from
/// elsewhere cannot get anything installed that the app's key did not sign.
pub(crate) fn test_endpoint(cx: &App) -> Option<String> {
    let flags = &shell(cx).flags;
    flags
        .test_window
        .then(|| flags.value_of("--update-endpoint"))
        .flatten()
        .map(str::to_string)
}

/// The periodic check; runs for the life of the app.
pub(crate) fn start(cx: &mut App) {
    if !enabled(cx) {
        tracing::info!("updates are off in this build (no signing key)");
        return;
    }
    let first = if test_endpoint(cx).is_some() {
        Duration::ZERO
    } else {
        FIRST_CHECK
    };
    cx.spawn(async move |cx: &mut AsyncApp| {
        cx.background_executor().timer(first).await;
        loop {
            let wanted = cx.update(|cx| shell(cx).settings.desktop.check_for_updates);
            if wanted {
                cx.update(check);
            }
            cx.background_executor().timer(INTERVAL).await;
        }
    })
    .detach();
}

fn config(cx: &App) -> Option<(Version, Config)> {
    let shell = shell(cx);
    let source = shell.spec.updates?;
    let version = Version::parse(shell.spec.version).ok()?;
    let endpoint = test_endpoint(cx)
        .unwrap_or_else(|| source.endpoint.to_string())
        .parse()
        .ok()?;
    let config = Config {
        endpoints: vec![endpoint],
        pubkey: source.pubkey.trim().to_string(),
        windows: Some(WindowsConfig {
            installer_args: None,
            install_mode: Some(WindowsUpdateInstallMode::Passive),
        }),
    };
    Some((version, config))
}

/// Run `work` on a thread of its own and await its result.
async fn on_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (done, result) = oneshot::channel();
    std::thread::Builder::new()
        .name("updater".into())
        .spawn(move || {
            let _ = done.send(work());
        })
        .ok()?;
    result.await.ok()
}

/// Ask the manifest whether a newer version exists.
pub fn check(cx: &mut App) {
    if shell(cx).update.busy() {
        return;
    }
    let Some((version, config)) = config(cx) else {
        return;
    };
    set_state(UpdateState::Checking, cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        let found = on_thread(move || {
            UpdaterBuilder::new(version, config)
                .timeout(Duration::from_secs(30))
                .build()?
                .check()
        })
        .await;
        let state = match found {
            Some(Ok(Some(update))) => {
                tracing::info!(version = %update.version, "update available");
                UpdateState::Available(Box::new(update))
            }
            Some(Ok(None)) => UpdateState::UpToDate,
            Some(Err(error)) => {
                tracing::warn!(%error, "update check failed");
                UpdateState::Failed(error.to_string())
            }
            None => UpdateState::Failed("the update check stopped".into()),
        };
        cx.update(|cx| set_state(state, cx));
    })
    .detach();
}

/// Download, verify and install the update found; the app exits on success.
pub fn install(cx: &mut App) {
    let UpdateState::Available(update) = state(cx) else {
        return;
    };
    set_state(UpdateState::Downloading, cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        let fetch = update.clone();
        let bytes = on_thread(move || fetch.download()).await;
        match bytes {
            Some(Ok(bytes)) => cx.update(|cx| {
                tracing::info!(version = %update.version, "installing update");
                crate::prepare_exit(cx);
                // Starts the installer and exits this process.
                if let Err(error) = update.install(bytes) {
                    tracing::error!(%error, "could not start the installer");
                    set_state(UpdateState::Failed(error.to_string()), cx);
                }
            }),
            Some(Err(error)) => {
                tracing::warn!(%error, "update download failed");
                cx.update(|cx| set_state(UpdateState::Failed(error.to_string()), cx));
            }
            None => {
                cx.update(|cx| set_state(UpdateState::Failed("the download stopped".into()), cx))
            }
        }
    })
    .detach();
}
