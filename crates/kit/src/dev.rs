//! Seeing an app without a person clicking: a test window that never disturbs the
//! desktop, and snapshots of a window's own pixels.
//!
//! Flags every kit-based binary understands (see [`DevFlags::from_args`]):
//! - `--test-window`: a normal framed window that fills the test monitor, stays on top
//!   and never takes focus. Never `window.activate_window()` or `Window::resize` in this
//!   mode: GPUI's Windows backend activates the window in both. The test monitor is the
//!   one holding the point in the `VEELUME_TEST_DISPLAY` environment variable (`x,y` in
//!   logical pixels); without it, the first monitor that is not the primary one.
//! - `--snapshot <file.png>`: implies `--test-window`; renders the window's own scene
//!   to a PNG and quits. Needs the `snapshot` feature (gpui's `test-support`), so a
//!   release build never carries it. The screen is never captured.
//! - `--snapshot-delay <ms>`: how long to wait before the snapshot (default 1300), for
//!   screens that load data first.
//! - `--scheme light|dark`, `--density comfortable|compact`: appearance overrides.
//! - `--locale <tag>`: the language to start in (`de`, `en-US`), for snapshots of a
//!   translation; the app applies it ([`crate::l10n::set_locale`]).
//! - `--width <px>`, `--height <px>`: a test window's content size in logical pixels
//!   (a phone's 390 x 844, say) instead of the whole monitor; either alone keeps the
//!   monitor's other dimension. The window sits at the monitor's top-left corner.

use std::path::PathBuf;
use std::time::Duration;

use crate::gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Pixels, Point, Window, WindowBounds,
    WindowKind, WindowOptions, point, px,
};
use crate::{ColorScheme, Density};

/// Flags shared by every kit-based binary.
#[derive(Clone, Debug, Default)]
pub struct DevFlags {
    pub test_window: bool,
    pub snapshot: Option<PathBuf>,
    pub snapshot_delay: Option<u64>,
    pub scheme: Option<ColorScheme>,
    pub density: Option<Density>,
    /// `--width` / `--height`: a test window's content size, logical pixels.
    pub width: Option<Pixels>,
    pub height: Option<Pixels>,
    /// `--locale <tag>`: the language to start in.
    pub locale: Option<crate::l10n::Locale>,
    /// Anything the kit did not recognise, in order, for the app or shell to read.
    pub rest: Vec<String>,
}

impl DevFlags {
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Self {
        let mut flags = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--test-window" => flags.test_window = true,
                "--snapshot" => {
                    flags.snapshot = args.next().map(PathBuf::from);
                    flags.test_window = true;
                }
                "--snapshot-delay" => {
                    flags.snapshot_delay = args.next().and_then(|v| v.parse().ok())
                }
                "--scheme" => {
                    flags.scheme = match args.next().as_deref() {
                        Some("light") => Some(ColorScheme::Light),
                        Some("dark") => Some(ColorScheme::Dark),
                        _ => Some(ColorScheme::System),
                    }
                }
                "--density" => {
                    flags.density = match args.next().as_deref() {
                        Some("comfortable") => Some(Density::Comfortable),
                        Some("compact") => Some(Density::Compact),
                        _ => Some(Density::default()),
                    }
                }
                "--width" => flags.width = args.next().and_then(|v| v.parse().ok()).map(px),
                "--height" => flags.height = args.next().and_then(|v| v.parse().ok()).map(px),
                "--locale" => {
                    flags.locale = args
                        .next()
                        .and_then(|tag| crate::l10n::Locale::from_tag(&tag))
                }
                _ => flags.rest.push(arg),
            }
        }
        flags
    }

    /// The value after `name` among the unrecognised arguments, e.g. `--route settings`.
    pub fn value_of(&self, name: &str) -> Option<&str> {
        self.rest
            .iter()
            .position(|a| a == name)
            .and_then(|i| self.rest.get(i + 1))
            .map(String::as_str)
    }
}

