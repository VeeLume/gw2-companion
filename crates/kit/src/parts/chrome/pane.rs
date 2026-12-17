//! The header of a pane that shows one record: [`PaneHeader`].

use std::rc::Rc;

use super::RecordViews;
use super::{label_width, text_width};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, ClickEvent, ElementId, Entity, FocusHandle, FontWeight, Pixels, SharedString,
    Window, canvas, div, px,
};
use crate::icons::Icon;
use crate::l10n::kt;
use crate::overlay::{Menu, MenuButton, MenuItem};
use crate::parts::{Button, ButtonVariant, EditableText, Handler, TypeScale as _, icon};
use crate::{space, tokens};

/// What an action does when chosen.
type Select = Rc<dyn Fn(&mut Window, &mut App)>;

/// One thing a pane's record can do: "Mark as ready", "Open customer", "Delete".
/// The header shows its primary action as a button and the others in its overflow
/// menu ([`PaneHeader`]). A list page's main action is one too
/// ([`super::ListPage::action`]).
#[derive(Clone)]
pub struct PaneAction {
    pub(super) label: SharedString,
    pub(super) icon: Option<Icon>,
    shortcut: Option<SharedString>,
    destructive: bool,
    pub(super) disabled: bool,
    pub(super) loading: bool,
    pub(super) on_select: Select,
}

impl PaneAction {
    /// The action's label, a verb first ("Mark as ready"), and what it does.
    pub fn new(
        label: impl Into<SharedString>,
        on_select: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon: None,
            shortcut: None,
            destructive: false,
            disabled: false,
            loading: false,
            on_select: Rc::new(on_select),
        }
    }

    /// An icon before the label, on the header's button (the menu shows labels only).
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The shortcut of `action`, shown beside it in the menu, read from the registry.
    pub fn shortcut_for(mut self, action: &dyn crate::gpui::Action, cx: &App) -> Self {
        self.shortcut = crate::keyboard::shortcut_text(action, cx);
        self
    }

    /// It deletes or discards: the menu shows it last, after a line, in the bad
    /// status's colour. A destructive action is never the primary one.
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// It is running: the header's button shows it ([`Button::loading`]).
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn label(&self) -> &SharedString {
        &self.label
    }

    pub fn is_destructive(&self) -> bool {
        self.destructive
    }

    fn menu_item(&self) -> MenuItem {
        let f = self.on_select.clone();
        let mut item = MenuItem::new(self.label.clone())
            .disabled(self.disabled || self.loading)
            .on_select(move |window, cx| f(window, cx));
        if let Some(shortcut) = self.shortcut.clone() {
            item = item.shortcut(shortcut);
        }
        if self.destructive {
            item = item.destructive();
        }
        item
    }
}

/// The header of a pane that shows one record: the detail beside a list
/// ([`super::ListDetail`]), or a record on a page of its own.
///
/// One row a bar high: Back (only when given: no room is kept for one), the record's
/// title, what is given beside it (a status badge), then its primary action as a
/// button, the other actions in an overflow menu (More actions, destructive ones last
/// after a line) and Close. Under the title, the record's views as tabs
/// ([`RecordViews`]), whose selected tab's line sits on the header's bottom border: a
/// record's views belong to its pane, never to the window's title bar.
///
/// ```ignore
/// PaneHeader::new("order-header", format!("Order {number}"))
///     .badge(toned_badge("Ready", Tone::Good, cx))
///     .primary(PaneAction::new("Mark as delivered", deliver).icon(Icon::Done))
///     .action(PaneAction::new("Open customer", open_customer))
///     .action(PaneAction::new("Delete", delete).destructive())
///     .on_close(close)
///     .views(RecordViews::new("views", views).selected("overview"))
/// ```
#[derive(IntoElement)]
pub struct PaneHeader {
    id: ElementId,
    title: SharedString,
    editor: Option<Entity<EditableText>>,
    menu_focus: Option<FocusHandle>,
    badge: Option<AnyElement>,
    back: Option<Handler<ClickEvent>>,
    primary: Option<PaneAction>,
    actions: Vec<PaneAction>,
    close: Option<Handler<ClickEvent>>,
    views: Option<RecordViews>,
}

