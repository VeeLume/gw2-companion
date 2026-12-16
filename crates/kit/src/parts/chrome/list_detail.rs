use crate::gpui::component::{WindowExt as _, h_resizable, resizable_panel};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Context, ElementId, Entity, EventEmitter, Pixels, SharedString, Window,
    canvas, div, px,
};
use crate::keyboard::{Region, RegionExt as _};
use crate::parts::{ListScroll, Reveal};

/// The narrowest a list gets beside its detail.
pub const LIST_MIN_WIDTH: Pixels = px(240.);
/// The narrowest and widest the user can make a detail pane.
pub const DETAIL_MIN_WIDTH: Pixels = px(280.);
pub const DETAIL_MAX_WIDTH: Pixels = px(720.);
/// Below this much room the detail stops sitting beside its list.
pub const STACK_BELOW: Pixels = px(600.);

/// What [`ListDetailState`] tells the view that owns it.
#[derive(Clone, Debug, PartialEq)]
pub enum ListDetailEvent {
    /// The user dragged the splitter: the detail pane's new width, for the app to
    /// store and pass back to [`ListDetailState::new`] next time.
    Resized(Pixels),
    /// A press outside the list and its detail closed the detail
    /// ([`ListDetail::dismiss_on_outside_click`]): nothing is selected now; the app
    /// clears its own selection (the table's, its route) to match.
    Dismissed,
}

/// The selection behind a [`ListDetail`], its detail pane's width, and whether it is
/// stacked (too narrow for the detail beside the list: the detail then shows alone,
/// with a Back button in the title bar, see [`Self::detail_alone`]).
///
/// It holds the list's scroll ([`Self::scroll`]): give it to the list
/// ([`crate::parts::Table::scroll`], [`crate::parts::RowList::scroll`]) and selecting
/// a record here brings it into view there, by its key.
pub struct ListDetailState {
    selected: Option<SharedString>,
    detail_width: Pixels,
    stacked: bool,
    scroll: ListScroll,
}

impl EventEmitter<ListDetailEvent> for ListDetailState {}

impl ListDetailState {
    /// `detail_width` is the width the app stored from [`ListDetailEvent::Resized`],
    /// or its default.
    pub fn new(detail_width: Pixels) -> Self {
        Self {
            selected: None,
            detail_width: detail_width.clamp(DETAIL_MIN_WIDTH, DETAIL_MAX_WIDTH),
            stacked: false,
            scroll: ListScroll::new(),
        }
    }

    /// The list's scroll: give it to the list so selecting here reveals the record
    /// there.
    pub fn scroll(&self) -> &ListScroll {
        &self.scroll
    }

    pub fn selected(&self) -> Option<&SharedString> {
        self.selected.as_ref()
    }

    /// Select the record `id` (a key of the list's) and bring it into view with the
    /// least scroll ([`Reveal::Nearest`]: the user moved to it in the list); nothing
    /// with `None`.
    pub fn select(&mut self, id: Option<SharedString>, cx: &mut Context<'_, Self>) {
        self.select_revealing(id, Reveal::Nearest, cx);
    }

    /// Select the record `id` and bring it into view as `reveal` says:
    /// [`Reveal::Center`] for a record opened from elsewhere (a link, a search hit),
    /// so what is around it shows too.
    pub fn select_revealing(
        &mut self,
        id: Option<SharedString>,
        reveal: Reveal,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(id) = &id {
            self.scroll.scroll_to(id.clone(), reveal);
        }
        if self.selected != id {
            self.selected = id;
            cx.notify();
        }
    }

    /// Back from a detail shown alone: nothing selected.
    pub fn back(&mut self, cx: &mut Context<'_, Self>) {
        self.select(None, cx);
    }

    pub fn detail_width(&self) -> Pixels {
        self.detail_width
    }

    /// Too narrow for the detail beside the list, as measured in the last frame.
    pub fn stacked(&self) -> bool {
        self.stacked
    }

    /// The detail shows alone: stacked, with something selected. The title bar shows
    /// a Back button that calls [`Self::back`].
    pub fn detail_alone(&self) -> bool {
        self.stacked && self.selected.is_some()
    }

    /// Whether `width` of room stacks the detail over its list.
    pub fn stacks_at(width: Pixels) -> bool {
        width < STACK_BELOW
    }
}

