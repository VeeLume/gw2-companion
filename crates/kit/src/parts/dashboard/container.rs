//! The dashboard: the widgets the app declares, arranged by the user.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::arrangement::{
    Arrangement, Direction, GridCell, Placed, Removed, WidgetSize, grid_columns,
};
use super::widgets::{WidgetContent, frame};
use super::words;
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Context, ElementId, EntityId, EventEmitter, FocusHandle, KeyDownEvent, Pixels,
    SharedString, Window, div, px,
};
use crate::icons::Icon;
use crate::l10n::Texts;
use crate::overlay::{Guard, Menu, MenuButton, MenuItem, Removal, context_menu};
use crate::parts::{EmptyState, TypeScale as _, page_heading};
use crate::{Breakpoint, Density, radius, space, tokens};

type RenderWidget = Rc<dyn Fn(WidgetSize, &mut Window, &mut App) -> WidgetContent>;
type RenderActions = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A widget the app offers: its id (stable: the arrangement stores it), its title
/// (names the thing, never its state), the size it starts at, the sizes it allows,
/// and how it draws its content at a size.
#[derive(Clone)]
pub struct WidgetSpec {
    id: SharedString,
    title: SharedString,
    default_size: WidgetSize,
    sizes: Vec<WidgetSize>,
    render: RenderWidget,
}

impl WidgetSpec {
    pub fn new(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        default_size: WidgetSize,
        render: impl Fn(WidgetSize, &mut Window, &mut App) -> WidgetContent + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            default_size,
            sizes: vec![default_size],
            render: Rc::new(render),
        }
    }

    /// The sizes the user may pick in the widget's menu (the default is always one).
    pub fn sizes(mut self, sizes: impl IntoIterator<Item = WidgetSize>) -> Self {
        let mut allowed: Vec<WidgetSize> = sizes.into_iter().collect();
        allowed.push(self.default_size);
        self.sizes = WidgetSize::ALL
            .into_iter()
            .filter(|s| allowed.contains(s))
            .collect();
        self
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn title(&self) -> &SharedString {
        &self.title
    }

    pub fn default_size(&self) -> WidgetSize {
        self.default_size
    }

    pub fn allowed_sizes(&self) -> &[WidgetSize] {
        &self.sizes
    }
}

/// What a [`Dashboard`] tells its app.
#[derive(Clone, Debug, PartialEq)]
pub enum DashboardEvent {
    /// The user changed the arrangement (added, removed, undid, moved, resized, reset):
    /// the app stores it.
    Changed(Arrangement),
}

/// A widget being dragged to a new place.
#[derive(Clone)]
struct DraggedWidget {
    dashboard: EntityId,
    id: String,
    title: SharedString,
}

/// What follows the pointer while a widget is dragged: its title on a raised chip.
struct DragPreview {
    title: SharedString,
}

impl Render for DragPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let role = t.color.role;
        div()
            .flex()
            .items_center()
            .h(t.metrics.control)
            .px(space::S12)
            .rounded(radius::SURFACE)
            .bg(role.raised)
            .border_1()
            .border_color(role.divider)
            .shadow_md()
            .text_color(role.text)
            .type_label()
            .font_family(t.font.ui)
            .child(self.title.clone())
    }
}

/// A grid row's height at the density: a small widget's height.
pub fn row_height(density: Density) -> Pixels {
    match density {
        Density::Compact => px(144.),
        Density::Comfortable => px(168.),
    }
}

/// An overview page's widgets on a grid the user arranges: four columns expanded, two
/// medium, one compact ([`grid_columns`]), each widget [`WidgetSize`] columns by
/// rows. The app declares what it offers ([`WidgetSpec`]) and a default arrangement;
/// the user
///
/// - adds a widget from "Add widget" (the ones not shown), or resets to the default;
/// - removes one from its menu, at once, with Undo in a toast ([`Guard::Undo`]);
/// - resizes one among its allowed sizes, in its menu;
/// - reorders by dragging a widget onto another, by Move left and Move right in its
///   menu, or with Alt and the arrows on a focused widget (Left and Right through the
///   order, Up and Down to the row above or below). A right-to-left language mirrors
///   the grid, so left is later there, and the words and arrows follow what is seen.
///
/// Every widget is a tab stop; its menu shows on hover and on focus (always on a
/// phone's width), and opens on right click, Shift+F10 or the Menu key too. Each change
/// emits [`DashboardEvent::Changed`] with the [`Arrangement`] to store; give it back
/// with [`Dashboard::with_arrangement`], which drops widgets the app no longer offers.
pub struct Dashboard {
    id: SharedString,
    title: Option<SharedString>,
    actions: Option<RenderActions>,
    catalog: Vec<WidgetSpec>,
    default: Arrangement,
    arrangement: Arrangement,
    focus: HashMap<String, FocusHandle>,
    menus: HashMap<String, FocusHandle>,
    add_focus: FocusHandle,
}

