//! Menus: from a button ([`MenuButton`]) and on right click, Shift+F10 or the Menu key
//! ([`context_menu`]). gpui-component's popup menu draws and drives them (arrow keys,
//! Enter, Esc, a click outside); the kit gives it its items.

use std::rc::Rc;

use super::{Emphasis, OverlayKind, action_button, as_bottom_sheet};
use crate::gpui::component::Selectable;
use crate::gpui::component::menu::{ContextMenuExt as _, DropdownMenu, PopupMenu, PopupMenuItem};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Context, DismissEvent, Div, ElementId, FocusHandle, Interactivity,
    KeyDownEvent, Pixels, SharedString, Stateful, StyleRefinement, Window, div,
};
use crate::icons::{Icon, IconSize};
use crate::parts::{TypeScale as _, icon};
use crate::{space, tokens};

type Select = Rc<dyn Fn(&mut Window, &mut App)>;
type BuildMenu = Rc<dyn Fn(&mut Window, &mut App) -> Menu>;

/// One menu item: a label (a verb or the thing it switches), optionally its shortcut,
/// a check when it toggles, and whether it destroys something.
#[derive(Clone)]
pub struct MenuItem {
    label: SharedString,
    shortcut: Option<SharedString>,
    toggle: Option<bool>,
    destructive: bool,
    disabled: bool,
    on_select: Option<Select>,
}

impl MenuItem {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            shortcut: None,
            toggle: None,
            destructive: false,
            disabled: false,
            on_select: None,
        }
    }

    /// The key that runs it without the menu, shown on the right ("Ctrl+D"), as text.
    /// Prefer [`Self::shortcut_for`], which reads it from the shortcut registry.
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Show the keystroke the shortcut registry has for `action` (none when it is not
    /// registered): the menu and the shortcut never disagree.
    pub fn shortcut_for(mut self, action: &dyn crate::gpui::Action, cx: &App) -> Self {
        self.shortcut = crate::keyboard::shortcut_text(action, cx);
        self
    }

    /// The shortcut text shown on the right, if any.
    pub fn shortcut_label(&self) -> Option<&SharedString> {
        self.shortcut.as_ref()
    }

    /// It switches something on and off; `on` shows a check.
    pub fn toggle(mut self, on: bool) -> Self {
        self.toggle = Some(on);
        self
    }

    /// It deletes or discards something: the menu puts it last, after a separator, in
    /// the bad status's text colour. Guard the action itself with [`super::Removal`].
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_select(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn label(&self) -> &SharedString {
        &self.label
    }

    pub fn is_destructive(&self) -> bool {
        self.destructive
    }
}

/// What a menu holds, in order.
#[derive(Clone)]
pub enum MenuEntry {
    Item(MenuItem),
    Separator,
}

/// A menu's items. Built fresh each time the menu opens, so toggles show their state.
#[derive(Clone, Default)]
pub struct Menu {
    entries: Vec<MenuEntry>,
}

impl Menu {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn item(mut self, item: MenuItem) -> Self {
        self.entries.push(MenuEntry::Item(item));
        self
    }

    /// A line between groups of items.
    pub fn separator(mut self) -> Self {
        self.entries.push(MenuEntry::Separator);
        self
    }

    /// The entries as the menu shows them: the others in order, then a separator and
    /// the destructive items. No separator leads, trails or doubles.
    pub fn arranged(&self) -> Vec<MenuEntry> {
        let (destructive, others): (Vec<_>, Vec<_>) = self
            .entries
            .iter()
            .cloned()
            .partition(|e| matches!(e, MenuEntry::Item(item) if item.destructive));
        let mut out: Vec<MenuEntry> = Vec::new();
        for entry in others {
            let separator = matches!(entry, MenuEntry::Separator);
            if separator && (out.is_empty() || matches!(out.last(), Some(MenuEntry::Separator))) {
                continue;
            }
            out.push(entry);
        }
        if matches!(out.last(), Some(MenuEntry::Separator)) {
            out.pop();
        }
        if !destructive.is_empty() && !out.is_empty() {
            out.push(MenuEntry::Separator);
        }
        out.extend(destructive);
        out
    }

    fn items(&self) -> Vec<MenuItem> {
        self.arranged()
            .into_iter()
            .filter_map(|e| match e {
                MenuEntry::Item(item) => Some(item),
                MenuEntry::Separator => None,
            })
            .collect()
    }

    /// Fill gpui-component's popup menu with these items.
    fn fill(self, mut menu: PopupMenu, cx: &App) -> PopupMenu {
        let _ = cx;
        menu = menu.min_w(crate::gpui::px(192.));
        for entry in self.arranged() {
            menu = match entry {
                MenuEntry::Separator => menu.separator(),
                MenuEntry::Item(item) => {
                    let MenuItem {
                        label,
                        shortcut,
                        toggle,
                        destructive,
                        disabled,
                        on_select,
                    } = item;
                    menu.item(
                        PopupMenuItem::element(move |_, cx| {
                            item_row(label.clone(), shortcut.clone(), destructive, cx)
                        })
                        .checked(toggle == Some(true))
                        .disabled(disabled)
                        .when_some(on_select, |item, f| {
                            item.on_click(move |_, window, cx| f(window, cx))
                        }),
                    )
                }
            };
        }
        menu
    }

    /// Fill `menu` as the open overlay: closes whatever overlay was open.
    fn open_in(
        self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<'_, PopupMenu>,
    ) -> PopupMenu {
        let weak = cx.entity().downgrade();
        let key = ElementId::NamedInteger("kit-menu".into(), cx.entity_id().as_u64());
        super::claim(
            OverlayKind::Menu,
            key,
            move |_, cx| {
                if let Some(menu) = weak.upgrade() {
                    menu.update(cx, |_, cx| cx.emit(DismissEvent));
                }
            },
            window,
            cx,
        );
        self.fill(menu, cx)
    }
}

/// A menu item's content: the label, then its shortcut on the right.
fn item_row(
    label: SharedString,
    shortcut: Option<SharedString>,
    destructive: bool,
    cx: &App,
) -> Div {
    let t = tokens(cx);
    let role = t.color.role;
    div()
        .flex()
        .flex_1()
        .items_center()
        .gap(space::S24)
        .h(t.metrics.table_row)
        .type_body()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(destructive, |d| d.text_color(role.bad.text))
                .child(label),
        )
        .children(shortcut.map(|s| {
            div()
                .flex_none()
                .type_caption()
                .text_color(role.muted)
                .child(s)
        }))
}

