//! Tiles on shelves: things recognised by picture or shape rather than by name.

use std::rc::Rc;

use super::scroll::ListScroll;
use super::value_text;
use crate::format::Formatted;
use crate::gpui::component::scroll::Scrollbar;
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, ClickEvent, ElementId, ListSizingBehavior, Pixels, SharedString, Window,
    canvas, div, px, uniform_list,
};
use crate::parts::{
    Button, ButtonVariant, Handler, TypeScale as _, section_header, skeleton, skeleton_caption,
    skeleton_text,
};
use crate::{Density, radius, space, tokens};

/// A tile's width at the density.
fn tile_width(density: Density) -> Pixels {
    match density {
        Density::Compact => px(120.),
        Density::Comfortable => px(144.),
    }
}

/// A tile's picture area: as tall as it is wide, less a third.
fn visual_height(density: Density) -> Pixels {
    tile_width(density) * (2. / 3.)
}

/// One thing shown by its picture: an image or icon area, its title under it and one
/// fact (a count, a price). With [`Tile::on_click`] it is a tab stop that Enter or
/// Space clicks; [`Tile::selected`] draws the accent border and tint.
#[derive(IntoElement)]
pub struct Tile {
    id: ElementId,
    visual: Option<AnyElement>,
    title: SharedString,
    fact: Option<Formatted>,
    selected: bool,
    on_click: Option<Handler<ClickEvent>>,
}

impl Tile {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            visual: None,
            title: title.into(),
            fact: None,
            selected: false,
            on_click: None,
        }
    }

    /// The picture: an image filling the area, or an icon centred in it.
    pub fn visual(mut self, visual: impl IntoElement) -> Self {
        self.visual = Some(visual.into_any_element());
        self
    }

    /// The one fact under the title, in tabular figures and its tone.
    pub fn fact(mut self, fact: impl Into<Formatted>) -> Self {
        self.fact = Some(fact.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// The tile's shape while it loads.
    pub fn skeleton() -> TileSkeleton {
        TileSkeleton
    }
}

impl RenderOnce for Tile {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let c = t.color;
        let selected = self.selected;
        let interactive = self.on_click.is_some();
        let hover = c.role.hover;
        let label = self.title.clone();
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .flex_none()
            .w(tile_width(t.density))
            .p(space::S6)
            .gap(space::S6)
            .rounded(radius::SURFACE)
            .border_1()
            .border_color(if selected {
                c.role.accent
            } else {
                c.role.divider
            })
            .when(selected, |el| el.bg(c.role.accent_tint))
            .when(interactive, |el| {
                el.cursor_pointer()
                    .tab_index(0)
                    .focus_visible(|s| s.border_color(c.role.focus))
            })
            .when(interactive && !selected, |el| {
                el.hover(move |s| s.bg(hover))
            })
            .role(crate::gpui::Role::ListItem)
            .aria_label(label)
            .aria_selected(selected)
            .when_some(self.on_click, |el, f| {
                el.on_click(move |event, window, cx| f(event, window, cx))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .h(visual_height(t.density))
                    .rounded(radius::CONTROL)
                    .bg(c.muted)
                    .text_color(c.role.muted)
                    .overflow_hidden()
                    .children(self.visual),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(space::S2)
                    .child(div().type_body().medium().truncate().child(self.title))
                    .children(self.fact.map(|fact| {
                        let mut fact = fact;
                        if fact.tone == crate::Tone::Normal {
                            fact.tone = crate::Tone::Muted;
                        }
                        value_text(&fact, &c)
                            .truncate()
                            .type_caption()
                            .font_features(crate::parts::tabular_figures())
                    })),
            )
    }
}

/// [`Tile::skeleton`].
#[derive(IntoElement)]
pub struct TileSkeleton;

impl RenderOnce for TileSkeleton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let width = tile_width(t.density);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(width)
            .p(space::S6)
            .gap(space::S6)
            .rounded(radius::SURFACE)
            .border_1()
            .border_color(t.color.role.divider)
            .child(skeleton(
                width - space::S6 * 2. - px(2.),
                visual_height(t.density),
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(space::S2)
                    .child(skeleton_text(width * 0.55))
                    .child(skeleton_caption(width * 0.35)),
            )
    }
}

/// A titled row of tiles: the title with the count of everything on it, a "Show all"
/// action on the right, and as many tiles as fit the width (no sideways scrolling;
/// "Show all" opens the rest).
#[derive(IntoElement)]
pub struct Shelf {
    id: ElementId,
    title: SharedString,
    count: Option<SharedString>,
    tiles: Vec<Tile>,
    show_all: Option<Handler<ClickEvent>>,
    loading: Option<usize>,
}

impl Shelf {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            count: None,
            tiles: Vec::new(),
            show_all: None,
            loading: None,
        }
    }

    /// How many things the shelf holds in all, for the count badge (formatted).
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    pub fn tiles(mut self, tiles: impl IntoIterator<Item = Tile>) -> Self {
        self.tiles.extend(tiles);
        self
    }

    /// The "Show all" action.
    pub fn on_show_all(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.show_all = Some(Rc::new(f));
        self
    }

    /// Show `count` skeleton tiles (as many as fit) instead of the tiles.
    pub fn loading(mut self, count: usize) -> Self {
        self.loading = Some(count);
        self
    }
}

