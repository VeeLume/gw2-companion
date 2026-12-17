//! The widget shapes and the card they sit in.

use std::rc::Rc;

use super::super::states::{Status, failure_line, open_settings, try_again};
use super::words;
use crate::format::Formatted;
use crate::gpui::prelude::*;
use crate::gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Pixels, SharedString, Stateful, Window, canvas,
    div, px, rems,
};
use crate::icons::{Icon, IconSize};
use crate::l10n::Texts;
use crate::overlay::Emphasis;
use crate::parts::{
    Button, ButtonVariant, EmptyState, Handler, ListRow, LoadState, Problem, Shown, TypeScale as _,
    badge, icon, skeleton, skeleton_caption, skeleton_list, skeleton_text, sparkline, value_text,
};
use crate::{Tone, radius, space, tokens};

/// What a widget shows inside its card: its body, and what its header carries beside
/// the title (a count, one action).
pub struct WidgetContent {
    pub(crate) body: AnyElement,
    pub(crate) count: Option<SharedString>,
    pub(crate) action: Option<(SharedString, Handler<ClickEvent>)>,
    /// The body reaches the card's sides (rows, which carry their own inset).
    pub(crate) flush: bool,
    /// Beside the title: refreshing, or a failed refresh ([`WidgetContent::load`]).
    pub(crate) status: Option<AnyElement>,
}

impl WidgetContent {
    pub fn new(body: impl IntoElement) -> Self {
        Self {
            body: body.into_any_element(),
            count: None,
            action: None,
            flush: false,
            status: None,
        }
    }

    /// A count beside the title, in a badge ("4" late orders).
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    /// The header's one action, on the right ("Show all").
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(f)));
        self
    }

    /// The widget drawn from its load state, with the states part's timing: nothing
    /// for the first moment, then the skeleton while it loads; its problem with "Try
    /// again" (or a permission's "Open settings") where it failed; the data's form
    /// once there is some, with "Refreshing" or a failed refresh beside the title as
    /// [`crate::parts::LoadView`]'s header says it. Finish with [`WidgetLoad::data`].
    ///
    /// ```ignore
    /// WidgetContent::load(&self.orders, "late")
    ///     .skeleton(|| RowShelf::skeleton(4))
    ///     .on_retry(cx.listener(|this, _, _, cx| this.reload(cx)))
    ///     .data(|orders| late_orders(orders).into(), cx)
    /// ```
    pub fn load<T>(state: &LoadState<T>, id: impl Into<ElementId>) -> WidgetLoad<'_, T> {
        WidgetLoad {
            state,
            id: id.into(),
            skeleton: None,
            on_retry: None,
            on_settings: None,
        }
    }
}

type SkeletonForm<'a> = Box<dyn FnOnce() -> WidgetContent + 'a>;

/// A widget's content from its load state: [`WidgetContent::load`].
#[must_use = "a widget's load draws nothing until given its data form"]
pub struct WidgetLoad<'a, T> {
    state: &'a LoadState<T>,
    id: ElementId,
    skeleton: Option<SkeletonForm<'a>>,
    on_retry: Option<Handler<ClickEvent>>,
    on_settings: Option<Handler<ClickEvent>>,
}

impl<'a, T> WidgetLoad<'a, T> {
    /// The widget's skeleton form ([`FigureTile::skeleton`], [`RowShelf::skeleton`],
    /// [`NextStep::skeleton`], [`super::TimeChart::skeleton`]).
    pub fn skeleton<C: Into<WidgetContent>>(mut self, f: impl FnOnce() -> C + 'a) -> Self {
        self.skeleton = Some(Box::new(move || f().into()));
        self
    }

    /// "Try again": load the widget's data again.
    pub fn on_retry(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Rc::new(f));
        self
    }

    /// "Open settings", for a missing permission.
    pub fn on_settings(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_settings = Some(Rc::new(f));
        self
    }

    /// The widget's normal form, from its data.
    pub fn data(self, form: impl FnOnce(&T) -> WidgetContent, cx: &App) -> WidgetContent {
        let skeleton = self.skeleton;
        let skeleton = move || match skeleton {
            Some(f) => f(),
            None => {
                let mut content = WidgetContent::new(skeleton_list(2, true, false));
                content.flush = true;
                content
            }
        };
        match self.state.shown(cx) {
            // Beside the title, as a load view's header says it: refreshing, or a
            // refresh that failed (with "Try again").
            Shown::Data {
                data,
                refreshing,
                refresh_failed,
            } => {
                let mut content = form(data);
                content.status =
                    Status::of_data(refreshing, refresh_failed, cx).note(self.on_retry, true, cx);
                content
            }
            Shown::Skeleton => skeleton(),
            // The skeleton keeps its place unseen, so nothing moves when it shows.
            Shown::Nothing => {
                let mut content = skeleton();
                content.body = div().invisible().child(content.body).into_any_element();
                content
            }
            Shown::Failed(problem) => WidgetContent::new(WidgetProblem {
                id: self.id,
                problem: problem.clone(),
                on_retry: self.on_retry,
                on_settings: self.on_settings,
            }),
        }
    }
}

