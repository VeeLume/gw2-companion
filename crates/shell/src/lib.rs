//! # veelume-shell
//!
//! Everything an app needs around its views: bootstrap, window state, settings,
//! logging, single instance, tray residence and run at login. An app hands the shell
//! an [`AppSpec`] and its [`AppParts`] (destinations and settings pages) and keeps
//! only its own screens.
//!
//! Residence: closing the window (with "Close to tray" on) removes it and switches
//! GPUI to headless, which releases the GPU device and swap chains. "Keep state" keeps
//! the frame and every view built so far, so reopening shows the app as it was;
//! "Release all" drops them too. The tray icon or a second launch shows the window.
//!
//! Updates: see [`updater`]; the app names its [`UpdateSource`] in its spec.
//!
//! Flags: the kit's dev flags (`--test-window`, `--snapshot`, `--scheme`, `--density`),
//! then the shell's own (see `flags.rs`); the rest are the app's ([`app_args`]). Test
//! and control runs are isolated: no single-instance claim, settings read but never
//! written, no login entry touched.
//!
//! The public way to act on the app is [`command`] (show, hide, quit) and [`navigate`];
//! both go through one queue, so a tray click and a second launch never race.

mod autostart;
pub mod control;
mod flags;
mod frame;
mod instance;
mod logging;
mod pages;
pub mod paths;
pub mod settings;
pub mod store;
mod tray;
pub mod updater;

use std::rc::Rc;
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::mpsc::{self, UnboundedSender};
use veelume_kit::dev::DevFlags;
use veelume_kit::gpui::{
    AnyView, AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Entity, Global,
    GraphicalEnvironment, Pixels, QuitMode, Subscription, Task, Window, WindowBounds,
    WindowOptions, WindowingRequest, point, px, size,
};
use veelume_kit::parts::{Backdrop, NavItem, SettingsCategory, window_options};
use veelume_kit::theme::{self, Palettes};
use veelume_kit::{Appearance, native};

pub use frame::{Frame, Route};
pub use paths::Paths;
pub use settings::ShellSettings;
pub use updater::UpdateSource;

/// What the shell needs to know about the app it hosts.
#[derive(Clone, Copy, Debug)]
pub struct AppSpec {
    /// Stable identifier, e.g. `icu.veelume.gw2companion`: names the data folders,
    /// the single-instance lock and nothing the user reads.
    pub id: &'static str,
    /// Display name: window title, tray tooltip, rail brand, login entry.
    pub name: &'static str,
    /// The app icon as PNG, for the tray.
    pub icon_png: &'static [u8],
    /// The palette pair, e.g. `veelume_kit::theme::warm`.
    pub palettes: fn() -> Palettes,
    /// The app's version, `env!("CARGO_PKG_VERSION")` of the app crate.
    pub version: &'static str,
    /// Where updates come from; `None` for an app that does not update itself.
    pub updates: Option<UpdateSource>,
    /// The main window's size on first open and its minimum.
    pub window: WindowSize,
}

/// Logical sizes of the main window, width by height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSize {
    pub default: (f32, f32),
    pub min: (f32, f32),
}

impl WindowSize {
    pub const DEFAULT: Self = Self {
        default: (1280., 800.),
        min: (640., 480.),
    };
}

/// Builds a view the first time its page is visited.
pub type ViewFactory = Rc<dyn Fn(&mut Window, &mut App) -> AnyView>;

/// One of the app's destinations in the rail.
pub struct Destination {
    pub item: NavItem,
    pub build: ViewFactory,
}

impl Destination {
    pub fn new(item: NavItem, build: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        Self {
            item,
            build: Rc::new(build),
        }
    }
}

/// One of the app's settings categories; the shell adds Appearance and Desktop.
pub struct SettingsPage {
    pub category: SettingsCategory,
    pub build: ViewFactory,
}

impl SettingsPage {
    pub fn new(
        category: SettingsCategory,
        build: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    ) -> Self {
        Self {
            category,
            build: Rc::new(build),
        }
    }
}

/// The app's screens, in rail and settings order.
#[derive(Default)]
pub struct AppParts {
    pub destinations: Vec<Destination>,
    pub settings: Vec<SettingsPage>,
}