/// A button that opens a menu below it; on a phone's width, a bottom sheet.
#[derive(IntoElement)]
pub struct MenuButton {
    id: ElementId,
    label: SharedString,
    icon: Option<Icon>,
    focus: Option<FocusHandle>,
    fit: Vec<SharedString>,
    build: BuildMenu,
}

impl MenuButton {
    /// `build` runs each time the menu opens.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        build: impl Fn(&mut Window, &mut App) -> Menu + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            focus: None,
            fit: Vec::new(),
            build: Rc::new(build),
        }
    }

    /// Draw the trigger as this icon alone (a ghost control square), the label its
    /// tooltip: for a menu of options on a thing ("Widget options").
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The labels the button may show (the options of a sort, of a picked value): it
    /// keeps the width of the widest, so picking another does not move what follows.
    pub fn fit_labels(mut self, labels: impl IntoIterator<Item = SharedString>) -> Self {
        self.fit = labels.into_iter().collect();
        self
    }

    /// Give the button this focus handle (to focus it from elsewhere).
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }
}

impl RenderOnce for MenuButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let build = self.build;
        let widest = self
            .fit
            .iter()
            .chain(std::iter::once(&self.label))
            .map(|label| crate::parts::label_width(label, window, cx))
            .fold(crate::gpui::px(0.), crate::gpui::Pixels::max);
        let button = match self.icon {
            Some(glyph) => {
                crate::parts::Button::icon_only(self.id.clone(), icon(glyph)).tooltip(self.label)
            }
            None => action_button(self.id.clone(), self.label, Emphasis::Secondary)
                .when(!self.fit.is_empty(), |b| b.label_width(widest.ceil()))
                .dropdown_caret(true),
        }
        .when_some(self.focus, |b, focus| b.track_focus(&focus));
        if as_bottom_sheet(window) {
            button
                .on_click(move |_, window, cx| {
                    let menu = build(window, cx);
                    open_menu_sheet(menu, window, cx);
                })
                .into_any_element()
        } else {
            MenuTrigger {
                base: div().id(self.id),
                // The menu opens on the press and on Enter or Space; the click itself
                // does nothing more, but makes the button a Tab stop.
                button: button.on_click(|_, _, _| {}),
            }
            .dropdown_menu(move |menu, window, cx| build(window, cx).open_in(menu, window, cx))
            .into_any_element()
        }
    }
}

/// The kit's button as the trigger of gpui-component's dropdown menu, which takes an
/// interactive element: the button in a box that carries the menu's interactivity.
#[derive(IntoElement)]
struct MenuTrigger {
    base: Stateful<Div>,
    button: crate::parts::Button,
}

impl Styled for MenuTrigger {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for MenuTrigger {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl Selectable for MenuTrigger {
    fn selected(mut self, selected: bool) -> Self {
        self.button = self.button.selected(selected);
        self
    }

