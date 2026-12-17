//! The search bar: the scope field with its tokens, the Filters button, the result
//! count and the Sort menu, and the panel of facets below them.

use std::cell::Cell;
use std::rc::Rc;

use super::model::{Choice, FacetCounts, FacetKind, FacetState, Facets, Token};
use crate::format::Format;
use crate::gpui::component::Selectable as _;
use crate::gpui::component::input::{Backspace, Escape, Input, InputEvent, InputState, MoveDown};
use crate::gpui::prelude::*;
use crate::gpui::{
    AnchoredPositionMode, AnyElement, App, Bounds, Context, DispatchPhase, Div, ElementId, Entity,
    EventEmitter, FocusHandle, Focusable, FontWeight, Global, KeyDownEvent, MouseDownEvent, Pixels,
    ScrollHandle, SharedString, Size, Subscription, Window, WindowId, actions, anchored, canvas,
    deferred, div, point, px,
};
use crate::icons::{Icon, IconSize};
use crate::l10n::{Texts, kt};
use crate::overlay::{Emphasis, Menu, MenuButton, MenuItem, OverlayKind};
use crate::parts::{TypeScale as _, badge, icon, skeleton_caption, skeleton_text, tabular_figures};
use crate::{radius, space, tokens};
use std::collections::HashMap;

actions!(
    kit_search,
    [
        /// Put the cursor in the scope's search field (Ctrl+F).
        FocusSearch,
    ]
);

/// The key context of a search scope. The bar sets it on itself; [`SearchBar::scope`]
/// sets it on the page around the bar, which handles Ctrl+F ([`FocusSearch`], bound
/// for the whole window) wherever focus is on the page. With focus outside the page
/// (the sidebar after a click on a page, the title bar, nothing), the app frame hands
/// it to the shown page's search ([`focus_shown`]).
// l10n: literal (a key context)
pub const SCOPE: &str = "KitSearchScope";

/// Register Ctrl+F ([`FocusSearch`], for the whole window) in the shortcut registry, so the
/// shortcuts page lists it and tooltips can name it (run by [`crate::init`]). The one
/// place it is bound; an app that registers [`FocusSearch`] itself renames it.
pub fn init(cx: &mut App) {
    let (name, description) = search_shortcut_words(cx);
    crate::keyboard::bind(
        [crate::keyboard::Shortcut::new(FocusSearch, "ctrl-f", name)
            .description(description)
            .palette(false)
            .kit_default()],
        cx,
    );
    crate::l10n::observe_app(cx, |cx| {
        let (name, description) = search_shortcut_words(cx);
        crate::keyboard::rename_default(&FocusSearch, name, Some(description.into()), cx);
    })
    .detach();
}

/// The search of the page each window shows, as the way to put the cursor in it:
/// every search bar registers itself as it draws, and the app frame forgets the last
/// page's as it draws ([`forget_shown`]), so a page without a search has none.
#[derive(Default)]
struct ShownSearch(HashMap<WindowId, FocusField>);

/// Puts the cursor in one search bar's field.
type FocusField = Rc<dyn Fn(&mut Window, &mut App)>;

impl Global for ShownSearch {}

/// Ctrl+F with focus outside any search scope: the cursor into the search of the page
/// the window shows, if it has one.
pub fn focus_shown(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let focus = cx
        .try_global::<ShownSearch>()
        .and_then(|shown| shown.0.get(&id).cloned());
    if let Some(focus) = focus {
        focus(window, cx);
    }
}

/// A frame starts drawing: the page it shows registers its search again, if it has one.
pub fn forget_shown(window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    if cx.has_global::<ShownSearch>() {
        cx.global_mut::<ShownSearch>().0.remove(&id);
    }
}

fn search_shortcut_words(cx: &App) -> (String, String) {
    (
        kt!(cx, "kit-shortcut-search"),
        kt!(cx, "kit-shortcut-search-description"),
    )
}

/// The panel's width when the field is narrower.
const PANEL_MIN_WIDTH: f32 = 320.;
/// The panel's height before it scrolls.
const PANEL_MAX_HEIGHT: f32 = 440.;
/// A section's least width; sections stand side by side when the panel has room.
const SECTION_MIN_WIDTH: f32 = 180.;
/// A token's widest; a longer one is cut short.
const TOKEN_MAX_WIDTH: f32 = 240.;
/// A token's insets, gaps and remove button around its words.
const TOKEN_CHROME: f32 = 32.;
/// The caption role's size, in rems.
const CAPTION_REMS: f32 = 12. / 14.;
/// The least the input keeps beside the tokens: room for a few words. Tokens that
/// would leave less collapse into a count.
pub const INPUT_MIN_WIDTH: f32 = 160.;
/// The field's least width: its icon and insets, a count of filters and the input.
const FIELD_MIN_WIDTH: f32 = INPUT_MIN_WIDTH + 110.;
/// The field's least width in a list page's bar ([`SearchBar::in_list_bar`]), where the
/// bar keeps one line: narrower, the input is cut at its end instead.
const LIST_FIELD_MIN_WIDTH: f32 = 120.;
/// The least a search in a list page's bar takes, its Filters and Sort folded to their
/// icons: the field's least width and two icon buttons with their gaps, at the
/// comfortable density's control height (the larger).
pub const LIST_BAR_MIN_WIDTH: f32 = LIST_FIELD_MIN_WIDTH + 2. * (36. + 8.);