impl AppParts {
    /// Ids must be unique, non-empty and free of `/` (routes use it); settings ids must
    /// not take the shell's own (`appearance`, `desktop`). The shell refuses to start
    /// on a violation: it is a bug in the app, found on its first run.
    pub fn validate(&self) -> Result<(), String> {
        let mut seen = std::collections::HashSet::new();
        for id in self.destinations.iter().map(|d| &d.item.id) {
            if id.is_empty() || id.contains('/') || id.as_ref() == frame::SETTINGS_ITEM {
                return Err(format!("destination id {id:?} is not allowed"));
            }
            if !seen.insert(id.clone()) {
                return Err(format!("destination id {id:?} is used twice"));
            }
        }
        let mut seen: std::collections::HashSet<_> =
            pages::categories().into_iter().map(|c| c.id).collect();
        for id in self.settings.iter().map(|p| &p.category.id) {
            if id.is_empty() || id.contains('/') {
                return Err(format!("settings id {id:?} is not allowed"));
            }
            if !seen.insert(id.clone()) {
                return Err(format!(
                    "settings id {id:?} is used twice or is the shell's"
                ));
            }
        }
        Ok(())
    }
}

/// Requests from outside GPUI (tray, a second launch) and from inside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Show,
    Hide,
    Quit,
}

struct Shell {
    spec: AppSpec,
    paths: Paths,
    flags: DevFlags,
    shell_flags: flags::ShellFlags,
    /// Where the next frame opens (from `--route` or a `navigate` while none exists).
    pending_route: Option<Route>,
    /// False for test and control runs: nothing is written.
    persist: bool,
    /// What shows behind the title bar and sidebar: Mica where the system has it, the
    /// palette's ground on a test window (snapshots do not depend on the desktop).
    backdrop: Backdrop,
    settings: ShellSettings,
    parts: Rc<AppParts>,
    window: Option<AnyWindowHandle>,
    window_subscriptions: Vec<Subscription>,
    frame: Option<Entity<Frame>>,
    headless: bool,
    commands: UnboundedSender<Command>,
    update: updater::UpdateState,
    /// The last run ended in a panic: said once the window opens.
    crashed: bool,
    tray: Option<tray_icon::TrayIcon>,
    _instance: Option<instance::Guard>,
}

impl Global for Shell {}

fn shell(cx: &App) -> &Shell {
    cx.global::<Shell>()
}

fn shell_mut(cx: &mut App) -> &mut Shell {
    cx.global_mut::<Shell>()
}

/// The running app's spec.
pub fn spec(cx: &App) -> AppSpec {
    shell(cx).spec
}

/// Where the running app keeps its files.
pub fn paths(cx: &App) -> Paths {
    shell(cx).paths.clone()
}

/// Whether this run keeps what changes: false for test and control runs, which read
/// settings but never write them. An app storing its own preferences asks first.
pub fn persists(cx: &App) -> bool {
    shell(cx).persist
}

/// The shell's settings as they are now.
pub fn settings_snapshot(cx: &App) -> ShellSettings {
    shell(cx).settings.clone()
}

/// Change the shell's settings: saved at once, side effects (appearance, login entry)
/// applied, every window refreshed.
pub fn update_settings(
    window: Option<&mut Window>,
    cx: &mut App,
    f: impl FnOnce(&mut ShellSettings),
) {
    let before = shell(cx).settings.clone();
    let mut after = before.clone();
    f(&mut after);
    if after == before {
        return;
    }
    shell_mut(cx).settings = after.clone();
    save_settings(cx);
    if after.appearance != before.appearance {
        apply_appearance(window, cx);
    }
    if after.desktop.detailed_logging != before.desktop.detailed_logging {
        logging::set_detailed(after.desktop.detailed_logging);
    }
    if after.desktop.run_at_login != before.desktop.run_at_login
        && shell(cx).persist
        && let Err(error) = autostart::set(shell(cx).spec.name, after.desktop.run_at_login)
    {
        tracing::error!(%error, "could not change the login entry");
    }
    cx.refresh_windows();
}

fn save_settings(cx: &App) {
    let shell = shell(cx);
    if !shell.persist {
        return;
    }
    if let Err(error) = store::write(&shell.paths.settings_file(), &shell.settings) {
        tracing::error!(%error, "could not save settings");
    }
}

