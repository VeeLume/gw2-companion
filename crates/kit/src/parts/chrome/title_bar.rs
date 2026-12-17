use std::rc::Rc;

use crate::gpui::component::TitleBar as ComponentTitleBar;
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, ClickEvent, ElementId, MouseButton, SharedString, Stateful, Window,
    WindowBackgroundAppearance, WindowControlArea, WindowOptions, div, px, svg,
};
use crate::icons::{Icon, IconSize, IconWeight};
use crate::keyboard::{
    FocusRing as _, Region, RegionExt as _, focus_visible, note_pointer, part_focus,
};
use crate::parts::{Handler, TypeScale as _};
use crate::{space, tokens};

/// What shows behind the window's own chrome (title bar, sidebar): Windows 11's Mica
/// material where the system has it, else the palette's ground colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    /// The palette's `role.ground`, painted by the frame.
    #[default]
    Ground,
    /// Mica (Windows 11 22H2, build 22621, and later): the frame leaves its ground
    /// transparent while the kit's scheme matches the system's, since Mica takes its
    /// tint from the system.
    Mica,
}

impl Backdrop {
    /// Mica where the system draws it, else the ground colour.
    pub fn system() -> Self {
        match crate::native::windows_build() {
            Some(build) if build >= 22621 => Self::Mica,
            _ => Self::Ground,
        }
    }

    /// The window background to open the window with.
    pub fn window_background(self) -> WindowBackgroundAppearance {
        match self {
            Self::Ground => WindowBackgroundAppearance::Opaque,
            Self::Mica => WindowBackgroundAppearance::MicaBackdrop,
        }
    }

    /// Whether the frame leaves its ground transparent in `window`: Mica, under the
    /// system's own scheme (Mica in the other scheme would put the text on the wrong
    /// ground).
    pub fn shows_through(self, window: &Window, cx: &App) -> bool {
        use crate::gpui::WindowAppearance::{Dark, VibrantDark};
        self == Self::Mica && matches!(window.appearance(), Dark | VibrantDark) == tokens(cx).dark
    }
}

/// Options for a window that draws its own title bar ([`TitleBar`]): no system
/// caption, `backdrop` behind. Set bounds and the rest on top of these.
pub fn window_options(backdrop: Backdrop) -> WindowOptions {
    WindowOptions {
        window_background: backdrop.window_background(),
        ..ComponentTitleBar::window_options()
    }
}

/// The width of a window control (minimize, maximize, close), as Windows 11 draws them.
pub const WINDOW_CONTROL_WIDTH: crate::gpui::Pixels = px(46.);

/// The window's own title bar, a bar's height (`metrics.header.bar`, the same as
/// `metrics.title_bar`), its content at the bar's inset: a Windows 11 app bar crossed
/// with a workspace bar. From the left: a Back button (when the view has one), the
/// leading slot (the app's icon and name, or a [`super::Breadcrumb`]), the centre slot
/// (a record's views, centred), the trailing slot (actions), the notification bell
/// ([`crate::notify::Bell`]), then minimize, maximize or restore, and close, drawn by
/// the kit.
///
/// The bar is the window's drag area; the controls are marked as the system's own
/// (`WindowControlArea`), so Windows shows Snap Layouts over maximize and handles the
/// clicks. Everything interactive in the slots blocks the drag area under it.
///
/// The bar paints no ground of its own: it sits on the frame's (or the window's).
/// Open the window with [`window_options`] so the system draws no caption.
#[derive(IntoElement)]
pub struct TitleBar {
    leading: Option<AnyElement>,
    center: Option<AnyElement>,
    trailing: Option<AnyElement>,
    bell: Option<AnyElement>,
    on_back: Option<Handler<ClickEvent>>,
    live: bool,
}

impl Default for TitleBar {
    fn default() -> Self {
        Self::new()
    }
}

impl TitleBar {
    pub fn new() -> Self {
        Self {
            leading: None,
            center: None,
            trailing: None,
            bell: None,
            on_back: None,
            live: true,
        }
    }