impl PaneHeader {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            editor: None,
            menu_focus: None,
            badge: None,
            back: None,
            primary: None,
            actions: Vec::new(),
            close: None,
            views: None,
        }
    }

    /// The title renamed in place: `editor` (in the heading role, holding the title)
    /// stands where the title text would, so a click, Enter or F2 on it, or a menu's
    /// Rename calling [`EditableText::edit`], turns the name itself into a field.
    pub fn title_editor(mut self, editor: Entity<EditableText>) -> Self {
        self.editor = Some(editor);
        self
    }

    /// Give the overflow menu's button this focus handle, to open it from the keyboard
    /// elsewhere (a shortcut) or to put focus back on it.
    pub fn track_menu_focus(mut self, focus: &FocusHandle) -> Self {
        self.menu_focus = Some(focus.clone());
        self
    }

    /// Beside the title: the record's status, as a badge.
    pub fn badge(mut self, badge: impl IntoElement) -> Self {
        self.badge = Some(badge.into_any_element());
        self
    }

    /// A Back button before the title: the record shown alone, on a window too
    /// narrow for its list beside it.
    pub fn on_back(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.back = Some(Rc::new(f));
        self
    }

    /// The action the record is most often opened for, as a button in the header.
    /// A destructive action goes to the menu instead ([`Self::action`]).
    pub fn primary(mut self, action: PaneAction) -> Self {
        if action.destructive {
            self.actions.push(action);
        } else {
            self.primary = Some(action);
        }
        self
    }

    /// A secondary action, in the header's overflow menu.
    pub fn action(mut self, action: PaneAction) -> Self {
        self.actions.push(action);
        self
    }

    /// A Close button at the end: the detail beside a list closes.
    pub fn on_close(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(f));
        self
    }

    /// The record's views, as tabs under the title.
    pub fn views(mut self, views: RecordViews) -> Self {
        self.views = Some(views);
        self
    }

    /// The overflow menu: the secondary actions, destructive ones last after a line.
    pub fn menu(&self) -> Menu {
        self.actions
            .iter()
            .fold(Menu::new(), |menu, action| menu.item(action.menu_item()))
    }

    /// Whether the primary action keeps its button in a header `width` wide: only
    /// while the title still fits whole beside it. Otherwise it leads the overflow
    /// menu, and the title keeps the room.
    fn primary_fits(&self, width: Pixels, window: &Window, cx: &App) -> bool {
        let Some(primary) = &self.primary else {
            return false;
        };
        let t = tokens(cx);
        let control = t.metrics.control;
        let h = t.metrics.header;
        let title = text_width(&self.title, HEADING_REMS, FontWeight::SEMIBOLD, window, cx);
        let button = label_width(&primary.label, window, cx)
            + space::S12 * 2.
            + primary.icon.map_or(px(0.), |_| px(16.) + space::S6);
        let mut needed = h.inset + title + h.gap + button + h.inset;
        if self.back.is_some() {
            // Back and its gap, in place of most of the inset.
            needed += control;
        }
        if self.badge.is_some() {
            needed += px(BADGE_ALLOWANCE) + h.gap;
        }
        // The menu's button (it is there once the primary moves into it) and Close.
        needed += control + h.gap;
        if self.close.is_some() {
            needed += control + h.gap;
        }
        width <= px(0.) || needed <= width
    }
}

/// The heading role's size, in rems.
const HEADING_REMS: f32 = 16. / 14.;
/// What a badge beside the title is taken to need, for [`PaneHeader::primary_fits`].
const BADGE_ALLOWANCE: f32 = 64.;