/// The command-line arguments neither the kit nor the shell took, in order.
pub fn app_args(cx: &App) -> &[String] {
    &shell(cx).shell_flags.app
}

/// Whether `name` is among [`app_args`].
pub fn has_flag(name: &str, cx: &App) -> bool {
    app_args(cx).iter().any(|a| a == name)
}

/// The argument after `name` among [`app_args`].
pub fn flag_value<'a>(name: &str, cx: &'a App) -> Option<&'a str> {
    let args = app_args(cx);
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1).map(String::as_str)
}

/// Install the appearance the settings (or the dev flags) ask for.
pub(crate) fn apply_appearance(window: Option<&mut Window>, cx: &mut App) {
    let shell = shell(cx);
    let appearance = Appearance {
        palettes: (shell.spec.palettes)(),
        scheme: shell
            .flags
            .scheme
            .unwrap_or(shell.settings.appearance.scheme),
        density: shell
            .flags
            .density
            .unwrap_or(shell.settings.appearance.density),
    };
    theme::apply(appearance, window, cx);
}

/// Show `route`: the frame moves there, and the window opens if it is closed. With no
/// frame alive ("Release all" in the tray), the next one opens there.
pub fn navigate(route: Route, cx: &mut App) {
    match shell(cx).frame.clone() {
        Some(frame) => frame.update(cx, |frame, cx| frame.navigate(route, cx)),
        None => shell_mut(cx).pending_route = Some(route),
    }
    if shell(cx).window.is_none() {
        command(Command::Show, cx);
    }
}

/// Ask the shell to show, hide or quit, from anywhere (a view, a background task).
pub fn command(command: Command, cx: &App) {
    let _ = shell(cx).commands.unbounded_send(command);
}

/// Start the app. Returns when the app quits (or at once, if another instance of it
/// is running and was asked to show itself).
pub fn run(spec: AppSpec, build: impl FnOnce(&Paths, &mut App) -> AppParts + 'static) {
    let flags = DevFlags::from_args(std::env::args().skip(1));
    let shell_flags = flags::ShellFlags::parse(&flags.rest);
    let (minimized, control) = (shell_flags.minimized, shell_flags.control);
    let isolated = flags.test_window || control;
    let paths = Paths::for_app(spec.id);
    let settings: ShellSettings = store::read(&paths.settings_file());
    logging::init(
        &paths.logs(),
        "app",
        settings.desktop.detailed_logging,
        !isolated,
    );
    tracing::info!(version = spec.version, app = spec.id, "starting");
    // Said once, after the window opens; a test or control run leaves it for the user.
    let crash = if isolated {
        None
    } else {
        logging::take_crash(&paths.logs())
    };
    if let Some(panic) = &crash {
        tracing::warn!(%panic, "the last run ended in a panic");
    }

    let (commands, mut incoming) = mpsc::unbounded::<Command>();
    let instance = if isolated {
        None
    } else {
        let to_shell = commands.clone();
        match instance::claim(spec.id, move || {
            let _ = to_shell.unbounded_send(Command::Show);
        }) {
            instance::Instance::Handed => {
                tracing::info!("another instance is running; asked it to show itself");
                return;
            }
            instance::Instance::First(guard) => Some(guard),
        }
    };

    let start_hidden =
        flags.snapshot.is_none() && (minimized || (!isolated && settings.desktop.start_minimized));
    let mut app = veelume_kit::application().with_quit_mode(QuitMode::Explicit);
    if start_hidden {
        app = app.with_windowing(WindowingRequest::Headless);
    }
    app.run(move |cx: &mut App| {
        veelume_kit::init(cx);
        let parts = build(&paths, cx);
        if let Err(problem) = parts.validate() {
            panic!("veelume-shell: the app's parts are invalid: {problem}");
        }
        let parts = Rc::new(parts);
        let tray = if flags.snapshot.is_none() {
            tray::install(spec.name, spec.icon_png, commands.clone())
                .inspect_err(|error| tracing::error!(%error, "no tray icon"))
                .ok()
        } else {
            None
        };
        cx.set_global(Shell {
            spec,
            paths,
            flags: flags.clone(),
            pending_route: shell_flags.route.clone(),
            shell_flags,
            persist: !isolated,
            backdrop: if flags.test_window {
                Backdrop::Ground
            } else {
                Backdrop::system()
            },
            settings,
            parts,
            window: None,
            window_subscriptions: Vec::new(),
            frame: None,
            headless: start_hidden,
            commands,
            update: updater::UpdateState::default(),
            crashed: crash.is_some(),
            tray,
            _instance: instance,
        });
        apply_appearance(None, cx);

        cx.spawn(async move |cx: &mut AsyncApp| {
            while let Some(command) = incoming.next().await {
                let task = cx.update(|cx| handle(command, cx));
                task.await;
            }
        })
        .detach();
        if control {
            control::start(cx);
        }
        if updater::test_endpoint(cx).is_some() || (!isolated && flags.snapshot.is_none()) {
            updater::start(cx);
        }
        if !start_hidden {
            command(Command::Show, cx);
        }
    });
}

