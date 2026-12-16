use crate::gpui::component::{h_resizable, resizable_panel};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, Context, ElementId, Entity, EventEmitter, Pixels, SharedString, Window,
    canvas, div, px,
};
use crate::keyboard::{Region, RegionExt as _};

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
}

/// The selection behind a [`ListDetail`], its detail pane's width, and whether it is
/// stacked (too narrow for the detail beside the list: the detail then shows alone,
/// with a Back button in the title bar, see [`Self::detail_alone`]).
pub struct ListDetailState {
    selected: Option<SharedString>,
    detail_width: Pixels,
    stacked: bool,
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
        }
    }

    pub fn selected(&self) -> Option<&SharedString> {
        self.selected.as_ref()
    }

    pub fn select(&mut self, id: Option<SharedString>, cx: &mut Context<'_, Self>) {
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
/// with nothing selected beside the list, the `empty` element shows in its place.
#[derive(IntoElement)]
pub struct ListDetail {
    id: ElementId,
    state: Entity<ListDetailState>,
    list: AnyElement,
    detail: Option<AnyElement>,
    empty: Option<AnyElement>,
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
        }
    }

    /// The selected record's detail; pass none while nothing is selected.
    pub fn detail(mut self, detail: Option<impl IntoElement>) -> Self {
        self.detail = detail.map(IntoElement::into_any_element);
        self
    }

    /// What the detail pane shows beside the list while nothing is selected.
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
        div()
            .id(self.id)
            .relative()
            .size_full()
            .child(body)
            .child(measure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