/// How much of a search in a list page's bar is folded to icons, in the fixed order:
/// the Sort menu first, then Filters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fold {
    /// Everything with its words.
    #[default]
    None,
    /// The Sort menu is its icon.
    Sort,
    /// The Sort menu and Filters are their icons.
    SortAndFilters,
}

/// What a [`SearchBar`] tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum SearchEvent {
    /// The words, a filter or the sort changed: read [`SearchBar::matches`] (or
    /// [`SearchBar::matching_rows`]) and set them on the list or table; store the
    /// state if the app keeps it.
    Changed(FacetState),
}

/// What opened the panel: focus goes back there when it closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opener {
    Field,
    Filters,
}

/// A line of the panel the keyboard moves over.
#[derive(Clone, Debug, PartialEq)]
enum Entry {
    Choice(usize, Choice),
    ClearAll,
}

/// One scope's search and filters over its records, on one row:
///
/// - the scope field: the words, with every filter that is on as a token inside it
///   ("Status: Open, Ready" with a remove button); Backspace in an empty field
///   removes the last token; Down opens the panel;
/// - the Filters button, with how many filters are on in a badge;
/// - the result count, in the scope's noun ("38 orders");
/// - the Sort menu, its entries worded with their direction ("Due date, soonest
///   first"), when the scope offers sorts.
///
/// The panel (from the Filters button, or Down in the field) lists every facet as a
/// section with its choices and their counts, counted against the other facets that
/// are on; choices with none stay, muted. Up and Down move, Enter or Space switches a
/// choice, Esc closes and gives focus back. "Clear all" turns every filter off.
///
/// Hold it in an `Entity`, give it the records ([`SearchBar::set_rows`]) and subscribe
/// to [`SearchEvent`]. Ctrl+F ([`FocusSearch`]) lands in the field from anywhere in
/// the bar, and from the page when the page is wrapped in [`SearchBar::scope`].
pub struct SearchBar<R: 'static> {
    id: SharedString,
    facets: Rc<Facets<R>>,
    rows: Vec<R>,
    state: FacetState,
    matches: Vec<usize>,
    counts: Vec<FacetCounts>,
    loading: bool,
    pub(super) input: Entity<InputState>,
    panel: Option<Opener>,
    cursor: usize,
    panel_focus: FocusHandle,
    pub(super) filters_focus: FocusHandle,
    overlay_key: ElementId,
    field_width: Pixels,
    /// In a list page's bar: no result count, one line, folding by `width`.
    list_bar: bool,
    /// The bar's width in the last frame.
    width: Pixels,
    /// The field's bounds in the window: what the panel is placed by.
    field_bounds: Rc<Cell<Bounds<Pixels>>>,
    bar_bounds: Rc<Cell<Bounds<Pixels>>>,
    panel_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The panel's outer size as last drawn, for the placement rule.
    panel_size: Rc<Cell<Option<Size<Pixels>>>>,
    /// The panel's scroll: it opens at the top.
    pub(super) panel_scroll: ScrollHandle,
    _input: Subscription,
}

impl<R: 'static> EventEmitter<SearchEvent> for SearchBar<R> {}