    /// The app's icon and name ([`app_title`]), or a breadcrumb.
    pub fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }

    /// Centred in the room between the leading and trailing slots: a search, a
    /// status. Never a record's views: they belong in its pane ([`super::PaneHeader`]).
    pub fn center(mut self, center: impl IntoElement) -> Self {
        self.center = Some(center.into_any_element());
        self
    }

    /// Actions, before the window controls.
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    /// The notification bell ([`crate::notify::Bell`]): last before the window
    /// controls, where Windows apps put it.
    pub fn bell(mut self, bell: impl IntoElement) -> Self {
        self.bell = Some(bell.into_any_element());
        self
    }

    /// Show a Back button first, for a view opened from another on a narrow window.
    pub fn on_back(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_back = Some(Rc::new(f));
        self
    }

    /// Whether this bar is the window's own (the default): it moves the window and its
    /// controls act on it. Off, it is drawn only, as in the gallery's small frames.
    pub fn live(mut self, live: bool) -> Self {
        self.live = live;
        self
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let live = self.live;
        let maximized = live && window.is_maximized();
        let controls = !cfg!(target_os = "macos");
        let center = div()
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .children(self.center);
        let row = div()
            .id("title-bar")
            .region(Region::TitleBar, window, cx)
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .gap(space::S8)
            .when(self.on_back.is_none(), |el| el.pl(t.metrics.header.inset))
            .when_some(self.on_back, |el, f| {
                el.pl(space::S4).child(
                    chrome_button("title-bar-back", crate::parts::icon(Icon::Back), window, cx)
                        .on_click(move |event, window, cx| f(event, window, cx)),
                )
            })
            .children(self.leading.map(|leading| {
                div()
                    .flex()
                    .flex_shrink(1.)
                    .min_w_0()
                    .items_center()
                    .child(leading)
            }))
            .child(center)
            .children(self.trailing.map(|trailing| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(space::S4)
                    .occlude()
                    .child(trailing)
            }))
            .children(self.bell.map(|bell| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .occlude()
                    .child(bell)
            }))
            .when(controls, |el| {
                el.child(window_controls(live, maximized, window, cx))
            });
        let height = t.metrics.header.bar;
        if live {
            // gpui-component's bar: the drag area, the window menu and the platform's
            // double click; the kit draws the controls itself.
            ComponentTitleBar::new()
                .window_controls(false)
                .h(height)
                .pl(if cfg!(target_os = "macos") {
                    px(80.)
                } else {
                    px(0.)
                })
                .bg(crate::gpui::transparent_black())
                .border_b_0()
                .text_color(t.color.role.text)
                .child(row)
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_none()
                .w_full()
                .h(height)
                .text_color(t.color.role.text)
                .child(row)
                .into_any_element()
        }
    }
}

/// An app's icon and name, for a title bar's leading slot.
pub fn app_title(icon: impl IntoElement, name: impl Into<SharedString>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(space::S8)
        .min_w_0()
        .child(div().flex_none().child(icon))
        .child(div().truncate().type_label().child(name.into()))
}

/// A square icon button for the window's chrome (Back, the sidebar toggle): the
/// control height, blocking the drag area under it; a Tab stop with the kit's focus
/// ring, which a press does not take focus to.
pub(super) fn chrome_button(
    id: impl Into<ElementId>,
    glyph: crate::parts::IconElement,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<crate::gpui::Div> {
    let id = id.into();
    let focus = part_focus(id.clone(), window, cx);
    let ring = focus_visible(&focus, window, cx);
    let t = tokens(cx);
    let r = t.color.role;
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(t.metrics.control)
        .rounded(t.radius_control)
        .text_color(r.text)
        .cursor_pointer()
        .occlude()
        .track_focus(&focus)
        .tab_index(0)
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            note_pointer(window, cx);
        })
        .hover(move |s| s.bg(r.hover))
        .focus_ring(ring, t.radius_control, cx)
        .child(glyph.size(IconSize::Control))
}