    fn is_selected(&self) -> bool {
        self.button.is_selected()
    }
}

impl DropdownMenu for MenuTrigger {}

impl RenderOnce for MenuTrigger {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.base.flex_none().child(self.button)
    }
}

/// Give `element` a context menu: right click, Shift+F10 or the Menu key while focus is
/// on or in it. `build` runs each time it opens. On a phone's width the menu opens as a
/// bottom sheet.
pub fn context_menu<E>(
    element: E,
    window: &Window,
    build: impl Fn(&mut Window, &mut App) -> Menu + 'static,
) -> AnyElement
where
    E: InteractiveElement + ParentElement + Styled + IntoElement + 'static,
{
    if as_bottom_sheet(window) {
        let build = Rc::new(build);
        let on_key = build.clone();
        let mut element = element;
        element.interactivity().on_mouse_down(
            crate::gpui::MouseButton::Right,
            move |_, window, cx| {
                cx.stop_propagation();
                open_menu_sheet(build(window, cx), window, cx);
            },
        );
        element.interactivity().on_action(
            move |_: &crate::gpui::component::menu::ShowContextMenu, window, cx| {
                open_menu_sheet(on_key(window, cx), window, cx);
            },
        );
        element.into_any_element()
    } else {
        element
            .context_menu(move |menu, window, cx| build(window, cx).open_in(menu, window, cx))
            .into_any_element()
    }
}

/// The menu as a bottom sheet: one row per item, a list row high (a finger's target),
/// Up and Down move between them, Enter or Space chooses, Esc closes.
pub(crate) fn open_menu_sheet(menu: Menu, window: &mut Window, cx: &mut App) {
    let t = tokens(cx);
    let items = menu.items();
    let handles: Rc<Vec<FocusHandle>> = Rc::new(items.iter().map(|_| cx.focus_handle()).collect());
    let rows = items.len() as f32;
    let height: Pixels = t.metrics.list_row * rows + space::S8 * 2. + space::S16;
    let items = Rc::new(items);
    let first = handles.first().cloned();
    super::sheet::open_bottom_sheet(
        OverlayKind::Menu,
        height,
        true,
        move |window, cx| menu_rows(&items, &handles, window, cx),
        window,
        cx,
    );
    if let Some(first) = first {
        window.defer(cx, move |window, cx| first.focus(window, cx));
    }
}

fn menu_rows(
    items: &Rc<Vec<MenuItem>>,
    handles: &Rc<Vec<FocusHandle>>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let t = tokens(cx);
    let role = t.color.role;
    let rows = items.iter().enumerate().map(|(ix, item)| {
        let handle = handles[ix].clone();
        let focused = handle.is_focused(window);
        let choose = {
            let on_select = item.on_select.clone();
            let disabled = item.disabled;
            move |window: &mut Window, cx: &mut App| {
                if disabled {
                    return;
                }
                use crate::gpui::component::WindowExt as _;
                window.close_sheet(cx);
                if let Some(f) = &on_select {
                    f(window, cx);
                }
            }
        };
        let on_click = choose.clone();
        let keys = handles.clone();
        div()
            .id(("menu-sheet-row", ix))
            .track_focus(&handle)
            .flex()
            .items_center()
            .gap(space::S8)
            .h(t.metrics.list_row)
            .px(space::S12)
            .rounded(t.radius_control)
            .when(focused, |d| d.bg(role.hover))
            .hover(|s| s.bg(role.hover))
            .when(item.disabled, |d| d.text_color(role.faint))
            .on_click(move |_, window, cx| on_click(window, cx))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let step = |delta: isize, window: &mut Window, cx: &mut App| {
                    let next = (ix as isize + delta).clamp(0, keys.len() as isize - 1) as usize;
                    keys[next].focus(window, cx);
                    cx.stop_propagation();
                };
                match event.keystroke.key.as_str() {
                    "enter" | "space" => {
                        cx.stop_propagation();
                        choose(window, cx);
                    }
                    "down" => step(1, window, cx),
                    "up" => step(-1, window, cx),
                    _ => {}
                }
            })
            .child(
                div()
                    .flex_none()
                    .w(crate::gpui::px(16.))
                    .when(item.toggle == Some(true), |d| {
                        d.child(icon(Icon::Done).size(IconSize::Text))
                    }),
            )
            .child(item_row(
                item.label.clone(),
                item.shortcut.clone(),
                item.destructive,
                cx,
            ))
            .into_any_element()
    });
    // The destructive items come last; a line sets them apart.
    let first_destructive = items.iter().position(|i| i.destructive).filter(|&p| p > 0);
    let mut column = div().flex().flex_col();
    for (ix, row) in rows.enumerate() {
        if Some(ix) == first_destructive {
            column = column.child(div().my(space::S4).h(crate::gpui::px(1.)).bg(role.divider));
        }
        column = column.child(row);
    }
    column.into_any_element()
}