fn handle(command: Command, cx: &mut App) -> Task<()> {
    match command {
        Command::Show => {
            let shown = show(cx);
            cx.spawn(async move |_| {
                if let Err(error) = shown.await {
                    tracing::error!(%error, "could not show the window");
                }
            })
        }
        Command::Hide => hide(cx),
        Command::Quit => {
            quit(cx);
            Task::ready(())
        }
    }
}

/// Show the main window: activate it if open, otherwise leave headless and open it
/// (reusing the kept frame, if any). Resolves once the window is open. Only through the
/// command queue (or `control`), so two shows never overlap.
pub(crate) fn show(cx: &mut App) -> Task<anyhow::Result<AnyWindowHandle>> {
    let shell = shell(cx);
    let test = shell.flags.test_window;
    if let Some(handle) = shell.window {
        if !test {
            handle
                .update(cx, |_, window, _| window.activate_window())
                .ok();
        }
        return Task::ready(Ok(handle));
    }
    let headless = shell.headless;
    cx.spawn(async move |cx: &mut AsyncApp| {
        if headless {
            let attached = cx.update(|cx| {
                cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect()))
            });
            attached.await?;
            cx.update(|cx| shell_mut(cx).headless = false);
        }
        let opened = cx.update(open_main);
        let handle = opened.await?;
        cx.update(|cx| shell_mut(cx).window = Some(handle));
        restore_physical_rect(handle, cx).await;
        if !test {
            cx.update(|cx| {
                handle
                    .update(cx, |_, window, _| window.activate_window())
                    .ok();
                cx.activate(true);
            });
        }
        Ok(handle)
    })
}

/// Where a saved window opens again: on the display (by index in `displays`) that holds
/// its centre. `None` when no display does any more (a monitor was disconnected), so it
/// cannot be stranded off-screen. GPUI checks bounds against `display_id` (the primary
/// when unset), so the display must be named, or a window saved on another monitor
/// opens on the primary's default bounds.
fn restore_bounds(
    state: &settings::WindowState,
    displays: &[Bounds<Pixels>],
) -> Option<(WindowBounds, usize)> {
    let [x, y, w, h] = state.bounds;
    let bounds = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
    let display = displays.iter().position(|d| d.contains(&bounds.center()))?;
    let bounds = if state.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    };
    Some((bounds, display))
}

fn main_window_options(cx: &App) -> WindowOptions {
    let shell = shell(cx);
    let size_of = |(w, h): (f32, f32)| size(px(w), px(h));
    let displays = cx.displays();
    let restored = shell
        .settings
        .window
        .filter(|_| !shell.flags.test_window)
        .and_then(|state| {
            let bounds: Vec<_> = displays.iter().map(|d| d.bounds()).collect();
            restore_bounds(&state, &bounds)
        });
    let (bounds, display_id) = match restored {
        Some((bounds, display)) => (bounds, Some(displays[display].id())),
        None => (
            WindowBounds::Windowed(Bounds::centered(
                None,
                size_of(shell.spec.window.default),
                cx,
            )),
            None,
        ),
    };
    // The kit draws the title bar (the frame's breadcrumb and the window controls);
    // the system's caption keeps only the title, for the taskbar.
    let mut options = window_options(shell.backdrop);
    if let Some(titlebar) = options.titlebar.as_mut() {
        titlebar.title = Some(shell.spec.name.into());
    }
    WindowOptions {
        window_bounds: Some(bounds),
        display_id,
        app_id: Some(shell.spec.id.to_string()),
        window_min_size: Some(size_of(shell.spec.window.min)),
        ..options
    }
}