impl<R: 'static> Focusable for SearchBar<R> {
    /// The field's: focusing the bar puts the cursor in the field.
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl<R: 'static> SearchBar<R> {
    pub fn new(
        id: impl Into<SharedString>,
        facets: Facets<R>,
        rows: Vec<R>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let placeholder = facets.placeholder().clone();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, input, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    let words = input.read(cx).value().to_string();
                    if words != this.state.words {
                        this.state.words = words;
                        this.changed(cx);
                    }
                }
            },
        );
        let mut bar = Self {
            id: id.into(),
            facets: Rc::new(facets),
            rows,
            state: FacetState::default(),
            matches: Vec::new(),
            counts: Vec::new(),
            loading: false,
            input,
            panel: None,
            cursor: 0,
            panel_focus: cx.focus_handle(),
            filters_focus: cx.focus_handle(),
            overlay_key: ElementId::NamedInteger(
                "kit-search-panel".into(),
                cx.entity_id().as_u64(),
            ),
            field_width: px(0.),
            list_bar: false,
            width: px(0.),
            field_bounds: Rc::default(),
            bar_bounds: Rc::default(),
            panel_bounds: Rc::default(),
            panel_size: Rc::default(),
            panel_scroll: ScrollHandle::new(),
            _input: subscription,
        };
        bar.recompute(cx);
        bar
    }

    /// Start from a kept state (cleaned of what this scope cannot hold).
    pub fn with_state(
        mut self,
        state: FacetState,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        self.put_state(state, window, cx);
        self
    }

    /// Replace the scope (its placeholder, facets and sorts), keeping the rows and as
    /// much of the state as the new scope can hold: a view rebuilds its scope's words
    /// when the locale changes ([`crate::l10n::observe`]). Picked facet values are
    /// kept as they were: when the rows now give them in other words, give the state
    /// back in those words ([`SearchBar::set_state`]).
    pub fn set_facets(
        &mut self,
        facets: Facets<R>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let placeholder = facets.placeholder().clone();
        self.facets = Rc::new(facets);
        self.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        let state = std::mem::take(&mut self.state);
        self.put_state(state, window, cx);
        cx.notify();
    }

    /// The bar in a list page's bar ([`crate::parts::ListPage::search`]): it shows no
    /// result count (the list's foot says it, [`SearchBar::result_count`]), keeps one
    /// line, and as it narrows folds the Sort menu to its icon, then Filters ([`Fold`]).
    pub fn in_list_bar(mut self) -> Self {
        self.list_bar = true;
        self
    }

    /// The result count in the scope's noun ("38 orders"); `None` while the records
    /// load (show a skeleton).
    pub fn result_count(&self, cx: &App) -> Option<SharedString> {
        (!self.loading).then(|| {
            self.facets
                .result_count(self.matches.len(), &Format::of(cx))
                .text
                .into()
        })
    }

    /// What is folded to icons now, by the width the bar had in the last frame
    /// ([`SearchBar::in_list_bar`] only; a bar elsewhere wraps instead).
    pub fn fold(&self, window: &Window, cx: &App) -> Fold {
        if !self.list_bar || self.width <= px(0.) {
            return Fold::None;
        }
        let t = tokens(cx);
        let gap = space::S8;
        let button = |label: &SharedString| {
            crate::parts::label_width(label, window, cx) + space::S12 * 2. + px(16.) + space::S6
        };
        let mut filters = button(&kt!(cx, "kit-search-filters").into());
        if self.state.filter_count() > 0 {
            // The count's badge after the label.
            filters += px(24.) + space::S6;
        }
        let texts = Texts::of(cx);
        let sort = self
            .facets
            .sorts()
            .iter()
            .map(|o| button(&o.label(texts).into()))
            .fold(None, |widest: Option<Pixels>, w| {
                Some(widest.map_or(w, |widest| widest.max(w)))
            });
        let field = px(FIELD_MIN_WIDTH);
        let whole = field + gap + filters + sort.map_or(px(0.), |w| gap + w);
        let sort_folded = field + gap + filters + sort.map_or(px(0.), |_| gap + t.metrics.control);
        if self.width >= whole {
            Fold::None
        } else if sort.is_some() && self.width >= sort_folded {
            Fold::Sort
        } else {
            Fold::SortAndFilters
        }
    }

    /// The state as it is now: store it to give it back with [`SearchBar::set_state`].
    pub fn state(&self) -> &FacetState {
        &self.state
    }

    /// Put a kept state in place (cleaned of what this scope cannot hold). Emits no
    /// event: the caller knows.
    pub fn set_state(
        &mut self,
        state: FacetState,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.put_state(state, window, cx);
        cx.notify();
    }

    fn put_state(&mut self, state: FacetState, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.state = self.facets.clean(state);
        let words = SharedString::from(self.state.words.clone());
        self.input
            .update(cx, |input, cx| input.set_value(words, window, cx));
        self.recompute(cx);
    }

    /// The records searched.
    pub fn rows(&self) -> &[R] {
        &self.rows
    }

    /// Replace the records; the matches and counts follow. Emits no event.
    pub fn set_rows(&mut self, rows: Vec<R>, cx: &mut Context<'_, Self>) {
        self.rows = rows;
        self.loading = false;
        self.recompute(cx);
        cx.notify();
    }

    /// While the records load, the result count and the panel's counts are
    /// skeletons; [`SearchBar::set_rows`] ends it.
    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<'_, Self>) {
        self.loading = loading;
        cx.notify();
    }

    /// The records the words and filters leave, as indices into [`SearchBar::rows`], in
    /// the sort.
    pub fn matches(&self) -> &[usize] {
        &self.matches
    }

    /// The records the words and filters leave, in the sort: for a
    /// [`crate::parts::Table`]'s `set_rows`.
    pub fn matching_rows(&self) -> Vec<R>
    where
        R: Clone,
    {
        self.matches.iter().map(|&i| self.rows[i].clone()).collect()
    }

    /// Every facet's choices with their counts, as the panel shows them.
    pub fn counts(&self) -> &[FacetCounts] {
        &self.counts
    }

    pub fn facets(&self) -> &Facets<R> {
        &self.facets
    }

    /// The tokens in the field, in the order their filters were turned on.
    pub fn tokens(&self, cx: &App) -> Vec<Token> {
        self.facets.tokens(&self.state, &Format::of(cx))
    }

    /// Wrap the page around the bar in the search scope: Ctrl+F anywhere in it lands
    /// in the field.
    pub fn scope<E: InteractiveElement>(bar: &Entity<Self>, element: E) -> E {
        let bar = bar.downgrade();
        element
            .key_context(SCOPE)
            .on_action(move |_: &FocusSearch, window, cx| {
                if let Some(bar) = bar.upgrade() {
                    bar.focus_handle(cx).focus(window, cx);
                }
            })
    }

    /// Put the cursor in the field.
    pub fn focus_field(&self, window: &mut Window, cx: &mut App) {
        self.input.focus_handle(cx).focus(window, cx);
    }

    pub fn is_panel_open(&self) -> bool {
        self.panel.is_some()
    }

    /// Open the panel, focus in it on its first line.
    pub fn open_panel(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.open(Opener::Field, window, cx);
    }

    /// Close the panel; focus goes back to what opened it.
    pub fn close_panel(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.dismiss(true, window, cx);
    }

    /// Switch `choice` of the facet at `facet` on or off.
    pub fn toggle(&mut self, facet: usize, choice: &Choice, cx: &mut Context<'_, Self>) {
        self.facets.toggle(&mut self.state, facet, choice);
        self.changed(cx);
    }

    /// Turn off the filter of the facet `key` (its token's remove button).
    pub fn remove_filter(&mut self, key: &str, cx: &mut Context<'_, Self>) {
        if self.state.pick(key).is_some() {
            self.state.remove(key);
            self.changed(cx);
        }
    }

    /// Turn off the filter turned on last; whether there was one.
    pub fn remove_last_filter(&mut self, cx: &mut Context<'_, Self>) -> bool {
        let removed = self.state.remove_last();
        if removed {
            self.changed(cx);
        }
        removed
    }

    /// Every filter off; the words stay (the panel's "Clear all").
    pub fn clear_filters(&mut self, cx: &mut Context<'_, Self>) {
        if !self.state.filters.is_empty() {
            self.state.clear_filters();
            self.changed(cx);
        }
    }

    /// Words and filters off ("Clear filters" where nothing matches).
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.state.clear();
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.changed(cx);
    }

    /// Sort by `key`, one of the scope's sorts.
    pub fn set_sort(&mut self, key: crate::parts::SortKey, cx: &mut Context<'_, Self>) {
        if self.facets.sorts().iter().any(|o| o.key == key) && self.state.sort != Some(key.clone())
        {
            self.state.sort = Some(key);
            self.changed(cx);
        }
    }

    fn recompute(&mut self, cx: &App) {
        self.matches = self.facets.apply(&self.rows, &self.state);
        self.counts = self.facets.counts(&self.rows, &self.state, Texts::of(cx));
    }

    fn changed(&mut self, cx: &mut Context<'_, Self>) {
        self.recompute(cx);
        let entries = self.entries().len();
        self.cursor = self.cursor.min(entries.saturating_sub(1));
        cx.emit(SearchEvent::Changed(self.state.clone()));
        cx.notify();
    }

    fn entries(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = self
            .counts
            .iter()
            .flat_map(|section| {
                section
                    .choices
                    .iter()
                    .map(move |c| Entry::Choice(section.facet, c.choice.clone()))
            })
            .collect();
        if !self.state.filters.is_empty() {
            entries.push(Entry::ClearAll);
        }
        entries
    }

    fn open(&mut self, opener: Opener, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.panel.is_none() {
            let bar = cx.entity().downgrade();
            crate::overlay::claim(
                OverlayKind::Popover,
                self.overlay_key.clone(),
                move |_, cx| {
                    if let Some(bar) = bar.upgrade() {
                        bar.update(cx, |bar, cx| {
                            bar.panel = None;
                            cx.notify();
                        });
                    }
                },
                window,
                cx,
            );
            self.cursor = 0;
            self.panel_scroll.set_offset(point(px(0.), px(0.)));
        }
        self.panel = Some(opener);
        self.panel_focus.focus(window, cx);
        cx.notify();
    }

    /// Close the panel; with `refocus`, focus goes back to what opened it (Esc), else
    /// it stays where the user put it (a click outside).
    fn dismiss(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(opener) = self.panel.take() else {
            return;
        };
        crate::overlay::release(&self.overlay_key, window, cx);
        if refocus {
            match opener {
                Opener::Field => self.focus_field(window, cx),
                Opener::Filters => self.filters_focus.focus(window, cx),
            }
        }
        cx.notify();
    }

    fn activate(&mut self, entry: &Entry, cx: &mut Context<'_, Self>) {
        match entry {
            Entry::Choice(facet, choice) => self.toggle(*facet, choice, cx),
            Entry::ClearAll => self.clear_filters(cx),
        }
    }

    fn on_panel_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let entries = self.entries();
        let last = entries.len().saturating_sub(1);
        match event.keystroke.key.as_str() {
            "down" => self.cursor = (self.cursor + 1).min(last),
            "up" => self.cursor = self.cursor.saturating_sub(1),
            "home" => self.cursor = 0,
            "end" => self.cursor = last,
            "enter" | "space" => {
                if let Some(entry) = entries.get(self.cursor) {
                    self.activate(entry, cx);
                }
            }
            "escape" => self.dismiss(true, window, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl<R: 'static> SearchBar<R> {
    fn field(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = tokens(cx);
        let c = t.color;
        let role = c.role;
        let focused = self.input.focus_handle(cx).is_focused(window);
        let (edge, hovered) = crate::parts::field::field_edge(focused, false, cx);
        let entity = cx.entity();
        let field_bounds = self.field_bounds.clone();
        let measure = canvas(
            move |bounds, _, cx| {
                // The probe fills the field inside its 1 px border; the panel lines up
                // with the border's outer edge.
                field_bounds.set(bounds.dilate(px(1.)));
                let width = bounds.size.width;
                if entity.read(cx).field_width != width {
                    entity.update(cx, |bar, cx| {
                        bar.field_width = width;
                        cx.notify();
                    });
                }
            },
            |_, _, _, _| {},
        )
        // Without an inset it would start after the field's padding.
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let all = self.tokens(cx);
        let shown = self.tokens_that_fit(&all, window, cx);
        let hidden = all.len() - shown;
        let more = (hidden > 0).then(|| self.more_tokens(hidden, cx));
        let tokens: Vec<AnyElement> = all
            .into_iter()
            .take(shown)
            .enumerate()
            .map(|(ix, token)| self.token(ix, token, cx))
            .collect();
        div()
            .id("search-field")
            .debug_selector(|| "search-field".into())
            .relative()
            .flex()
            .flex_1()
            // Room for the input and a count of the filters; narrower, the bar's
            // other controls wrap under the field instead (in a list page's bar, which
            // keeps one line, the input is cut at its end).
            .min_w(px(if self.list_bar {
                LIST_FIELD_MIN_WIDTH
            } else {
                FIELD_MIN_WIDTH
            }))
            .items_center()
            .gap(space::S4)
            .h(t.metrics.control)
            .pl(space::S8)
            .pr(space::S4)
            .overflow_hidden()
            .rounded(t.radius_surface)
            // A field: the control fill, a quiet edge at rest, stronger on hover,
            // the focus colour as its edge when focused (`field_edge`).
            .border_1()
            .border_color(edge)
            .hover(move |s| s.border_color(hovered))
            .bg(role.control)
            .type_body()
            .text_color(role.text)
            .on_click(cx.listener(|this, _, window, cx| this.focus_field(window, cx)))
            .capture_action(cx.listener(|this, _: &Backspace, _, cx| {
                if this.input.read(cx).value().is_empty() && this.remove_last_filter(cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                cx.stop_propagation();
                this.open(Opener::Field, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.panel.is_some() {
                    cx.stop_propagation();
                    this.dismiss(false, window, cx);
                }
            }))
            .child(measure)
            .child(icon(Icon::Search).size(IconSize::Text).color(role.muted))
            .children(tokens)
            .children(more)
            .child(
                div()
                    .debug_selector(|| "search-input".into())
                    .flex_1()
                    .min_w(px(INPUT_MIN_WIDTH))
                    .child(Input::new(&self.input).appearance(false).w_full()),
            )
            .into_any_element()
    }

    /// How many of `tokens`, from the first, fit the field beside an input still
    /// [`INPUT_MIN_WIDTH`] wide; the rest collapse into a count ([`Self::more_tokens`]).
    /// All of them before the field has been measured.
    fn tokens_that_fit(&self, tokens: &[Token], window: &Window, cx: &App) -> usize {
        if self.field_width <= px(0.) || tokens.is_empty() {
            return tokens.len();
        }
        let caption = |text: String| {
            crate::parts::text_width(&text.into(), CAPTION_REMS, FontWeight::NORMAL, window, cx)
        };
        let widths: Vec<Pixels> = tokens
            .iter()
            .map(|token| {
                let text = caption(format!("{}:", token.label)) + caption(token.value.to_string());
                (text + px(TOKEN_CHROME)).min(px(TOKEN_MAX_WIDTH)) + space::S4
            })
            .collect();
        // The field's insets, border, search icon and the gap after it.
        let room = self.field_width - px(30.) - space::S4 - px(INPUT_MIN_WIDTH);
        let total = widths.iter().fold(px(0.), |sum, w| sum + *w);
        if total <= room {
            return tokens.len();
        }
        let count = |hidden: usize| {
            let words = kt!(cx, "kit-search-more-filters", count = hidden);
            caption(words) + px(TOKEN_CHROME) + space::S4
        };
        let mut used = px(0.);
        let mut shown = 0;
        for (ix, width) in widths.iter().enumerate() {
            if used + *width + count(tokens.len() - ix - 1) > room {
                break;
            }
            used += *width;
            shown += 1;
        }
        shown
    }

    /// The tokens that did not fit, as their count: it opens the panel, where every
    /// filter shows.
    fn more_tokens(&self, hidden: usize, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = tokens(cx);
        let role = t.color.role;
        div()
            .id("search-more-tokens")
            .debug_selector(|| "search-more-tokens".into())
            .flex()
            .flex_none()
            .items_center()
            .h(t.metrics.control - space::S8)
            .px(space::S6)
            .rounded(radius::CONTROL)
            .bg(role.accent_tint)
            .type_caption()
            .text_color(role.text)
            .whitespace_nowrap()
            .cursor_pointer()
            .on_mouse_down(crate::gpui::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation()
            })
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.open(Opener::Field, window, cx);
            }))
            .child(kt!(cx, "kit-search-more-filters", count = hidden))
            .into_any_element()
    }

    /// A token: the facet's label muted, what is picked, and a remove button.
    fn token(&self, ix: usize, token: Token, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = tokens(cx);
        let role = t.color.role;
        let key = token.facet.clone();
        let remove = div()
            .id(("search-token-remove", ix))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.))
            .rounded(radius::CONTROL)
            .text_color(role.muted)
            .hover(|s| s.bg(role.hover).text_color(role.text))
            .on_mouse_down(crate::gpui::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation()
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.remove_filter(&key, cx);
                this.focus_field(window, cx);
            }))
            .child(icon(Icon::Close).size(px(12.)).color(role.muted));
        div()
            .id(("search-token", ix))
            .flex()
            .flex_none()
            .items_center()
            .gap(space::S4)
            .max_w(px(TOKEN_MAX_WIDTH))
            .h(t.metrics.control - space::S8)
            .pl(space::S6)
            .pr(space::S2)
            .rounded(radius::CONTROL)
            .bg(role.accent_tint)
            .type_caption()
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .gap(space::S4)
                    .child(
                        div()
                            .flex_none()
                            .text_color(role.muted)
                            .child(format!("{}:", token.label)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(role.text)
                            .child(token.value),
                    ),
            )
            .child(remove)
            .into_any_element()
    }

    fn filters_button(&self, folded: bool, cx: &mut Context<'_, Self>) -> AnyElement {
        let count = self.state.filter_count();
        let format = Format::of(cx);
        let label = kt!(cx, "kit-search-filters");
        let button = if folded {
            // Its icon alone, the label its tooltip; a control wide again with a count.
            crate::parts::Button::icon_only("search-filters", icon(Icon::Filter))
                .tooltip(label)
                .when(count > 0, |b| b.size(crate::parts::ButtonSize::Chrome))
        } else {
            crate::parts::Button::new("search-filters", label)
                .variant(Emphasis::Secondary.variant())
                .icon(icon(Icon::Filter))
        };
        let button = button
            .track_focus(&self.filters_focus)
            .selected(self.panel.is_some())
            .when(count > 0, |b| {
                b.trailing(badge(format.count(count).text, cx))
            })
            .on_click(cx.listener(|this, _, window, cx| {
                if this.panel.is_some() {
                    this.dismiss(true, window, cx);
                } else {
                    this.open(Opener::Filters, window, cx);
                }
            }));
        div()
            .flex_none()
            .debug_selector(|| "search-filters".into())
            .child(button)
            .into_any_element()
    }

    fn result_count_element(&self, cx: &App) -> AnyElement {
        let role = tokens(cx).color.role;
        if self.loading {
            return skeleton_text(px(64.)).into_any_element();
        }
        let format = Format::of(cx);
        div()
            .flex_none()
            .type_body()
            .font_features(tabular_figures())
            .text_color(role.muted)
            .child(self.facets.result_count(self.matches.len(), &format).text)
            .into_any_element()
    }

    fn sort_menu(&self, folded: bool, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let current = self.facets.current_sort(&self.state)?;
        let texts = Texts::of(cx);
        let label = current.label(texts);
        let current_key = current.key.clone();
        let options: Vec<_> = self
            .facets
            .sorts()
            .iter()
            .map(|o| (o.key.clone(), o.label(texts)))
            .collect();
        let bar = cx.entity().downgrade();
        // As wide as its longest option, so picking another sort moves nothing.
        let fit: Vec<SharedString> = options.iter().map(|(_, l)| l.clone().into()).collect();
        let menu = MenuButton::new("search-sort", label, move |_, _| {
            options.iter().fold(Menu::new(), |menu, (key, label)| {
                let bar = bar.clone();
                let pick = key.clone();
                menu.item(
                    MenuItem::new(label.clone())
                        .toggle(*key == current_key)
                        .on_select(move |_, cx| {
                            if let Some(bar) = bar.upgrade() {
                                let pick = pick.clone();
                                bar.update(cx, |bar, cx| bar.set_sort(pick, cx));
                            }
                        }),
                )
            })
        })
        .fit_labels(fit)
        .when(folded, |menu| menu.icon(Icon::Sort));
        Some(
            div()
                .flex_none()
                .debug_selector(|| "search-sort".into())
                .child(menu)
                .into_any_element(),
        )
    }

    fn panel(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = tokens(cx);
        let role = t.color.role;
        let texts = Texts::of(cx);
        let format = Format::of(cx);
        let focused = self.panel_focus.is_focused(window);
        let mut index = 0usize;
        let mut sections: Vec<Div> = Vec::new();
        for section in &self.counts {
            let facet = &self.facets.facets()[section.facet];
            let single = facet.kind() != FacetKind::Any;
            let mut rows: Vec<AnyElement> = Vec::new();
            for choice in &section.choices {
                let at = index;
                index += 1;
                let entry = Entry::Choice(section.facet, choice.choice.clone());
                let none = choice.count == 0 && !choice.on;
                let label_color = if none { role.faint } else { role.text };
                let count_color = if none { role.faint } else { role.muted };
                let row = div()
                    .id(("search-choice", at))
                    .flex()
                    .items_center()
                    .gap(space::S8)
                    .h(t.metrics.table_row)
                    .px(space::S8)
                    .rounded(radius::CONTROL)
                    // One row is lit: the cursor's, which the pointer moves while the
                    // panel has focus.
                    .map(|d| highlight(d, focused, self.cursor == at, at, role.hover, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.cursor = at;
                        this.activate(&entry, cx);
                        this.panel_focus.focus(window, cx);
                    }))
                    .child(mark(choice.on, single, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .type_body()
                            .text_color(label_color)
                            .child(choice.label.clone()),
                    )
                    .child(if self.loading {
                        skeleton_caption(px(20.)).into_any_element()
                    } else {
                        div()
                            .flex_none()
                            .type_caption()
                            .font_features(tabular_figures())
                            .text_color(count_color)
                            .child(format.count(choice.count).text)
                            .into_any_element()
                    });
                rows.push(row.into_any_element());
            }
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(SECTION_MIN_WIDTH))
                    .gap(space::S2)
                    .child(
                        div()
                            .px(space::S8)
                            .pb(space::S2)
                            .type_caption()
                            .medium()
                            .text_color(role.muted)
                            .child(facet.label().clone()),
                    )
                    .children(rows),
            );
        }
        let clear_at = index;
        let clear = (!self.state.filters.is_empty()).then(|| {
            div()
                .flex()
                .justify_end()
                .pt(space::S8)
                .border_t_1()
                .border_color(role.divider)
                .child(
                    div()
                        .id("search-clear-all")
                        .flex()
                        .items_center()
                        .h(t.metrics.table_row)
                        .px(space::S8)
                        .rounded(radius::CONTROL)
                        .type_body()
                        .text_color(role.link)
                        .map(|d| {
                            highlight(
                                d,
                                focused,
                                self.cursor == clear_at,
                                clear_at,
                                role.hover,
                                cx,
                            )
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.clear_filters(cx);
                            this.panel_focus.focus(window, cx);
                        }))
                        .child(kt!(texts, "kit-search-clear-all")),
                )
        });
        use crate::overlay::placement::{
            Edge, Placement, WINDOW_MARGIN, corner, physical_anchor, place, right_to_left, widest,
        };
        let field = self.field_bounds.get();
        let viewport = window.viewport_size();
        let rtl = right_to_left(cx);
        // As wide as the field (or its least), held to the room on an edge.
        let width = self
            .field_width
            .max(px(PANEL_MIN_WIDTH))
            .min(widest(field, viewport.width));
        let placement = self
            .panel_size
            .get()
            .map(|size| place(field, size, viewport, rtl));
        let at = placement.unwrap_or(Placement {
            above: false,
            edge: Edge::Start,
            room: px(PANEL_MAX_HEIGHT),
            width,
        });
        let max_height = at.room.min(px(PANEL_MAX_HEIGHT));
        let (bounds, size) = (self.panel_bounds.clone(), self.panel_size.clone());
        deferred(
            anchored()
                .position_mode(AnchoredPositionMode::Window)
                .position(corner(field, at, rtl))
                .anchor(physical_anchor(at, rtl))
                .snap_to_window_with_margin(WINDOW_MARGIN)
                .child(
                    div()
                        .id("search-panel")
                        .debug_selector(|| "search-panel".into())
                        .key_context("KitSearchPanel")
                        .track_focus(&self.panel_focus)
                        .occlude()
                        .relative()
                        .w(width)
                        .max_h(max_height)
                        .flex()
                        .flex_col()
                        .rounded(radius::SURFACE)
                        .border_1()
                        .border_color(role.divider)
                        .bg(role.overlay)
                        .text_color(role.text)
                        .shadow_lg()
                        // Until it has been measured once it is drawn unseen.
                        .when(placement.is_none(), |d| d.opacity(0.))
                        .on_key_down(cx.listener(Self::on_panel_key))
                        // Measured on the surface, outside the scrolled box, so the probe
                        // never counts as content to scroll to.
                        .child(
                            canvas(
                                move |b, window, _| {
                                    bounds.set(b);
                                    if size.get() != Some(b.size) {
                                        size.set(Some(b.size));
                                        window.refresh();
                                    }
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                        )
                        .child(
                            div()
                                .id("search-panel-scroll")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .track_scroll(&self.panel_scroll)
                                .child(
                                    div()
                                        .debug_selector(|| "search-panel-content".into())
                                        .flex()
                                        .flex_col()
                                        .gap(space::S12)
                                        // Rows carry their own padding: 4 px around them,
                                        // as around a menu's items.
                                        .p(space::S4)
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .gap_x(space::S16)
                                                .gap_y(space::S12)
                                                .children(sections),
                                        )
                                        .children(clear),
                                ),
                        ),
                ),
        )
        .with_priority(1)
        .into_any_element()
    }
}