/// A widget's problem in its body: the Failed icon and the cause in a sentence ("Could
/// not load, the server did not answer"), "Try again" under it; for a missing
/// permission, the instruction and "Open settings". Stacked, so a small card keeps
/// the sentence whole.
#[derive(IntoElement)]
struct WidgetProblem {
    id: ElementId,
    problem: Problem,
    on_retry: Option<Handler<ClickEvent>>,
    on_settings: Option<Handler<ClickEvent>>,
}

impl RenderOnce for WidgetProblem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = tokens(cx).color;
        let texts = Texts::of(cx);
        let permission = matches!(self.problem, Problem::Permission { .. });
        let (glyph, color) = if permission {
            (icon(Icon::Key), c.role.muted)
        } else {
            (icon(Icon::Failed).fill(), c.role.bad.text)
        };
        let action = if permission {
            self.on_settings.map(|f| (open_settings(texts), f))
        } else {
            self.on_retry.map(|f| (try_again(texts), f))
        };
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .gap(space::S8)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(space::S8)
                    .child(
                        // Level with the sentence's first line.
                        div()
                            .flex()
                            .items_center()
                            .type_body()
                            .child("\u{200b}")
                            .child(glyph.size(IconSize::Text).color(color)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .type_body()
                            .child(failure_line(&self.problem, texts)),
                    ),
            )
            .children(action.map(|(label, f)| {
                div().flex().child(
                    Button::new("action", label)
                        .variant(Emphasis::Secondary.variant())
                        .on_click(move |event, window, cx| f(event, window, cx)),
                )
            }))
    }
}

impl From<Div> for WidgetContent {
    fn from(body: Div) -> Self {
        WidgetContent::new(body)
    }
}

impl From<FigureTileSkeleton> for WidgetContent {
    fn from(skeleton: FigureTileSkeleton) -> Self {
        WidgetContent::new(skeleton)
    }
}

impl From<FigureTile> for WidgetContent {
    fn from(tile: FigureTile) -> Self {
        WidgetContent::new(tile)
    }
}

impl From<NextStep> for WidgetContent {
    fn from(step: NextStep) -> Self {
        WidgetContent::new(step)
    }
}

impl From<RowShelf> for WidgetContent {
    fn from(shelf: RowShelf) -> Self {
        shelf.content()
    }
}

/// A widget's card on its own, outside a [`super::Dashboard`]: the title (naming the
/// thing, never its state), the content's count and action, the body.
#[derive(IntoElement)]
pub struct WidgetCard {
    id: ElementId,
    title: SharedString,
    content: WidgetContent,
}

impl WidgetCard {
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        content: impl Into<WidgetContent>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            content: content.into(),
        }
    }
}

impl RenderOnce for WidgetCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        frame(self.id, self.title, self.content, None, cx)
    }
}

/// A flush body's inset from the card's edges: rows and a footer action keep their
/// hover fill off the card's outline.
const FLUSH_INSET: Pixels = space::S4;

/// The card: a surface (the raised role, the surface radius, a quiet outline), its
/// header a control high, the body under it.
pub(crate) fn frame(
    id: ElementId,
    title: SharedString,
    content: WidgetContent,
    menu: Option<AnyElement>,
    cx: &App,
) -> Stateful<Div> {
    let t = tokens(cx);
    let role = t.color.role;
    let padding = t.metrics.padding;
    let WidgetContent {
        body,
        count,
        action,
        flush,
        status,
    } = content;
    let action = action.map(|(label, f)| {
        Button::new(
            ElementId::NamedChild(std::sync::Arc::new(id.clone()), "action".into()),
            label,
        )
        .variant(ButtonVariant::Ghost)
        .on_click(move |event, window, cx| f(event, window, cx))
    });
    div()
        .id(id)
        .flex()
        .flex_col()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .rounded(radius::SURFACE)
        .border_1()
        .border_color(role.divider)
        .bg(role.raised)
        .text_color(role.text)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(space::S4)
                .h(t.metrics.control)
                .mt(space::S4)
                // Over flush rows the title lines up with the rows' titles.
                .pl(if flush {
                    FLUSH_INSET + space::S12
                } else {
                    padding
                })
                .pr(space::S4)
                .child(div().min_w_0().truncate().type_label().child(title))
                .children(count.map(|count| div().pl(space::S4).child(badge(count, cx))))
                // The status takes the room before the action (its sentence truncates).
                .map(|el| match status {
                    Some(status) => el.child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .pl(space::S4)
                            .child(status),
                    ),
                    None => el.child(div().flex_1()),
                })
                .children(action)
                .children(menu),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .px(if flush { FLUSH_INSET } else { padding })
                .pb(if flush { FLUSH_INSET } else { padding })
                .child(body),
        )
}

