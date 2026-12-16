//! Menus: from a button ([`MenuButton`]) and on right click, Shift+F10 or the Menu key
//! ([`context_menu`]). gpui-component's popup menu draws and drives them (arrow keys,
//! Enter, Esc, a click outside); the kit gives it its items and places it by the
//! placement rule ([`super::placement`]).

use std::cell::Cell;
use std::rc::Rc;

use super::placement::{Anchoring, Measured, POPOVER_GAP, Placement, RING, right_to_left};
use super::{Emphasis, OverlayKind, action_button, as_bottom_sheet};
use crate::gpui::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use crate::gpui::component::popover::Popover;
use crate::gpui::component::{Selectable, Side};
use crate::gpui::prelude::*;
use crate::gpui::{
    Anchor, AnyElement, App, Bounds, Context, DismissEvent, Div, ElementId, Entity, FocusHandle,
    Focusable as _, KeyDownEvent, Pixels, SharedString, Window, div, px, rems,
};
use crate::icons::{Icon, IconSize};
use crate::parts::{TypeScale as _, icon};
use crate::{space, tokens};

type Select = Rc<dyn Fn(&mut Window, &mut App)>;
type BuildMenu = Rc<dyn Fn(&mut Window, &mut App) -> Menu>;
/// What fills gpui-component's popup menu as it opens.
pub(crate) type Fill = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<'_, PopupMenu>) -> PopupMenu>;

/// A menu's least width.
const MIN_WIDTH: Pixels = px(192.);