fn open_main(cx: &mut App) -> Task<anyhow::Result<AnyWindowHandle>> {
    let options = main_window_options(cx);
    let shell = shell(cx);
    let flags = shell.flags.clone();
    let parts = shell.parts.clone();
    let kept = shell.frame.clone();
    let backdrop = shell.backdrop;
    let route = shell_mut(cx).pending_route.take();
    let opened = veelume_kit::dev::open_window(&flags, options, cx, move |window, cx| {
        let frame = kept.unwrap_or_else(|| cx.new(|_| Frame::new(parts).backdrop(backdrop)));
        if let Some(route) = route {
            frame.update(cx, |frame, cx| frame.navigate(route, cx));
        }
        shell_mut(cx).frame = Some(frame.clone());
        // A `System` scheme follows the OS while the window is open.
        let subscriptions =
            vec![window.observe_window_appearance(|window, cx| apply_appearance(Some(window), cx))];
        shell_mut(cx).window_subscriptions = subscriptions;
        window.on_window_should_close(cx, close_requested);
        if std::mem::take(&mut shell_mut(cx).crashed) {
            cx.defer(say_last_run_crashed);
        }
        frame
    });
    cx.spawn(async move |_| opened.await)
}

/// The last run ended in a panic: a warning that stays until closed, and in the
/// notification center, with the way to the log.
fn say_last_run_crashed(cx: &mut App) {
    let name = shell(cx).spec.name;
    veelume_kit::notify::notify(
        veelume_kit::notify::Notification::warning(format!("{name} closed unexpectedly last time"))
            .body("The log says what happened; send it with a bug report.")
            .action("Open log folder", |_, cx| open_logs(cx)),
        cx,
    );
}

/// Show the log files' folder in the file manager.
pub fn open_logs(cx: &App) {
    logging::open_folder(&shell(cx).paths.logs());
}

/// GPUI shrinks a window placed on a monitor whose DPI differs from the primary's
/// (see `veelume_kit::native`); put the saved physical rectangle back.
async fn restore_physical_rect(handle: AnyWindowHandle, cx: &mut AsyncApp) {
    let wanted = cx.update(|cx| {
        let shell = shell(cx);
        shell
            .settings
            .window
            .filter(|s| !s.maximized && !shell.flags.test_window)
            .and_then(|s| s.physical)
    });
    let Some(wanted) = wanted else { return };
    let Ok(Ok(hwnd)) = handle.update(cx, |_, window, _| native::native_handle(window)) else {
        return;
    };
    if native::window_rect(hwnd).ok() != Some(wanted)
        && let Err(error) = native::set_window_rect(hwnd, wanted)
    {
        tracing::warn!(%error, "could not restore the window rectangle");
    }
}

/// Remember where the window is, for the next open.
fn capture_window_state(window: &Window, cx: &mut App) {
    if shell(cx).flags.test_window {
        return;
    }
    let (bounds, maximized) = match window.window_bounds() {
        WindowBounds::Windowed(b) => (b, false),
        WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => (b, true),
    };
    let physical = native::native_handle(window)
        .and_then(native::window_rect)
        .ok();
    shell_mut(cx).settings.window = Some(settings::WindowState {
        bounds: [
            bounds.origin.x.into(),
            bounds.origin.y.into(),
            bounds.size.width.into(),
            bounds.size.height.into(),
        ],
        maximized,
        physical,
    });
    save_settings(cx);
}

/// The window's close button: to the tray, or quit.
fn close_requested(window: &mut Window, cx: &mut App) -> bool {
    capture_window_state(window, cx);
    if shell(cx).settings.desktop.close_to_tray {
        let _ = shell(cx).commands.unbounded_send(Command::Hide);
        false
    } else {
        cx.defer(quit);
        true
    }
}