/// A panel row's light: while the panel has focus, the cursor's row only (the pointer
/// moves the cursor); without focus, the row under the pointer.
fn highlight<R: 'static>(
    row: crate::gpui::Stateful<Div>,
    focused: bool,
    current: bool,
    at: usize,
    hover: crate::gpui::Hsla,
    cx: &mut Context<'_, SearchBar<R>>,
) -> crate::gpui::Stateful<Div> {
    if focused {
        row.when(current, |d| d.bg(hover)).on_hover(cx.listener(
            move |this, hovered: &bool, _, cx| {
                if *hovered && this.cursor != at {
                    this.cursor = at;
                    cx.notify();
                }
            },
        ))
    } else {
        row.hover(move |s| s.bg(hover))
    }
}

/// A choice's mark: a box for any-of facets, a round one for the others; filled in
/// the accent when on.
fn mark(on: bool, single: bool, cx: &App) -> Div {
    let role = tokens(cx).color.role;
    let size = px(14.);
    let frame = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .border_1();
    if single {
        frame
            .rounded_full()
            .border_color(if on { role.accent } else { role.border })
            .when(on, |d| {
                d.child(div().size(px(6.)).rounded_full().bg(role.accent))
            })
    } else {
        frame
            .rounded(px(3.))
            .border_color(if on { role.accent } else { role.border })
            .when(on, |d| {
                d.bg(role.accent)
                    .child(icon(Icon::Done).size(px(10.)).color(role.on_accent))
            })
    }
}