fn window_controls(
    live: bool,
    maximized: bool,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let max = if maximized {
        Icon::Restore
    } else {
        Icon::Maximize
    };
    div()
        .flex()
        .flex_none()
        .h_full()
        .child(window_control(
            "window-min",
            Icon::Minimize,
            WindowControlArea::Min,
            live,
            maximized,
            window,
            cx,
        ))
        .child(window_control(
            "window-max",
            max,
            WindowControlArea::Max,
            live,
            maximized,
            window,
            cx,
        ))
        .child(window_control(
            "window-close",
            Icon::Close,
            WindowControlArea::Close,
            live,
            maximized,
            window,
            cx,
        ))
}

/// Do what the control `area` does, as its press would.
fn press_window_control(area: WindowControlArea, maximized: bool, window: &mut Window) {
    use crate::native::CaptionCommand;
    let command = match area {
        WindowControlArea::Min => CaptionCommand::Minimize,
        WindowControlArea::Max if maximized => CaptionCommand::Restore,
        WindowControlArea::Max => CaptionCommand::Maximize,
        _ => CaptionCommand::Close,
    };
    if cfg!(windows) {
        // Asked of the system as its own caption buttons ask, so a close goes through
        // the app's close handling (close to the tray).
        let asked = crate::native::native_handle(window)
            .and_then(|hwnd| crate::native::caption_command(hwnd, command));
        if let Err(error) = asked {
            tracing::warn!("window control {command:?}: {error:#}");
        }
        return;
    }
    match command {
        CaptionCommand::Minimize => window.minimize_window(),
        CaptionCommand::Maximize | CaptionCommand::Restore => window.zoom_window(),
        CaptionCommand::Close => window.remove_window(),
    }
}

/// A window control, as Windows 11 draws them. Live, it is a Tab stop with the kit's
/// focus ring (inside its edge: it sits at the window's), and Enter or Space press it.
fn window_control(
    id: &'static str,
    glyph: Icon,
    area: WindowControlArea,
    live: bool,
    maximized: bool,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let focus = live.then(|| part_focus(id, window, cx));
    let ring = focus
        .as_ref()
        .is_some_and(|focus| focus_visible(focus, window, cx));
    let t = tokens(cx);
    let r = t.color.role;
    let close = area == WindowControlArea::Close;
    let group: SharedString = format!("{id}-group").into();
    div()
        .id(id)
        .group(group.clone())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(WINDOW_CONTROL_WIDTH)
        .h_full()
        .map(|el| {
            if close {
                // The window's own corner is rounded (8 px on Windows 11) unless it
                // fills the screen; the close fill follows it, as the system's does.
                el.when(!maximized, |el| el.rounded_tr(crate::radius::PANEL))
                    .hover(move |s| s.bg(r.bad.solid))
            } else {
                el.hover(move |s| s.bg(r.hover))
            }
        })
        .when(live, |el| {
            // Blocks the drag area under it, so the hit test finds this control.
            el.occlude().window_control_area(area)
        })
        .when_some(focus, |el, focus| {
            el.track_focus(&focus)
                .tab_index(0)
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    note_pointer(window, cx);
                })
                // Windows acts on a click on the control areas itself; Linux needs
                // the clicks, and every system the keyboard's Enter and Space.
                .on_click(move |event, window, cx| {
                    if event.is_keyboard() || cfg!(target_os = "linux") {
                        cx.stop_propagation();
                        press_window_control(area, maximized, window);
                    }
                })
        })
        .focus_ring_inset(ring, px(0.), cx)
        .child(
            svg()
                .path(glyph.path(IconWeight::Regular))
                .size(IconSize::Text.px(t.density))
                .flex_none()
                .text_color(r.text)
                .when(close, |s| {
                    s.group_hover(group, move |s| s.text_color(r.bad.on_solid))
                }),
        )
}