impl RenderOnce for PaneHeader {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        // The header's width in the last frame: a narrow pane moves the primary
        // action into the menu before the title is cut.
        let room = window.use_keyed_state(
            ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "room".into()),
            cx,
            |_, _| px(0.),
        );
        let width = *room.read(cx);
        if !self.primary_fits(width, window, cx)
            && let Some(primary) = self.primary.take()
        {
            self.actions.insert(0, primary);
        }
        let measure = canvas(
            move |bounds, window, cx| {
                let width = bounds.size.width;
                let changed = room.update(cx, |w, _| {
                    let changed = (*w - width).abs() >= px(0.5);
                    *w = width;
                    changed
                });
                if changed {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let menu = (!self.actions.is_empty()).then(|| self.menu());
        let menu_focus = self.menu_focus.clone();
        let id = self.id.clone();
        let child_id = |name: &'static str| {
            ElementId::NamedChild(std::sync::Arc::new(id.clone()), name.into())
        };
        let back = self.back.map(|f| {
            Button::icon_only(child_id("back"), icon(Icon::Back))
                .tooltip(kt!(cx, "kit-pane-back"))
                .on_click(move |event, window, cx| f(event, window, cx))
        });
        let primary = self.primary.map(|action| {
            let f = action.on_select.clone();
            div()
                .flex_none()
                .debug_selector(|| "pane-primary".into())
                .child(
                    Button::new(child_id("primary"), action.label)
                        .variant(ButtonVariant::Primary)
                        .when_some(action.icon, |b, glyph| b.icon(icon(glyph)))
                        .disabled(action.disabled)
                        .loading(action.loading)
                        .on_click(move |_, window, cx| f(window, cx)),
                )
        });
        let more = menu.map(|menu| {
            div()
                .flex_none()
                .debug_selector(|| "pane-more".into())
                .child(
                    MenuButton::new(
                        child_id("more"),
                        kt!(cx, "kit-pane-more-actions"),
                        move |_, _| menu.clone(),
                    )
                    .icon(Icon::More)
                    .when_some(menu_focus, |b, focus| b.track_focus(&focus)),
                )
        });
        let close = self.close.map(|f| {
            Button::icon_only(child_id("close"), icon(Icon::Close))
                .tooltip(kt!(cx, "kit-pane-close"))
                .on_click(move |event, window, cx| f(event, window, cx))
        });
        let has_back = back.is_some();
        // A title edited in place takes the free room itself (its field grows into it).
        let has_editor = self.editor.is_some();
        let ends_in_icon = close.is_some() || more.is_some();
        let h = t.metrics.header;
        // A bar's metrics ([`crate::parts::bar`]): its height, inset and gap; the
        // divider under the header comes on top of the height.
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(h.gap)
            .h(h.bar)
            // The title starts at the bar's inset; Back, when there is one, sits in
            // that inset's place.
            .pl(if has_back { space::S4 } else { h.inset })
            // More or Close at the end: its glyph on the inset line, not its box.
            .pr(if ends_in_icon {
                h.inset - crate::parts::layout::end_icon_pull(cx)
            } else {
                h.inset
            })
            .children(back)
            .child(
                div()
                    .debug_selector(|| "pane-title".into())
                    .min_w_0()
                    .type_heading()
                    .map(|el| match self.editor {
                        // The rename field cuts its own text off; its frame reaches past
                        // the title's start (so its text stays in place) and must not
                        // be clipped here.
                        Some(editor) => el.flex().flex_1().child(editor),
                        None => el.truncate().child(self.title),
                    }),
            )
            .children(self.badge.map(|b| div().flex_none().child(b)))
            .when(!has_editor, |el| el.child(div().flex_1()))
            .children(primary)
            .children(more)
            .children(close);
        let views = self.views.map(|views| {
            div()
                .debug_selector(|| "pane-views".into())
                .flex()
                .items_end()
                // The first tab's label lines up with the title.
                .ml(h.inset - super::views::TAB_INSET)
                .overflow_hidden()
                .child(views)
        });
        div()
            .id(self.id)
            .debug_selector(|| "pane-header".into())
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .border_b_1()
            .border_color(c.border)
            .child(measure)
            .child(row)
            .children(views)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{self, Context, Render, TestAppContext, VisualTestContext, size};
    use crate::overlay::MenuEntry;
    use crate::parts::RecordView;

    fn noop(_: &mut Window, _: &mut App) {}

    fn labels(menu: &Menu) -> Vec<String> {
        menu.arranged()
            .into_iter()
            .map(|e| match e {
                MenuEntry::Item(item) => item.label().to_string(),
                MenuEntry::Separator => "-".into(),
            })
            .collect()
    }

    #[test]
    fn the_menu_holds_the_other_actions_destructive_last() {
        let header = PaneHeader::new("h", "Order 1042")
            .primary(PaneAction::new("Mark as delivered", noop))
            .action(PaneAction::new("Delete", noop).destructive())
            .action(PaneAction::new("Open customer", noop))
            .action(PaneAction::new("Copy number", noop));
        assert_eq!(
            labels(&header.menu()),
            ["Open customer", "Copy number", "-", "Delete"]
        );
    }

    #[test]
    fn a_destructive_action_is_never_the_primary() {
        let header = PaneHeader::new("h", "Order 1042")
            .primary(PaneAction::new("Delete", noop).destructive());
        assert!(header.primary.is_none());
        assert_eq!(labels(&header.menu()), ["Delete"]);
    }

    struct Host {
        back: bool,
        views: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            let header = PaneHeader::new("header", "Order 1042")
                .primary(PaneAction::new("Mark as delivered", noop).icon(Icon::Done))
                .action(PaneAction::new("Open customer", noop))
                .action(PaneAction::new("Delete", noop).destructive())
                .on_close(|_, _, _| {})
                .when(self.back, |h| h.on_back(|_, _, _| {}))
                .when(self.views, |h| {
                    h.views(
                        RecordViews::new(
                            "views",
                            vec![
                                RecordView::new("overview", "Overview"),
                                RecordView::new("items", "Items"),
                            ],
                        )
                        .selected("overview"),
                    )
                });
            div().size_full().child(header)
        }
    }

    fn open(
        back: bool,
        views: bool,
        width: f32,
        cx: &mut TestAppContext,
    ) -> &mut VisualTestContext {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(move |_, _| Host { back, views });
        cx.simulate_resize(size(px(width), px(300.)));
        // The first frame measures the header, the next one uses it.
        for _ in 0..3 {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            cx.run_until_parked();
        }
        cx
    }

    #[gpui::test]
    fn without_back_the_title_starts_at_the_inset(cx: &mut TestAppContext) {
        let cx = open(false, false, 700., cx);
        let header = cx.debug_bounds("pane-header").unwrap();
        let title = cx.debug_bounds("pane-title").unwrap();
        let h = cx.update(|_, cx| tokens(cx).metrics.header);
        assert_eq!(
            title.left() - header.left(),
            h.inset,
            "no room kept for Back"
        );
        // A bar high, the divider on top of it.
        assert_eq!(header.size.height, h.bar + px(1.));
        assert!(cx.debug_bounds("pane-primary").is_some());
        assert!(cx.debug_bounds("pane-more").is_some());
    }

    #[gpui::test]
    fn back_sits_before_the_title(cx: &mut TestAppContext) {
        let cx = open(true, false, 700., cx);
        let header = cx.debug_bounds("pane-header").unwrap();
        let title = cx.debug_bounds("pane-title").unwrap();
        let control = cx.update(|_, cx| tokens(cx).metrics.control);
        assert!(title.left() - header.left() >= control);
    }

    #[gpui::test]
    fn views_sit_under_the_title_in_the_header(cx: &mut TestAppContext) {
        let cx = open(false, true, 700., cx);
        let header = cx.debug_bounds("pane-header").unwrap();
        let title = cx.debug_bounds("pane-title").unwrap();
        let views = cx.debug_bounds("pane-views").unwrap();
        assert!(views.top() >= title.bottom(), "under the title");
        assert!(views.bottom() <= header.bottom(), "inside the header");
    }

    #[gpui::test]
    fn a_narrow_pane_moves_the_primary_into_the_menu(cx: &mut TestAppContext) {
        let cx = open(false, false, 260., cx);
        assert!(cx.debug_bounds("pane-primary").is_none());
        assert!(cx.debug_bounds("pane-more").is_some());
    }
}