impl EventEmitter<DashboardEvent> for Dashboard {}

impl Dashboard {
    /// `default` is the arrangement a new user sees, and what "Reset to default"
    /// brings back.
    pub fn new(
        id: impl Into<SharedString>,
        catalog: Vec<WidgetSpec>,
        default: Arrangement,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut this = Self {
            id: id.into(),
            title: None,
            actions: None,
            catalog,
            default: Arrangement::default(),
            arrangement: Arrangement::default(),
            focus: HashMap::new(),
            menus: HashMap::new(),
            add_focus: cx.focus_handle(),
        };
        this.default = this.known(default);
        this.arrangement = this.default.clone();
        this
    }

    /// Start from the arrangement the app stored; widgets it no longer offers are
    /// dropped, and sizes it no longer allows become the default.
    pub fn with_arrangement(mut self, stored: Arrangement) -> Self {
        self.arrangement = self.known(stored);
        self
    }

    /// The page's title, on the left of "Add widget".
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The page's own actions (Refresh), before "Add widget"; drawn each frame, so
    /// they show the page's state.
    pub fn actions(mut self, f: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.actions = Some(Rc::new(f));
        self
    }

    pub fn arrangement(&self) -> &Arrangement {
        &self.arrangement
    }

    /// Replace the arrangement (unknown widgets dropped), without an event.
    pub fn set_arrangement(&mut self, arrangement: Arrangement, cx: &mut Context<'_, Self>) {
        self.arrangement = self.known(arrangement);
        cx.notify();
    }

    fn known(&self, mut arrangement: Arrangement) -> Arrangement {
        arrangement.retain_known(|id| {
            self.spec(id)
                .map(|spec| (spec.sizes.clone(), spec.default_size))
        });
        arrangement
    }

    fn spec(&self, id: &str) -> Option<&WidgetSpec> {
        self.catalog.iter().find(|s| s.id.as_ref() == id)
    }

    fn changed(&mut self, cx: &mut Context<'_, Self>) {
        cx.emit(DashboardEvent::Changed(self.arrangement.clone()));
        cx.notify();
    }

    /// Add a widget the app offers, at its default size, at the end.
    pub fn add(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        let Some(size) = self.spec(id).map(|s| s.default_size) else {
            return;
        };
        if self.arrangement.add(id, size) {
            self.changed(cx);
        }
    }

    /// Remove a widget at once, with Undo in a toast. Focus moves to the widget that
    /// takes its place.
    pub fn remove(&mut self, id: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(spec) = self.spec(id) else {
            return;
        };
        if !self.arrangement.contains(id) {
            return;
        }
        let texts = Texts::of(cx);
        let title = spec.title.to_string();
        let taken: Rc<RefCell<Option<Removed>>> = Rc::default();
        let (put, get) = (taken.clone(), taken);
        let (gone, back) = (cx.entity().downgrade(), cx.entity().downgrade());
        let id = id.to_owned();
        Removal::new(
            words::remove_title(&title, texts),
            words::removed(&title, texts),
        )
        .on_remove(move |window, cx| {
            gone.update(cx, |this, cx| {
                let Some(removed) = this.arrangement.remove(&id) else {
                    return;
                };
                let index = removed.index;
                *put.borrow_mut() = Some(removed);
                this.changed(cx);
                this.focus_at(index, window, cx);
            })
            .ok();
        })
        .on_restore(move |window, cx| {
            let Some(removed) = get.borrow_mut().take() else {
                return;
            };
            back.update(cx, |this, cx| {
                let id = removed.placed.id.clone();
                if this.arrangement.restore(removed) {
                    this.changed(cx);
                    this.focus_widget(&id, window, cx);
                }
            })
            .ok();
        })
        .run(Guard::Undo, window, cx);
    }

