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
//! plus `--minimized` (start in the tray), `--update-endpoint <url>` (test windows only:
//! check that manifest at once instead of the app's), `--route <dest|settings/<id>>` (open on a
//! page) and `--control` (tray steps on stdin, for measurements; see [`control`]).
//! Test and control runs are isolated: no single-instance claim, settings read but
//! never written, no login entry touched.

mod autostart;
pub mod control;
mod frame;
mod instance;
mod logging;
mod pages;
pub mod paths;
pub mod settings;
mod tray;
pub mod updater;

use std::rc::Rc;
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::mpsc::{self, UnboundedSender};
use veelume_kit::dev::DevFlags;
use veelume_kit::gpui::{
    self, AnyView, AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Entity, Global,
    GraphicalEnvironment, QuitMode, Subscription, Task, Window, WindowBounds, WindowOptions,
    WindowingRequest, point, px, size,
};
use veelume_kit::parts::{NavItem, SettingsCategory};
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
    /// False for test and control runs: nothing is written.
    persist: bool,
    settings: ShellSettings,
    parts: Rc<AppParts>,
    window: Option<AnyWindowHandle>,
    window_subscriptions: Vec<Subscription>,
    frame: Option<Entity<Frame>>,
    headless: bool,
    commands: UnboundedSender<Command>,
    update: updater::UpdateState,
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
    if let Err(error) = settings::save(&shell.paths.settings_file(), &shell.settings) {
        tracing::error!(%error, "could not save settings");
    }
}

/// Install the appearance the settings (or the dev flags) ask for.
pub(crate) fn apply_appearance(window: Option<&mut Window>, cx: &mut App) {
    let shell = shell(cx);
    let appearance = Appearance {
        palettes: (shell.spec.palettes)(),
        scheme: shell
            .flags
            .scheme
            .unwrap_or_else(|| shell.settings.appearance.scheme()),
        density: shell
            .flags
            .density
            .unwrap_or_else(|| shell.settings.appearance.density()),
    };
    theme::apply(appearance, window, cx);
}

/// Move the frame to `route`, opening the window if needed.
pub fn navigate(route: Route, cx: &mut App) {
    if let Some(frame) = shell(cx).frame.clone() {
        frame.update(cx, |frame, cx| frame.navigate(route, cx));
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
    let minimized = flags.rest.iter().any(|a| a == "--minimized");
    let control = flags.rest.iter().any(|a| a == "--control");
    let isolated = flags.test_window || control;
    let paths = Paths::for_app(spec.id);
    logging::init(&paths.logs(), "app");
    tracing::info!(version = spec.version, app = spec.id, "starting");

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

    let settings = settings::load(&paths.settings_file());
    let start_hidden =
        flags.snapshot.is_none() && (minimized || (!isolated && settings.desktop.start_minimized));
    let mut app = veelume_kit::application().with_quit_mode(QuitMode::Explicit);
    if start_hidden {
        app = app.with_windowing(WindowingRequest::Headless);
    }
    app.run(move |cx: &mut App| {
        veelume_kit::init(cx);
        let parts = Rc::new(build(&paths, cx));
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
            persist: !isolated,
            settings,
            parts,
            window: None,
            window_subscriptions: Vec::new(),
            frame: None,
            headless: start_hidden,
            commands,
            update: updater::UpdateState::default(),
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
            show(cx).detach();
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
/// (reusing the kept frame, if any). Resolves once the window is open.
pub fn show(cx: &mut App) -> Task<anyhow::Result<AnyWindowHandle>> {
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

fn main_window_options(cx: &App) -> WindowOptions {
    let shell = shell(cx);
    let saved = shell.settings.window.filter(|_| !shell.flags.test_window);
    // Only where a monitor still is: a disconnected display must not strand it. GPUI
    // checks bounds against `display_id` (the primary when unset), so name the monitor
    // that holds the saved window, or a window saved on another monitor opens on the
    // primary's default bounds.
    let restored = saved.and_then(|state| {
        let [x, y, w, h] = state.bounds;
        let bounds = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        let display = cx
            .displays()
            .into_iter()
            .find(|d| d.bounds().contains(&bounds.center()))?;
        let bounds = if state.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        };
        Some((bounds, display.id()))
    });
    let (bounds, display_id) = match restored {
        Some((bounds, display)) => (bounds, Some(display)),
        None => (
            WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(800.)), cx)),
            None,
        ),
    };
    WindowOptions {
        window_bounds: Some(bounds),
        display_id,
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(shell.spec.name.into()),
            ..Default::default()
        }),
        app_id: Some(shell.spec.id.to_string()),
        window_min_size: Some(size(px(640.), px(480.))),
        ..Default::default()
    }
}

fn open_main(cx: &mut App) -> Task<anyhow::Result<AnyWindowHandle>> {
    let options = main_window_options(cx);
    let shell = shell(cx);
    let flags = shell.flags.clone();
    let parts = shell.parts.clone();
    let kept = shell.frame.clone();
    let route = flags
        .value_of("--route")
        .map(|r| match r.strip_prefix("settings") {
            Some(rest) => Route::Settings(rest.trim_start_matches('/').to_string().into()),
            None => Route::Destination(r.to_string().into()),
        });
    let opened = veelume_kit::dev::open_window(&flags, options, cx, move |window, cx| {
        let frame = kept.unwrap_or_else(|| {
            let frame = cx.new(|cx| Frame::new(parts, window, cx));
            if let Some(route) = route {
                frame.update(cx, |frame, cx| frame.navigate(route, cx));
            }
            frame
        });
        shell_mut(cx).frame = Some(frame.clone());
        let subscriptions =
            vec![window.observe_window_appearance(|window, cx| apply_appearance(Some(window), cx))];
        shell_mut(cx).window_subscriptions = subscriptions;
        window.on_window_should_close(cx, close_requested);
        frame
    });
    cx.spawn(async move |_| opened.await)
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
pub fn hide(cx: &mut App) -> Task<()> {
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
pub fn quit(cx: &mut App) {
    prepare_exit(cx);
    tracing::info!("quitting");
    cx.quit();
}