impl<R: 'static> Render for SearchBar<R> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        // Drawn, so on the page shown: Ctrl+F from outside the page lands here.
        let me = cx.entity().downgrade();
        cx.default_global::<ShownSearch>().0.insert(
            window.window_handle().window_id(),
            Rc::new(move |window, cx| {
                if let Some(bar) = me.upgrade() {
                    bar.update(cx, |bar, cx| {
                        bar.dismiss(false, window, cx);
                        bar.focus_field(window, cx);
                    });
                }
            }),
        );
        let bar_bounds = self.bar_bounds.clone();
        let panel_bounds = self.panel_bounds.clone();
        let open = self.panel.is_some();
        let entity = cx.entity().downgrade();
        // A click outside the bar and the panel closes the panel and leaves focus where
        // the click put it.
        let measure = canvas(
            {
                let bar_bounds = bar_bounds.clone();
                move |b, _, _| bar_bounds.set(b)
            },
            move |_, _, window, _| {
                if !open {
                    return;
                }
                let bar_bounds = bar_bounds.clone();
                let panel_bounds = panel_bounds.clone();
                let entity = entity.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let at = event.position;
                    if bar_bounds.get().contains(&at) || panel_bounds.get().contains(&at) {
                        return;
                    }
                    if let Some(bar) = entity.upgrade() {
                        bar.update(cx, |bar, cx| bar.dismiss(false, window, cx));
                    }
                });
            },
        )
        .absolute()
        .size_full();
        let fold = self.fold(window, cx);
        let field = self.field(window, cx);
        let filters = self.filters_button(fold >= Fold::SortAndFilters, cx);
        let count = (!self.list_bar).then(|| self.result_count_element(cx));
        let sort = self.sort_menu(fold >= Fold::Sort, cx);
        let entity = cx.entity();
        let width = canvas(
            move |bounds, _, cx| {
                let width = bounds.size.width;
                if (entity.read(cx).width - width).abs() >= px(0.5) {
                    entity.update(cx, |bar, cx| {
                        bar.width = width;
                        cx.notify();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let panel = open.then(|| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(self.panel(window, cx))
        });
        div()
            .id(ElementId::Name(self.id.clone()))
            .key_context(SCOPE)
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.dismiss(false, window, cx);
                this.focus_field(window, cx);
            }))
            .relative()
            .flex()
            .when(!self.list_bar, |el| el.flex_wrap())
            .items_center()
            .gap(space::S8)
            .w_full()
            .child(measure)
            .when(self.list_bar, |el| el.child(width))
            .child(field)
            .child(filters)
            .children(count)
            .children(sort)
            .children(panel)
    }
}