/// The large figure's type: the figure role (tabular figures), twice the body.
fn figure_type(el: Div) -> Div {
    el.type_figure()
        .text_size(rems(28. / 14.))
        .line_height(rems(34. / 14.))
        .semibold()
}

/// One figure that matters: the figure, large; its label; a signed change with its
/// tone ([`crate::format::Format::change`]) and what it is measured against; and an
/// optional sparkline of recent values.
#[derive(IntoElement)]
pub struct FigureTile {
    figure: Formatted,
    label: SharedString,
    change: Option<(Formatted, Option<SharedString>)>,
    sparkline: Option<(Vec<f64>, Tone)>,
}

impl FigureTile {
    pub fn new(figure: impl Into<Formatted>, label: impl Into<SharedString>) -> Self {
        Self {
            figure: figure.into(),
            label: label.into(),
            change: None,
            sparkline: None,
        }
    }

    /// The change, signed and toned (`Format::change`), and what it compares with
    /// ("from last week"), muted after it.
    pub fn change(mut self, change: impl Into<Formatted>, against: Option<SharedString>) -> Self {
        self.change = Some((change.into(), against));
        self
    }

    /// Recent values, oldest first, drawn under the figure in the accent.
    pub fn sparkline(mut self, values: Vec<f64>) -> Self {
        self.sparkline = Some((values, Tone::Normal));
        self
    }

    /// The tile's shape while it loads.
    pub fn skeleton() -> FigureTileSkeleton {
        FigureTileSkeleton { sparkline: true }
    }
}

impl RenderOnce for FigureTile {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = tokens(cx).color;
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(figure_type(value_text(&self.figure, &c)))
            .child(
                div()
                    .type_caption()
                    .text_color(c.role.muted)
                    .truncate()
                    .child(self.label),
            )
            .children(self.change.map(|(change, against)| {
                div()
                    .flex()
                    .items_baseline()
                    .gap(space::S4)
                    .type_caption()
                    .child(
                        value_text(&change, &c)
                            .font_features(crate::parts::tabular_figures())
                            .font_weight(crate::gpui::FontWeight::MEDIUM),
                    )
                    .children(against.map(|against| {
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(c.role.muted)
                            .child(against)
                    }))
            }))
            .child(div().flex_1().min_h(space::S4))
            .children(
                self.sparkline
                    .map(|(values, tone)| div().w_full().child(sparkline(values, tone, cx))),
            )
    }
}

/// [`FigureTile::skeleton`].
#[derive(IntoElement)]
pub struct FigureTileSkeleton {
    sparkline: bool,
}

impl FigureTileSkeleton {
    /// Without the sparkline's room.
    pub fn without_sparkline(mut self) -> Self {
        self.sparkline = false;
        self
    }
}

impl RenderOnce for FigureTileSkeleton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                figure_type(div())
                    .flex()
                    .items_center()
                    .child("\u{200b}")
                    // As tall as the figure's capitals.
                    .child(skeleton(px(72.), px(0.)).h(rems(1.44))),
            )
            .child(skeleton_caption(px(88.)))
            .child(skeleton_caption(px(120.)))
            .child(div().flex_1().min_h(space::S4))
            .when(self.sparkline, |el| {
                el.child(skeleton(px(0.), px(16.)).w_full())
            })
    }
}

/// The one thing to do next: a sentence ("3 orders are due this week") and its one
/// primary action ("Show them").
#[derive(IntoElement)]
pub struct NextStep {
    id: ElementId,
    sentence: SharedString,
    action: SharedString,
    on_action: Handler<ClickEvent>,
}

impl NextStep {
    pub fn new(
        id: impl Into<ElementId>,
        sentence: impl Into<SharedString>,
        action: impl Into<SharedString>,
        on_action: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            sentence: sentence.into(),
            action: action.into(),
            on_action: Rc::new(on_action),
        }
    }

    /// The card's shape while it loads: two lines and the button.
    pub fn skeleton() -> Div {
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(skeleton_text(px(160.)))
            .child(skeleton_text(px(96.)))
            .child(div().flex_1().min_h(space::S8))
            .child(skeleton(px(88.), px(30.)))
    }
}