impl RenderOnce for Shelf {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let room_state = window.use_keyed_state(
            SharedString::from(format!("shelf-width-{:?}", self.id)),
            cx,
            |_, _| px(0.),
        );
        let room = *room_state.read(cx);
        let gap = space::S8;
        let fits = if room > px(0.) {
            (((room + gap) / (tile_width(t.density) + gap)).floor() as usize).max(1)
        } else {
            usize::MAX
        };
        let measure = canvas(
            move |bounds, _, cx| {
                let width = bounds.size.width;
                if *room_state.read(cx) != width {
                    room_state.update(cx, |w, cx| {
                        *w = width;
                        cx.notify();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let id = self.id.clone();
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .w_full()
            .gap(space::S8)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(t.metrics.control)
                    .child(section_header(self.title, self.count, cx))
                    .children(self.show_all.map(|f| {
                        Button::new(
                            SharedString::from(format!("{id:?}-show-all")),
                            crate::l10n::kt!(cx, "kit-dashboard-show-all"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .on_click(move |event, window, cx| f(event, window, cx))
                    })),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .flex()
                    .gap(gap)
                    .overflow_hidden()
                    .child(measure)
                    .map(|el| match self.loading {
                        Some(count) => el.children((0..count.min(fits)).map(|_| Tile::skeleton())),
                        None => el.children(self.tiles.into_iter().take(fits)),
                    }),
            )
    }
}

/// Builds the tile at an index.
type BuildTile = Rc<dyn Fn(usize, &mut Window, &mut App) -> Tile>;

/// Many tiles in a grid that scrolls, as many to a line as fit the width, built as
/// they come into view (virtualized): a long collection recognised by picture.
/// `keys` are the records' keys in order; its [`ListScroll`] brings a record into
/// view by key, keeps the first visible line across a refresh and its place when
/// drawn again. It fills its parent's height (or is as tall as its lines where the
/// height is open).
#[derive(IntoElement)]
pub struct TileGrid {
    id: ElementId,
    keys: Rc<[SharedString]>,
    tile: BuildTile,
    selected: Option<usize>,
    scroll: Option<ListScroll>,
}

/// What a [`TileGrid`] keeps between frames.
struct GridState {
    width: Pixels,
    scroll: ListScroll,
}

impl TileGrid {
    pub fn new(
        id: impl Into<ElementId>,
        keys: Vec<SharedString>,
        tile: impl Fn(usize, &mut Window, &mut App) -> Tile + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            keys: keys.into(),
            tile: Rc::new(tile),
            selected: None,
            scroll: None,
        }
    }

    /// The selected tile (drawn with the accent border and tint).
    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    /// Scroll through `scroll`, shared with whoever asks the grid to bring a record
    /// into view. Without it the grid keeps its own.
    pub fn scroll(mut self, scroll: &ListScroll) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }
}

impl RenderOnce for TileGrid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let gap = space::S8;
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| GridState {
            width: px(0.),
            scroll: ListScroll::new(),
        });
        let scroll = self
            .scroll
            .clone()
            .unwrap_or_else(|| state.read(cx).scroll.clone());
        let width = state.read(cx).width;
        let per_line = if width > px(0.) {
            (((width + gap) / (tile_width(t.density) + gap)).floor() as usize).max(1)
        } else {
            1
        };
        let count = self.keys.len();
        let lines = count.div_ceil(per_line);
        scroll.sync(self.keys.clone(), per_line);
        let measure = {
            let state = state.clone();
            canvas(
                move |bounds, window, cx| {
                    let width = bounds.size.width;
                    if (state.read(cx).width - width).abs() >= px(0.5) {
                        state.update(cx, |s, _| s.width = width);
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        };
        let (tile, selected) = (self.tile, self.selected);
        let grid = uniform_list(
            SharedString::from(format!("{:?}-lines", self.id)),
            lines,
            move |range, window, cx| {
                range
                    .map(|line| {
                        let first = line * per_line;
                        div()
                            .flex()
                            .gap(gap)
                            .pb(gap)
                            .children((first..(first + per_line).min(count)).map(|ix| {
                                let mut tile = tile(ix, window, cx);
                                tile.selected = tile.selected || selected == Some(ix);
                                tile
                            }))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            },
        )
        .with_sizing_behavior(ListSizingBehavior::Infer)
        .track_scroll(&scroll.handle())
        .flex_shrink(1.)
        .min_h_0();
        let wheel = scroll.clone();
        div()
            .id(self.id)
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .max_h_full()
            .min_h_0()
            .on_scroll(move |_, _, _| wheel.user_scrolled())
            .child(measure)
            .child(grid)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(Scrollbar::width())
                    .child(Scrollbar::vertical(&scroll.handle()).viewport_from_layout()),
            )
            .child(scroll.measure())
    }
}