/// Where a labelled button's label starts: its border and its padding
/// ([`crate::parts::Button`], outline).
const BUTTON_LABEL_INSET: Pixels = px(13.);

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

    /// Fill gpui-component's popup menu with these items. With `label_at`, the items'
    /// text starts that far in from the menu's edge (where its button's label starts)
    /// and checks stand at the end.
    fn fill(self, mut menu: PopupMenu, label_at: Option<LabelAt>, cx: &App) -> PopupMenu {
        let rtl = right_to_left(cx);
        if label_at.is_some() {
            menu = menu.check_side(Side::Right);
        }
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
                    let label_at = label_at.clone();
                    menu.item(
                        PopupMenuItem::element(move |window, cx| {
                            let row = item_row(label.clone(), shortcut.clone(), destructive, cx);
                            match &label_at {
                                Some(at) => {
                                    let pad = at.pad(window.rem_size(), rtl);
                                    if rtl { row.pr(pad) } else { row.pl(pad) }
                                        .relative()
                                        .child(at.probe())
                                }
                                None => row,
                            }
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
        label_at: Option<LabelAt>,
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
        let _ = window;
        self.fill(menu, label_at, cx)
    }
}

/// Where a menu's items start their text: `at` from the menu's edge, where its button's
/// label starts. gpui-component pads the items in rems, which land on the device's
/// pixels as they may, so the row's own start is measured as drawn and the text padded
/// from there.
#[derive(Clone)]
struct LabelAt {
    at: Pixels,
    /// The menu's measurements: its surface as drawn.
    anchoring: Anchoring,
    /// An item row's bounds as drawn (every row starts at the same place).
    row: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl LabelAt {
    /// The padding before an item's text.
    fn pad(&self, rem: Pixels, rtl: bool) -> Pixels {
        let inset = match (self.row.get(), self.anchoring.popup()) {
            // From the menu's visible edge, its ring.
            (Some(row), Some(menu)) if rtl => menu.right() + RING - row.right(),
            (Some(row), Some(menu)) => row.left() - (menu.left() - RING),
            // Before it is drawn: the menu's padding and an item's (p_1, 0.5 rem).
            _ => rems(0.75).to_pixels(rem),
        };
        (self.at - inset).max(px(0.))
    }

    /// Measures the row it is drawn in.
    fn probe(&self) -> impl IntoElement + use<> {
        let row = self.row.clone();
        crate::gpui::canvas(
            move |bounds, window, _| {
                if row.get() != Some(bounds) {
                    row.set(Some(bounds));
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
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
                .debug_selector(|| "kit-menu-label".into())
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
            .fold(px(0.), Pixels::max);
        let labelled = self.icon.is_none();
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
            return button
                .on_click(move |_, window, cx| {
                    let menu = build(window, cx);
                    open_menu_sheet(menu, window, cx);
                })
                .into_any_element();
        }
        // A labelled button's menu starts its items' text under the button's label.
        let anchoring = Anchoring::of(&menu_key(&self.id), window, cx);
        let label_at = labelled.then(|| LabelAt {
            at: BUTTON_LABEL_INSET,
            anchoring: anchoring.clone(),
            row: Rc::default(),
        });
        AnchoredMenu {
            id: self.id,
            anchoring: Some(anchoring),
            // The menu opens on the press and on Enter or Space; the click itself does
            // nothing more, but makes the button a Tab stop.
            control: button.on_click(|_, _, _| {}),
            fill: Rc::new(move |menu, window, cx| {
                build(window, cx).open_in(menu, label_at.clone(), window, cx)
            }),
        }
        .into_any_element()
    }
}

/// gpui-component's popup menu from `control`, placed by the placement rule and at
/// least as wide as the control. The kit's menu button and the table's column chooser
/// open theirs this way.
#[derive(IntoElement)]
pub(crate) struct AnchoredMenu<T: Selectable + IntoElement + 'static> {
    pub(crate) id: ElementId,
    /// Its measurements, when the caller reads them too (else its own).
    pub(crate) anchoring: Option<Anchoring>,
    pub(crate) control: T,
    pub(crate) fill: Fill,
}

/// The key of the menu opened from the control `id`.
fn menu_key(id: &ElementId) -> ElementId {
    ElementId::Name(format!("kit-menu-{id:?}").into())
}

/// The open menu, kept while it is open so its selection and scroll stay.
#[derive(Default)]
struct OpenMenu(Option<Entity<PopupMenu>>);

impl<T: Selectable + IntoElement + 'static> RenderOnce for AnchoredMenu<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = menu_key(&self.id);
        let anchoring = self
            .anchoring
            .unwrap_or_else(|| Anchoring::of(&key, window, cx));
        let placement = anchoring.placement(window, cx);
        let open = window.use_keyed_state(
            ElementId::NamedChild(std::sync::Arc::new(key.clone()), "menu".into()),
            cx,
            |_, _| OpenMenu::default(),
        );
        let fill = self.fill;
        let trigger = Measured {
            control: self.control,
            anchoring: anchoring.clone(),
        };
        Popover::new(key)
            .appearance(false)
            // The menu closes itself on a press outside it.
            .overlay_closable(false)
            .trigger(trigger)
            .anchor(placement.map_or(Anchor::TopLeft, Placement::anchor))
            .offset(POPOVER_GAP)
            // Until it has been measured once it is drawn unseen, so it never shows in
            // the wrong place for a frame.
            .when(placement.is_none(), |p| p.opacity(0.))
            .content(move |_, window, cx| {
                let menu = match open.read(cx).0.clone() {
                    Some(menu) => menu,
                    None => {
                        let fill = fill.clone();
                        // As wide as its control at least, never wider than an edge's
                        // room (gpui-component's widest otherwise).
                        let widest = anchoring
                            .widest(window)
                            .unwrap_or(px(f32::MAX))
                            .min(rems(31.25).to_pixels(window.rem_size()));
                        // Its ring as wide as the control: the surface 2 px narrower.
                        let control = anchoring
                            .trigger()
                            .map_or(px(0.), |b| b.size.width - RING * 2.);
                        let least = MIN_WIDTH.max(control).min(widest);
                        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
                            fill(menu.min_w(least).max_w(widest), window, cx)
                        });
                        open.update(cx, |open, _| open.0 = Some(menu.clone()));
                        menu.focus_handle(cx).focus(window, cx);
                        // Its dismissal closes the popover and drops the menu, so the
                        // next opening builds it afresh (toggles show their state).
                        let popover = cx.entity().downgrade();
                        let open = open.downgrade();
                        window
                            .subscribe(&menu, cx, move |_, _: &DismissEvent, window, cx| {
                                if let Some(popover) = popover.upgrade() {
                                    popover.update(cx, |p, cx| p.dismiss(window, cx));
                                }
                                open.update(cx, |open, _| open.0 = None).ok();
                            })
                            .detach();
                        menu
                    }
                };
                // gpui-component's menu draws its own surface and ring: a bare box one
                // ring wider around it is what gets anchored.
                div().p(RING).child(
                    div()
                        .debug_selector(|| "kit-menu-surface".into())
                        .relative()
                        .child(menu)
                        .child(anchoring.popup_probe()),
                )
            })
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
            .context_menu(move |menu, window, cx| build(window, cx).open_in(menu, None, window, cx))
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