/// A list (or table) with the selected record's detail beside it, split by a
/// resizable divider whose width the app keeps ([`ListDetailEvent::Resized`]). With
/// less room than [`STACK_BELOW`], the detail opens as its own view instead: the list
/// alone until something is selected, then the detail alone (with Back in the title
/// bar, see [`ListDetailState::detail_alone`]).
///
/// The view renders the detail for [`ListDetailState::selected`] and passes it in;
/// with nothing selected beside the list, the `empty` element shows in its place, or,
/// without one, the list takes the whole width ([`super::ListPage`] does so).
///
/// Whether a press outside closes the detail is the app's choice
/// ([`Self::dismiss_on_outside_click`], off unless set). Outside means outside both
/// panes: a press in the list selects, sorts or scrolls there and keeps the detail.
#[derive(IntoElement)]
pub struct ListDetail {
    id: ElementId,
    state: Entity<ListDetailState>,
    list: AnyElement,
    detail: Option<AnyElement>,
    empty: Option<AnyElement>,
    dismiss_outside: bool,
}

impl ListDetail {
    pub fn new(
        id: impl Into<ElementId>,
        state: &Entity<ListDetailState>,
        list: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            list: list.into_any_element(),
            detail: None,
            empty: None,
            dismiss_outside: false,
        }
    }

    /// Whether a press outside the list and its detail (the page around them: its
    /// header, a toolbar, empty space) closes the detail beside the list; no unless
    /// set. The state then selects nothing and emits [`ListDetailEvent::Dismissed`].
    /// A press that closes a menu, popover or dialog does not, nor does one while the
    /// detail shows alone (stacked; Back closes it there).
    pub fn dismiss_on_outside_click(mut self, dismiss: bool) -> Self {
        self.dismiss_outside = dismiss;
        self
    }

    /// The selected record's detail; pass none while nothing is selected.
    pub fn detail(mut self, detail: Option<impl IntoElement>) -> Self {
        self.detail = detail.map(IntoElement::into_any_element);
        self
    }

    /// What the detail pane shows beside the list while nothing is selected; without
    /// it the list takes the whole width then.
    pub fn empty(mut self, empty: impl IntoElement) -> Self {
        self.empty = Some(empty.into_any_element());
        self
    }
}