/// The point `VEELUME_TEST_DISPLAY` names, if set and well-formed.
fn test_position() -> Option<Point<Pixels>> {
    let configured = std::env::var("VEELUME_TEST_DISPLAY").ok()?;
    parse_point(&configured).or_else(|| {
        tracing::warn!(%configured, "VEELUME_TEST_DISPLAY is not `x,y`");
        None
    })
}

fn parse_point(text: &str) -> Option<Point<Pixels>> {
    let (x, y) = text.split_once(',')?;
    Some(point(
        px(x.trim().parse().ok()?),
        px(y.trim().parse().ok()?),
    ))
}

/// Make `options` open a test window: topmost, unfocused, on the test monitor, filling
/// it unless the flags set a size.
pub fn test_window_options(
    mut options: WindowOptions,
    flags: &DevFlags,
    cx: &App,
) -> WindowOptions {
    // GPUI checks bounds against the window's display (the primary one unless
    // `display_id` says otherwise) and falls back to that display's default bounds,
    // so name the test monitor. Its bounds are logical pixels in its own scale, so
    // they cover the monitor exactly.
    let displays = cx.displays();
    let primary = cx.primary_display().map(|d| d.id());
    let display = match test_position() {
        Some(position) => displays.iter().find(|d| d.bounds().contains(&position)),
        None => displays.iter().find(|d| Some(d.id()) != primary),
    }
    .or_else(|| displays.first());
    match display {
        Some(display) => {
            options.display_id = Some(display.id());
            let mut bounds = display.bounds();
            bounds.size.width = flags.width.unwrap_or(bounds.size.width);
            bounds.size.height = flags.height.unwrap_or(bounds.size.height);
            options.window_bounds = Some(WindowBounds::Windowed(bounds));
        }
        None => tracing::warn!("no monitor for the test window; GPUI places it"),
    }
    // A normal, framed window like the app's own (PopUp would be topmost but has no
    // frame or caption buttons on Windows); `settle_test_window` makes it topmost.
    // `focus: false` shows it with SW_SHOWNOACTIVATE.
    options.kind = WindowKind::Normal;
    options.focus = false;
    // A test window is never focused; uncapped frames keep measurements honest.
    options.inactive_frame_interval = None;
    options
}

/// Finish opening a test window: correct the placement GPUI's DPI handling shrank,
/// filling the monitor or giving the content the flags' size. Runs outside any window
/// update (see `native::fill_monitor`).
pub async fn settle_test_window(handle: AnyWindowHandle, flags: &DevFlags, cx: &mut AsyncApp) {
    let sized = flags.width.is_some() || flags.height.is_some();
    let (width, height) = (flags.width, flags.height);
    let placed = cx
        .update_window(handle, |_, window, _| {
            let hwnd = crate::native::native_handle(window)?;
            // The content size in physical pixels, at the monitor's scale.
            let scale = window.scale_factor();
            let viewport = window.viewport_size();
            let physical = |size: Option<Pixels>, fallback: Pixels| {
                (f32::from(size.unwrap_or(fallback)) * scale).round() as i32
            };
            Ok::<_, anyhow::Error>((
                hwnd,
                physical(width, viewport.width),
                physical(height, viewport.height),
            ))
        })
        .and_then(|placed| placed)
        .and_then(|(hwnd, width, height)| {
            if sized {
                crate::native::place_client(hwnd, width, height)
            } else {
                crate::native::fill_monitor(hwnd)
            }
        });
    if let Err(error) = placed {
        tracing::warn!("could not place the test window: {error:#}");
    }
}