    /// Change a widget's size, if the widget allows it.
    pub fn resize(&mut self, id: &str, size: WidgetSize, cx: &mut Context<'_, Self>) {
        let allowed = self.spec(id).is_some_and(|s| s.sizes.contains(&size));
        if allowed && self.arrangement.resize(id, size) {
            self.changed(cx);
        }
    }

    /// Move a widget `delta` places in the order (Move left, Move right).
    pub fn move_by(&mut self, id: &str, delta: isize, cx: &mut Context<'_, Self>) {
        if self.arrangement.move_by(id, delta) {
            self.changed(cx);
        }
    }

    /// Move a widget the way an arrow points, on the grid as `window` lays it out.
    pub fn move_toward(
        &mut self,
        id: &str,
        direction: Direction,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        let columns = grid_columns(Breakpoint::of(window));
        if self.arrangement.move_toward(id, direction, columns) {
            self.changed(cx);
        }
    }

    /// Back to the app's default arrangement.
    pub fn reset(&mut self, cx: &mut Context<'_, Self>) {
        if self.arrangement != self.default {
            self.arrangement = self.default.clone();
            self.changed(cx);
        }
    }

    pub(super) fn handle(&mut self, id: &str, cx: &mut App) -> FocusHandle {
        self.focus
            .entry(id.to_owned())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    fn menu_handle(&mut self, id: &str, cx: &mut App) -> FocusHandle {
        self.menus
            .entry(id.to_owned())
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    /// Focus a widget (as Tab would reach it).
    pub fn focus_widget(&mut self, id: &str, window: &mut Window, cx: &mut App) {
        self.handle(id, cx).focus(window, cx);
    }

    /// Focus a widget's menu button (Enter then opens the menu).
    pub fn focus_widget_menu(&mut self, id: &str, window: &mut Window, cx: &mut App) {
        self.menu_handle(id, cx).focus(window, cx);
    }

    /// Focus "Add widget" (Enter then opens its menu).
    pub fn focus_add_menu(&self, window: &mut Window, cx: &mut App) {
        self.add_focus.focus(window, cx);
    }

    /// Focus the widget at `index`, or the last one, or "Add widget" when none is left.
    fn focus_at(&mut self, index: usize, window: &mut Window, cx: &mut App) {
        let last = self.arrangement.len().checked_sub(1);
        match last.map(|last| self.arrangement.widgets()[index.min(last)].id.clone()) {
            Some(id) => self.focus_widget(&id, window, cx),
            None => self.focus_add_menu(window, cx),
        }
    }

    fn add_menu(&self, cx: &mut Context<'_, Self>) -> MenuButton {
        let texts = Texts::of(cx);
        let this = cx.entity().downgrade();
        MenuButton::new(
            ElementId::NamedChild(std::sync::Arc::new(self.id.clone().into()), "add".into()),
            words::add_widget(texts),
            move |_, cx| {
                let Some(entity) = this.upgrade() else {
                    return Menu::new();
                };
                let dashboard = entity.read(cx);
                let mut menu = Menu::new();
                let missing: Vec<&WidgetSpec> = dashboard
                    .catalog
                    .iter()
                    .filter(|s| !dashboard.arrangement.contains(&s.id))
                    .collect();
                if missing.is_empty() {
                    menu = menu.item(MenuItem::new(words::all_shown(texts)).disabled(true));
                }
                for spec in missing {
                    let (this, id) = (this.clone(), spec.id.clone());
                    menu = menu.item(MenuItem::new(spec.title.clone()).on_select(move |_, cx| {
                        this.update(cx, |d, cx| d.add(&id, cx)).ok();
                    }));
                }
                let is_default = dashboard.arrangement == dashboard.default;
                let reset = this.clone();
                menu.separator().item(
                    MenuItem::new(words::reset(texts))
                        .disabled(is_default)
                        .on_select(move |_, cx| {
                            reset.update(cx, |d, cx| d.reset(cx)).ok();
                        }),
                )
            },
        )
        .track_focus(&self.add_focus)
    }

    /// The menu of the widget `id`, as it stands when it opens.
    fn widget_menu(
        this: &crate::gpui::WeakEntity<Self>,
        id: &str,
        _window: &mut Window,
        cx: &mut App,
    ) -> Menu {
        let texts = Texts::of(cx);
        let Some(entity) = this.upgrade() else {
            return Menu::new();
        };
        let dashboard = entity.read(cx);
        let Some(index) = dashboard.arrangement.index_of(id) else {
            return Menu::new();
        };
        let last = dashboard.arrangement.len() - 1;
        let size = dashboard.arrangement.size_of(id).unwrap_or_default();
        let sizes = dashboard
            .spec(id)
            .map(|s| s.sizes.clone())
            .unwrap_or_default();
        let step = |delta: isize| {
            let (this, id) = (this.clone(), id.to_owned());
            move |_: &mut Window, cx: &mut App| {
                this.update(cx, |d, cx| d.move_by(&id, delta, cx)).ok();
            }
        };
        // Left is earlier in a left-to-right language, later in a right-to-left one,
        // whose grid is mirrored.
        let left = if crate::l10n::Locale::current(cx).right_to_left() {
            1
        } else {
            -1
        };
        let at_end = |delta: isize| if delta < 0 { index == 0 } else { index == last };
        let mut menu = Menu::new()
            .item(
                MenuItem::new(words::move_left(texts))
                    .shortcut(words::alt_arrow(false, texts))
                    .disabled(at_end(left))
                    .on_select(step(left)),
            )
            .item(
                MenuItem::new(words::move_right(texts))
                    .shortcut(words::alt_arrow(true, texts))
                    .disabled(at_end(-left))
                    .on_select(step(-left)),
            )
            .separator();
        if sizes.len() > 1 {
            for option in sizes {
                let (this, id) = (this.clone(), id.to_owned());
                menu = menu.item(
                    MenuItem::new(option.label(texts))
                        .toggle(option == size)
                        .on_select(move |_, cx| {
                            this.update(cx, |d, cx| d.resize(&id, option, cx)).ok();
                        }),
                );
            }
        }
        let (this, id) = (this.clone(), id.to_owned());
        menu.item(
            MenuItem::new(words::remove(texts))
                .destructive()
                .on_select(move |window, cx| {
                    this.update(cx, |d, cx| d.remove(&id, window, cx)).ok();
                }),
        )
    }

    fn widget(
        &mut self,
        spec: WidgetSpec,
        placed: Placed,
        cell: GridCell,
        compact: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let t = tokens(cx);
        let role = t.color.role;
        let texts = Texts::of(cx);
        let content = (spec.render)(placed.size, window, cx);
        let focus = self.handle(&placed.id, cx);
        let menu_focus = self.menu_handle(&placed.id, cx);
        let revealed = compact || focus.contains_focused(window, cx);
        let group: SharedString = format!("{}-widget-{}", self.id, placed.id).into();
        let this = cx.entity().downgrade();
        let menu_id = placed.id.clone();
        let menu = div()
            .flex_none()
            .when(!revealed, |el| el.opacity(0.))
            .group_hover(group.clone(), |s| s.opacity(1.))
            .child(
                MenuButton::new(
                    ElementId::Name(format!("{group}-menu").into()),
                    words::options(texts),
                    {
                        let this = this.clone();
                        move |window, cx| Self::widget_menu(&this, &menu_id, window, cx)
                    },
                )
                .icon(Icon::More)
                .track_focus(&menu_focus),
            );
        let key_id = placed.id.clone();
        let drop_id = placed.id.clone();
        let selector = format!("dashboard-widget-{}", placed.id);
        let dragged = DraggedWidget {
            dashboard: cx.entity_id(),
            id: placed.id.clone(),
            title: spec.title.clone(),
        };
        let dashboard = cx.entity_id();
        let card = frame(
            ElementId::Name(group.clone()),
            spec.title.clone(),
            content,
            Some(menu.into_any_element()),
            cx,
        )
        .group(group)
        .debug_selector(move || selector)
        .track_focus(&focus)
        .role(crate::gpui::Role::Group)
        .aria_label(spec.title.clone())
        .focus_visible(move |s| s.border_color(role.focus))
        // Placed by its lines (GPUI's span would reset the start to auto placement).
        .col_start(cell.column as i16 + 1)
        .col_end((cell.column + cell.columns) as i16 + 1)
        .row_start(cell.row as i16 + 1)
        .row_end((cell.row + cell.rows) as i16 + 1)
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            let m = &event.keystroke.modifiers;
            if !m.alt || m.control || m.shift || m.platform {
                return;
            }
            // The grid is mirrored right to left: the arrows follow what the eye sees.
            let rtl = crate::l10n::Locale::current(cx).right_to_left();
            let direction = match (event.keystroke.key.as_str(), rtl) {
                ("up", _) => Direction::Up,
                ("down", _) => Direction::Down,
                ("left", false) | ("right", true) => Direction::Left,
                ("right", false) | ("left", true) => Direction::Right,
                _ => return,
            };
            cx.stop_propagation();
            this.move_toward(&key_id, direction, window, cx);
        }))
        .on_drag(dragged, |dragged, _, _, cx| {
            let title = dragged.title.clone();
            cx.new(|_| DragPreview { title })
        })
        .can_drop(move |value, _, _| {
            value
                .downcast_ref::<DraggedWidget>()
                .is_some_and(|w| w.dashboard == dashboard)
        })
        .drag_over::<DraggedWidget>(move |s, _, _, _| {
            s.border_color(role.accent).bg(role.accent_tint)
        })
        .on_drop(
            cx.listener(move |this, dragged: &DraggedWidget, window, cx| {
                let Some(to) = this.arrangement.index_of(&drop_id) else {
                    return;
                };
                if this.arrangement.move_to(&dragged.id, to) {
                    this.changed(cx);
                    this.focus_widget(&dragged.id, window, cx);
                }
            }),
        );
        context_menu(card, window, move |window, cx| {
            Self::widget_menu(&this, &placed.id, window, cx)
        })
    }
}

impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let m = t.metrics;
        let texts = Texts::of(cx);
        let breakpoint = Breakpoint::of(window);
        let columns = grid_columns(breakpoint);
        let mut cells = self.arrangement.place(columns);
        // A right-to-left language reads the grid from the right.
        if crate::l10n::Locale::current(cx).right_to_left() {
            for cell in &mut cells {
                cell.column = mirrored_column(*cell, columns);
            }
        }
        let rows = Arrangement::rows(&cells);
        let unit = row_height(t.density);
        let placed: Vec<(WidgetSpec, Placed, GridCell)> = self
            .arrangement
            .widgets()
            .iter()
            .zip(cells)
            .filter_map(|(placed, cell)| {
                let spec = self.spec(&placed.id)?.clone();
                Some((spec, placed.clone(), cell))
            })
            .collect();
        let widgets: Vec<AnyElement> = placed
            .into_iter()
            .map(|(spec, placed, cell)| {
                self.widget(spec, placed, cell, breakpoint.is_compact(), window, cx)
            })
            .collect();
        let toolbar = div()
            .flex()
            .items_center()
            .gap(space::S8)
            .min_h(m.control)
            .children(
                self.title
                    .clone()
                    .map(|title| div().min_w_0().child(page_heading(title))),
            )
            .child(div().flex_1())
            .children(self.actions.clone().map(|f| f(window, cx)))
            .child(
                div()
                    .debug_selector(|| "dashboard-add".into())
                    .child(self.add_menu(cx)),
            );
        let body = if self.arrangement.is_empty() {
            EmptyState::nothing_yet(
                ElementId::Name(format!("{}-empty", self.id).into()),
                words::empty_title(texts),
            )
            .icon(Icon::Dashboard)
            .body(words::empty_body(texts))
            .action(
                words::reset(texts),
                cx.listener(|this, _, _, cx| this.reset(cx)),
            )
            .into_any_element()
        } else {
            let dashboard = cx.entity_id();
            div()
                .id(ElementId::Name(format!("{}-grid", self.id).into()))
                .grid()
                .grid_cols(columns)
                .grid_rows(rows)
                .gap(m.gap)
                .w_full()
                .h(unit * rows as f32 + m.gap * rows.saturating_sub(1) as f32)
                .children(widgets)
                // Dropped between widgets: to the end.
                .can_drop(move |value, _, _| {
                    value
                        .downcast_ref::<DraggedWidget>()
                        .is_some_and(|w| w.dashboard == dashboard)
                })
                .on_drop(cx.listener(|this, dragged: &DraggedWidget, window, cx| {
                    let last = this.arrangement.len().saturating_sub(1);
                    if this.arrangement.move_to(&dragged.id, last) {
                        this.changed(cx);
                        this.focus_widget(&dragged.id, window, cx);
                    }
                }))
                .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(m.gap)
            .w_full()
            .child(toolbar)
            .child(body)
    }
}

/// The column a cell starts in on a grid of `columns` laid out right to left.
pub(crate) fn mirrored_column(cell: GridCell, columns: u16) -> u16 {
    columns.saturating_sub(cell.column + cell.columns)
}