impl RenderOnce for NextStep {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = tokens(cx).color;
        let f = self.on_action;
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .type_heading()
                    .font_weight(crate::gpui::FontWeight::NORMAL)
                    .text_color(c.role.text)
                    .child(self.sentence),
            )
            .child(div().flex_1().min_h(space::S8))
            .child(
                div().flex().child(
                    Button::new(self.id, self.action)
                        .variant(ButtonVariant::Primary)
                        .on_click(move |event, window, cx| f(event, window, cx)),
                ),
            )
    }
}

/// A short list of rows ([`ListRow`]), as many as the card has room for and at most
/// six, the count of all of them beside the title and "Show all" under them, leading
/// to the full page (under the rows, so a narrow card's title keeps its room). Without
/// rows it says so ([`RowShelf::empty`]).
pub struct RowShelf {
    id: ElementId,
    rows: Vec<ListRow>,
    max: usize,
    count: Option<SharedString>,
    show_all: Option<Handler<ClickEvent>>,
    empty: Option<EmptyState>,
}

impl RowShelf {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            rows: Vec::new(),
            max: 6,
            count: None,
            show_all: None,
            empty: None,
        }
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = ListRow>) -> Self {
        self.rows.extend(rows);
        self
    }

    /// At most this many rows (six unless set).
    pub fn max(mut self, max: usize) -> Self {
        self.max = max.max(1);
        self
    }

    /// How many there are in all (formatted), in a badge beside the title.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    /// "Show all": open the full page.
    pub fn on_show_all(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.show_all = Some(Rc::new(f));
        self
    }

    /// What it says without rows: all done ("No late orders"), or nothing yet.
    pub fn empty(mut self, empty: EmptyState) -> Self {
        self.empty = Some(empty.compact());
        self
    }

    /// The shelf's shape while it loads: `rows` two-line rows.
    pub fn skeleton(rows: usize) -> WidgetContent {
        let mut content = WidgetContent::new(skeleton_list(rows, true, false));
        content.flush = true;
        content
    }

    fn content(self) -> WidgetContent {
        let empty = self.rows.is_empty();
        let body = if empty {
            match self.empty {
                Some(state) => div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .justify_center()
                    .child(state),
                None => div(),
            }
            .into_any_element()
        } else {
            ShelfRows {
                id: self.id,
                rows: self.rows,
                max: self.max,
                show_all: self.show_all,
            }
            .into_any_element()
        };
        WidgetContent {
            body,
            count: self.count,
            action: None,
            flush: !empty,
            status: None,
        }
    }
}

/// Below this width a shelf's rows put their values under their titles, where a row
/// has a second line anyway or its title and value do not fit on one.
pub(super) const STACK_ROWS_BELOW: f32 = 280.;

/// The rows that fit the card's height, each counted at its own height (one line, or
/// two with a detail or stacked).
#[derive(IntoElement)]
struct ShelfRows {
    id: ElementId,
    rows: Vec<ListRow>,
    max: usize,
    show_all: Option<Handler<ClickEvent>>,
}

impl RenderOnce for ShelfRows {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let room_state = window.use_keyed_state(
            ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "room".into()),
            cx,
            |_, _| crate::gpui::size(px(0.), px(0.)),
        );
        let measured = *room_state.read(cx);
        let room: Pixels = measured.height;
        let width: Pixels = measured.width;
        // A narrow card puts a row's value under its title, so names are cut less: a
        // row with a second line anyway (it costs no height), or one whose title and
        // value do not fit on one line. A short row keeps its one line.
        let narrow = width > px(0.) && width < px(STACK_ROWS_BELOW);
        let mut rows = Vec::new();
        let mut used = px(0.);
        for row in self.rows.into_iter().take(self.max) {
            let stack = narrow
                && (row.has_second_line() || row.one_line_width(window, cx) > width - px(1.));
            let row = row.stacked(stack);
            let height = row.height(cx);
            // Unmeasured (the first frame): as many as allowed, the next frame cuts.
            if room > px(0.) && !rows.is_empty() && used + height > room {
                break;
            }
            used += height;
            rows.push(row);
        }
        let measure = canvas(
            move |bounds, _, cx| {
                let size = bounds.size;
                if *room_state.read(cx) != size {
                    room_state.update(cx, |s, cx| {
                        *s = size;
                        cx.notify();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let show_all = self.show_all.map(|f| {
            let label = words::show_all(Texts::of(cx));
            div().flex().flex_none().child(
                // The label (12 px in) lines up with the rows' titles.
                Button::new(
                    ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "show-all".into()),
                    label,
                )
                .variant(ButtonVariant::Ghost)
                .on_click(move |event, window, cx| f(event, window, cx)),
            )
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .id(self.id)
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .role(crate::gpui::Role::List)
                    .child(measure)
                    .children(rows),
            )
            .children(show_all)
    }
}