/// After the window's first frames, save its own pixels to `path` and quit.
pub fn snapshot_and_quit(handle: AnyWindowHandle, path: PathBuf, delay_ms: u64, cx: &mut App) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        // Let layout settle, images and fonts load, and the corrected placement land;
        // then draw one more frame, since a snapshot reads the last rendered scene.
        cx.background_executor()
            .timer(Duration::from_millis(delay_ms.saturating_sub(300)))
            .await;
        cx.update_window(handle, |_, window, _| window.refresh())
            .ok();
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        let saved = cx.update_window(handle, |_, window, _| save(window, &path));
        // Also on stdout: scripts that take snapshots wait for this line.
        match saved {
            Ok(Ok(())) => {
                tracing::info!(path = %path.display(), "snapshot saved");
                println!("[kit] snapshot saved to {}", path.display());
            }
            Ok(Err(error)) | Err(error) => {
                tracing::error!("snapshot failed: {error:#}");
                println!("[kit] snapshot failed: {error:#}");
            }
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}

#[cfg(feature = "snapshot")]
fn save(window: &mut Window, path: &std::path::Path) -> anyhow::Result<()> {
    let image = window.render_to_image()?;
    image.save(path)?;
    Ok(())
}

#[cfg(not(feature = "snapshot"))]
fn save(_window: &mut Window, _path: &std::path::Path) -> anyhow::Result<()> {
    anyhow::bail!("built without the `snapshot` feature")
}

/// Open a window the way every kit binary should: as a test window when the flags ask
/// for one (placement corrected afterwards), snapshotting and quitting under
/// `--snapshot`. Activating the window re-reads the system's motion setting (see
/// [`crate::motion`]). Resolves to the window handle once it is open.
pub fn open_window<V: crate::gpui::Render>(
    flags: &DevFlags,
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> crate::gpui::Entity<V> + 'static,
) -> crate::gpui::Task<anyhow::Result<AnyWindowHandle>> {
    let test_window = flags.test_window;
    let settle = flags.clone();
    let snapshot = flags.snapshot.clone();
    let delay = flags.snapshot_delay.unwrap_or(1300);
    let options = if test_window {
        test_window_options(options, flags, cx)
    } else {
        options
    };
    let opened = crate::gpui::open_window(options, cx, move |window, cx| {
        // The type scale is in rems; a new window starts at GPUI's default rem.
        window.set_rem_size(crate::tokens(cx).metrics.unit);
        let view = build(window, cx);
        view.update(cx, |_, cx| {
            cx.observe_window_activation(window, |_, window, cx| {
                if window.is_window_active() {
                    crate::motion::refresh(cx);
                }
            })
            .detach();
        });
        view
    });
    cx.spawn(async move |cx: &mut AsyncApp| {
        let (handle, _) = opened.await?;
        if test_window {
            settle_test_window(handle, &settle, cx).await;
        }
        if let Some(path) = snapshot {
            cx.update(|cx| snapshot_and_quit(handle, path, delay, cx));
        }
        Ok(handle)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> DevFlags {
        DevFlags::from_args(line.split_whitespace().map(str::to_string))
    }

    #[test]
    fn flags_are_read_and_the_rest_kept_in_order() {
        let flags = args(
            "--snapshot out.png --scheme dark --width 390 --route settings/desktop --minimized",
        );
        assert!(flags.test_window, "--snapshot implies a test window");
        assert_eq!(flags.snapshot, Some(PathBuf::from("out.png")));
        assert_eq!(flags.scheme, Some(ColorScheme::Dark));
        assert_eq!(flags.density, None);
        assert_eq!(flags.width, Some(px(390.)));
        assert_eq!(flags.height, None);
        assert_eq!(flags.rest, ["--route", "settings/desktop", "--minimized"]);
        assert_eq!(flags.value_of("--route"), Some("settings/desktop"));
        assert_eq!(flags.value_of("--minimized"), None);
    }

    #[test]
    fn test_positions_parse() {
        assert_eq!(parse_point(" -512, 400 "), Some(point(px(-512.), px(400.))));
        assert_eq!(parse_point("left"), None);
        assert_eq!(parse_point("1,"), None);
    }
}