impl RenderOnce for ListDetail {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The detail pane is a region (F6), while it shows a record.
        let detail_region = |window: &mut Window, cx: &mut App| {
            window.with_element_namespace(self.id.clone(), |window| {
                div()
                    .id("detail-pane")
                    .region(Region::Detail, window, cx)
                    .size_full()
                    .min_w_0()
            })
        };
        let state = self.state.read(cx);
        let stacked = state.stacked;
        let width = state.detail_width;
        let has_detail = self.detail.is_some() && state.selected.is_some();
        let measure = {
            let state = self.state.clone();
            canvas(
                move |bounds, window, cx| {
                    let stacked = ListDetailState::stacks_at(bounds.size.width);
                    let changed = state.update(cx, |state, _| {
                        let changed = state.stacked != stacked;
                        state.stacked = stacked;
                        changed
                    });
                    if changed {
                        // The owning view reads `stacked` for its title bar: draw again.
                        window.on_next_frame(|window, _| window.refresh());
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        };
        let body = if stacked {
            if has_detail {
                detail_region(window, cx)
                    .children(self.detail)
                    .into_any_element()
            } else {
                div().size_full().child(self.list).into_any_element()
            }
        } else if !has_detail && self.empty.is_none() {
            // Nothing open and nothing to say in its place: the list has the width.
            div()
                .size_full()
                .min_w_0()
                .child(self.list)
                .into_any_element()
        } else {
            let on_resize = {
                let state = self.state.clone();
                move |resizable: &Entity<crate::gpui::component::ResizableState>,
                      _: &mut Window,
                      cx: &mut App| {
                    let Some(&width) = resizable.read(cx).sizes().get(1) else {
                        return;
                    };
                    state.update(cx, |state, cx| {
                        if state.detail_width != width {
                            state.detail_width = width;
                            cx.emit(ListDetailEvent::Resized(width));
                        }
                    });
                }
            };
            let detail = if has_detail { self.detail } else { self.empty };
            div()
                .size_full()
                .child(
                    h_resizable(self.id.clone())
                        .on_resize(on_resize)
                        .child(
                            resizable_panel()
                                .size_range(LIST_MIN_WIDTH..Pixels::MAX)
                                .child(div().size_full().min_w_0().child(self.list)),
                        )
                        .child(
                            resizable_panel()
                                .size(width)
                                .size_range(DETAIL_MIN_WIDTH..DETAIL_MAX_WIDTH)
                                .fixed()
                                .child(if has_detail {
                                    detail_region(window, cx)
                                        .children(detail)
                                        .into_any_element()
                                } else {
                                    div()
                                        .size_full()
                                        .min_w_0()
                                        .children(detail)
                                        .into_any_element()
                                }),
                        ),
                )
                .into_any_element()
        };
        let dismiss = (self.dismiss_outside && has_detail && !stacked).then(|| self.state.clone());
        div()
            .id(self.id)
            .relative()
            .size_full()
            .when_some(dismiss, |el, state| {
                el.on_mouse_down_out(move |_, window, cx| {
                    if crate::overlay::press_may_dismiss(window, cx) && !window.has_active_sheet(cx)
                    {
                        state.update(cx, |state, cx| {
                            if state.selected.is_some() {
                                state.select(None, cx);
                                cx.emit(ListDetailEvent::Dismissed);
                            }
                        });
                    }
                })
            })
            .child(body)
            .child(measure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::component::Root;
    use crate::gpui::{self, Modifiers, TestAppContext, VisualTestContext, point, size};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A 100 px header over a list with its detail.
    struct Page {
        split: Entity<ListDetailState>,
        dismiss: bool,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let open = self.split.read(cx).selected().is_some();
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(div().h(px(100.)).w_full())
                .child(
                    div().flex_1().min_h_0().child(
                        ListDetail::new("split", &self.split, div().size_full().child("List"))
                            .dismiss_on_outside_click(self.dismiss)
                            .detail(open.then(|| div().size_full().child("Detail"))),
                    ),
                )
        }
    }

    fn page(
        dismiss: bool,
        cx: &mut TestAppContext,
    ) -> (
        Entity<ListDetailState>,
        Rc<RefCell<Vec<ListDetailEvent>>>,
        &mut VisualTestContext,
    ) {
        cx.update(crate::init);
        let split = cx.new(|_| ListDetailState::new(px(320.)));
        let events = Rc::new(RefCell::new(Vec::new()));
        let seen = events.clone();
        cx.update(|cx| {
            cx.subscribe(&split, move |_, event: &ListDetailEvent, _| {
                seen.borrow_mut().push(event.clone());
            })
            .detach();
        });
        let state = split.clone();
        let (_, vcx) = cx.add_window_view(move |window, cx| {
            let view = cx.new(|_| Page {
                split: state,
                dismiss,
            });
            Root::new(view, window, cx)
        });
        vcx.simulate_resize(size(px(900.), px(700.)));
        split.update(vcx, |s, cx| s.select(Some("42".into()), cx));
        settle(vcx);
        (split, events, vcx)
    }

    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
    }

    fn press(cx: &mut VisualTestContext, x: f32, y: f32) {
        cx.simulate_click(point(px(x), px(y)), Modifiers::default());
        settle(cx);
    }

    #[gpui::test]
    fn a_press_outside_closes_the_detail_when_asked(cx: &mut TestAppContext) {
        let (split, events, cx) = page(true, cx);
        assert!(!split.read_with(cx, |s, _| s.stacked()), "side by side");
        press(cx, 100., 400.);
        assert!(
            split.read_with(cx, |s, _| s.selected().is_some()),
            "a press in the list keeps it"
        );
        press(cx, 850., 400.);
        assert!(
            split.read_with(cx, |s, _| s.selected().is_some()),
            "a press in the detail keeps it"
        );
        press(cx, 450., 50.);
        assert!(
            split.read_with(cx, |s, _| s.selected().is_none()),
            "a press on the page around them closes it"
        );
        assert_eq!(*events.borrow(), [ListDetailEvent::Dismissed]);
    }

    #[gpui::test]
    fn by_default_the_detail_stays(cx: &mut TestAppContext) {
        let (split, events, cx) = page(false, cx);
        press(cx, 450., 50.);
        assert!(split.read_with(cx, |s, _| s.selected().is_some()));
        assert!(events.borrow().is_empty());
    }

    #[test]
    fn the_detail_stacks_below_the_threshold() {
        assert!(ListDetailState::stacks_at(px(375.)));
        assert!(ListDetailState::stacks_at(STACK_BELOW - px(1.)));
        assert!(!ListDetailState::stacks_at(STACK_BELOW));
        assert!(LIST_MIN_WIDTH + DETAIL_MIN_WIDTH <= STACK_BELOW);
    }

    #[test]
    fn a_stored_width_is_kept_in_range() {
        assert_eq!(
            ListDetailState::new(px(100.)).detail_width(),
            DETAIL_MIN_WIDTH
        );
        assert_eq!(ListDetailState::new(px(400.)).detail_width(), px(400.));
        assert_eq!(
            ListDetailState::new(px(5000.)).detail_width(),
            DETAIL_MAX_WIDTH
        );
    }
}