/// Close the window and go headless, keeping or dropping the frame per the setting.
pub(crate) fn hide(cx: &mut App) -> Task<()> {
    if let Some(handle) = shell_mut(cx).window.take() {
        handle
            .update(cx, |_, window, cx| {
                capture_window_state(window, cx);
                window.remove_window();
            })
            .ok();
    }
    shell_mut(cx).window_subscriptions.clear();
    if shell(cx).settings.desktop.tray_memory == settings::TrayMemory::ReleaseAll {
        shell_mut(cx).frame = None;
    }
    if shell(cx).headless {
        return Task::ready(());
    }
    cx.spawn(async move |cx: &mut AsyncApp| {
        // The window is removed at the end of the update that removed it, and GPUI
        // refuses the switch while any window exists: retry briefly.
        for _ in 0..20 {
            let detached = cx.update(|cx| cx.request_windowing(WindowingRequest::Headless));
            match detached.await {
                Ok(()) => {
                    cx.update(|cx| shell_mut(cx).headless = true);
                    return;
                }
                Err(_) => {
                    cx.background_executor()
                        .timer(Duration::from_millis(10))
                        .await
                }
            }
        }
        tracing::warn!("could not switch to headless; the GPU stays attached");
    })
}

/// Save what is left to save and take the tray icon down, before the process ends.
pub(crate) fn prepare_exit(cx: &mut App) {
    if let Some(handle) = shell(cx).window {
        handle
            .update(cx, |_, window, cx| capture_window_state(window, cx))
            .ok();
    }
    // Dropped explicitly: an icon left behind lingers in the tray until hovered.
    shell_mut(cx).tray = None;
}

/// Save what is left to save and quit.
pub(crate) fn quit(cx: &mut App) {
    prepare_exit(cx);
    tracing::info!("quitting");
    cx.quit();
}

#[cfg(test)]
mod tests {
    use veelume_kit::gpui::EmptyView;
    use veelume_kit::gpui::assets::IconName;

    use super::*;

    fn window_at(x: f32, maximized: bool) -> settings::WindowState {
        settings::WindowState {
            bounds: [x, 100., 800., 600.],
            maximized,
            physical: None,
        }
    }

    #[test]
    fn a_saved_window_opens_on_the_display_that_holds_its_centre() {
        let displays = [
            Bounds::new(point(px(0.), px(0.)), size(px(1920.), px(1080.))),
            Bounds::new(point(px(-1024.), px(0.)), size(px(1024.), px(1280.))),
        ];
        let (bounds, display) = restore_bounds(&window_at(-900., false), &displays).unwrap();
        assert_eq!(display, 1);
        assert!(matches!(bounds, WindowBounds::Windowed(_)));
        let (bounds, _) = restore_bounds(&window_at(100., true), &displays).unwrap();
        assert!(matches!(bounds, WindowBounds::Maximized(_)));
        // Its monitor is gone: open fresh rather than off-screen.
        assert!(restore_bounds(&window_at(5000., false), &displays).is_none());
    }

    fn parts(destinations: &[&str], settings: &[&str]) -> AppParts {
        AppParts {
            destinations: destinations
                .iter()
                .map(|id| {
                    Destination::new(
                        NavItem::new(id.to_string(), "x", IconName::House),
                        |_, cx| cx.new(|_| EmptyView).into(),
                    )
                })
                .collect(),
            settings: settings
                .iter()
                .map(|id| {
                    SettingsPage::new(
                        SettingsCategory::new(id.to_string(), "x", IconName::House),
                        |_, cx| cx.new(|_| EmptyView).into(),
                    )
                })
                .collect(),
        }
    }

    #[test]
    fn parts_with_clashing_ids_are_refused() {
        assert!(parts(&["home", "goals"], &["account"]).validate().is_ok());
        assert!(parts(&["home", "home"], &[]).validate().is_err());
        assert!(parts(&["a/b"], &[]).validate().is_err());
        assert!(parts(&[frame::SETTINGS_ITEM], &[]).validate().is_err());
        assert!(
            parts(&["home"], &["desktop"]).validate().is_err(),
            "the shell's own page"
        );
        assert!(parts(&["home"], &["x", "x"]).validate().is_err());
    }
}
