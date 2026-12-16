//! The command palette (Ctrl+K): one search field over the app's pages, its records
//! and every registered action. Each result is labelled by its kind ("Page",
//! "Order", "Action") in a quiet badge after it, never as a prefix. Up and Down
//! move, Enter runs, Esc clears the field and then closes. With the field empty,
//! the items used last come first.
//!
//! The app feeds it with [`add_palette_source`]; the registry's actions join
//! without asking. gpui-component's command palette draws and drives it, in a
//! dialog.

use std::cell::RefCell;
use std::rc::Rc;

use super::keys::{KeyNames, binding_keys};
use super::registry::{Shortcut, shortcuts};
use super::{OpenPalette, key_caps, run_action};
use crate::gpui::component::IndexPath;
use crate::gpui::component::WindowExt as _;
use crate::gpui::component::command::{Command, CommandItem, CommandState};
use crate::gpui::prelude::*;
use crate::gpui::{App, ElementId, Global, SharedString, Window, div, px};
use crate::l10n::kt;
use crate::overlay::OverlayKind;
use crate::parts::{TypeScale as _, badge};
use crate::{radius, space, tokens};

type Run = Rc<dyn Fn(&mut Window, &mut App)>;
type Source = Rc<dyn Fn(&str, &App) -> Vec<PaletteItem>>;

/// The kind of a page; its badge says it in the locale's words ([`kind_title`]).
// l10n: literal (a key; shown through the catalogue)
pub const PAGE: &str = "Page";
/// The kind of a registered action; its badge says it in the locale's words.
// l10n: literal (a key; shown through the catalogue)
pub const ACTION: &str = "Action";

/// A kind's badge: the app's kinds as given (already translated), the kit's own
/// ([`PAGE`], [`ACTION`]) in the locale's words.
pub fn kind_title(kind: &str, cx: &App) -> SharedString {
    match kind {
        PAGE => kt!(cx, "kit-palette-kind-page").into(),
        ACTION => kt!(cx, "kit-palette-kind-action").into(),
        other => SharedString::from(other.to_owned()),
    }
}
/// How many used items the palette remembers.
pub const RECENT_COUNT: usize = 8;

/// One thing the palette can find and run: a page to go to, a record to open, an
/// action to run.
#[derive(Clone)]
pub struct PaletteItem {
    id: SharedString,
    kind: SharedString,
    label: SharedString,
    detail: Option<SharedString>,
    keywords: Vec<SharedString>,
    shortcut: Option<SharedString>,
    run: Run,
}

impl PaletteItem {
    /// An item of `kind` (its label in the badge: "Order", "Customer"). `id` is
    /// stable across openings ("order:41"): the palette remembers recent items by it.
    pub fn new(
        kind: impl Into<SharedString>,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            label: label.into(),
            detail: None,
            keywords: Vec::new(),
            shortcut: None,
            run: Rc::new(run),
        }
    }

    /// A page of the app: `run` goes there.
    pub fn page(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        let id = id.into();
        Self::new(PAGE, format!("page:{id}"), label, run)
    }

    /// A registered action: its name, its keystroke, and running it dispatches it
    /// where focus is.
    pub fn action(shortcut: &Shortcut) -> Self {
        let action = shortcut.action().boxed_clone();
        let mut item = Self::new(
            ACTION,
            format!("action:{}", shortcut.action().name()),
            shortcut.name().clone(),
            move |window, cx| run_action(action.as_ref(), window, cx),
        );
        item.shortcut = Some(shortcut.typed_keystrokes().clone());
        item.detail = shortcut.description_text().cloned();
        item
    }

    /// A second line: where the page is, the record's state.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Other words it is found by.
    pub fn keywords(mut self, keywords: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.keywords.extend(keywords.into_iter().map(Into::into));
        self
    }

    pub fn id(&self) -> &SharedString {
        &self.id
    }
    pub fn kind(&self) -> &SharedString {
        &self.kind
    }
    pub fn label(&self) -> &SharedString {
        &self.label
    }
}

impl std::fmt::Debug for PaletteItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaletteItem")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("label", &self.label)
            .finish()
    }
}

#[derive(Default)]
struct Palette {
    sources: Vec<Source>,
    recent: Vec<SharedString>,
}

impl Global for Palette {}

/// Feed the palette: `source` gets the query (maybe empty) and returns the items it
/// has for it (a fixed list of pages, records that match). The palette ranks them.
pub fn add_palette_source(source: impl Fn(&str, &App) -> Vec<PaletteItem> + 'static, cx: &mut App) {
    cx.default_global::<Palette>().sources.push(Rc::new(source));
}

/// The ids of the items run last, the latest first.
pub fn recent_items(cx: &App) -> Vec<SharedString> {
    cx.try_global::<Palette>()
        .map(|p| p.recent.clone())
        .unwrap_or_default()
}

/// Remember `id` as run just now (the palette does this itself; an app may too, for
/// a record opened elsewhere).
pub fn note_recent(id: impl Into<SharedString>, cx: &mut App) {
    let id = id.into();
    let recent = &mut cx.default_global::<Palette>().recent;
    recent.retain(|r| r != &id);
    recent.insert(0, id);
    recent.truncate(RECENT_COUNT);
}

/// Every item the sources and the registry have for `query`, unranked.
pub fn palette_items(query: &str, cx: &App) -> Vec<PaletteItem> {
    let sources: Vec<Source> = cx
        .try_global::<Palette>()
        .map(|p| p.sources.clone())
        .unwrap_or_default();
    let mut items: Vec<PaletteItem> = sources.iter().flat_map(|s| s(query, cx)).collect();
    items.extend(
        shortcuts(cx)
            .iter()
            .filter(|s| s.in_palette() && !s.action().partial_eq(&OpenPalette))
            .map(PaletteItem::action),
    );
    items
}

/// How well `item` matches a lowercase query: lower is better, `None` is no match.
fn match_rank(item: &PaletteItem, query: &str) -> Option<u8> {
    let label = item.label.to_lowercase();
    if label == query {
        Some(0)
    } else if label.starts_with(query) {
        Some(1)
    } else if label
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(query))
    {
        Some(2)
    } else if label.contains(query) {
        Some(3)
    } else if item.kind.to_lowercase().starts_with(query)
        || item
            .keywords
            .iter()
            .chain(item.detail.iter())
            .any(|k| k.to_lowercase().contains(query))
    {
        Some(4)
    } else {
        None
    }
}

/// The items for `query` in the order shown. With an empty query: the `recent`
/// ones first (latest first), then the rest as given. With one: those that match,
/// best match first (the whole label, its start, a word's start, anywhere in it,
/// then the kind, keywords and detail); among equals, recent first, then as given.
pub fn rank(items: Vec<PaletteItem>, query: &str, recent: &[SharedString]) -> Vec<PaletteItem> {
    let query = query.trim().to_lowercase();
    let recency = |item: &PaletteItem| {
        recent
            .iter()
            .position(|r| r == &item.id)
            .unwrap_or(usize::MAX)
    };
    let mut scored: Vec<(u8, usize, usize, PaletteItem)> = items
        .into_iter()
        .enumerate()
        .filter_map(|(ix, item)| {
            let score = if query.is_empty() {
                0
            } else {
                match_rank(&item, &query)?
            };
            Some((score, recency(&item), ix, item))
        })
        .collect();
    scored.sort_by_key(|(score, recency, ix, _)| (*score, *recency, *ix));
    // One entry per id: two sources may offer the same page.
    let mut seen = std::collections::HashSet::new();
    scored
        .into_iter()
        .map(|(_, _, _, item)| item)
        .filter(|item| seen.insert(item.id.clone()))
        .collect()
}

/// Remember the item and run it.
fn run_item(item: &PaletteItem, window: &mut Window, cx: &mut App) {
    note_recent(item.id.clone(), cx);
    (item.run)(window, cx);
}

/// Open the palette in `window`, closing any other overlay. What Ctrl+K does.
pub fn open_palette(window: &mut Window, cx: &mut App) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let key = ElementId::NamedInteger(
        "kit-palette".into(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    );
    let opened = Rc::new(std::cell::Cell::new(None));
    crate::overlay::claim(
        OverlayKind::Dialog,
        key.clone(),
        {
            let opened = opened.clone();
            move |window, cx| {
                if let Some(id) = opened.get() {
                    window.close_dialog_by_id(id, cx);
                }
            }
        },
        window,
        cx,
    );
    let state = cx.new(|cx| CommandState::new(window, cx));
    let dialog_opened = opened.clone();
    // The items as last shown: Enter's index points into them.
    let shown: Rc<RefCell<Vec<PaletteItem>>> = Rc::default();
    let dialog_state = state.clone();
    let id = window.open_dialog(cx, move |dialog, _window, cx| {
        let t = tokens(cx);
        let role = t.color.role;
        let query = dialog_state.read(cx).query(cx);
        let items = rank(palette_items(&query, cx), &query, &recent_items(cx));
        *shown.borrow_mut() = items.clone();
        let rows = items.into_iter().map(|item| {
            let row = item.clone();
            CommandItem::new()
                .label(item.label.clone())
                .child(move |_, cx| palette_row(&row, cx))
        });
        let confirm = {
            let shown = shown.clone();
            let opened = dialog_opened.clone();
            move |index: IndexPath, window: &mut Window, cx: &mut App| {
                let Some(item) = shown.borrow().get(index.row).cloned() else {
                    return;
                };
                if let Some(id) = opened.get() {
                    window.close_dialog_by_id(id, cx);
                }
                // Run once focus is back where the palette was opened from, so an
                // action reaches the view it is for.
                window.defer(cx, move |window, cx| run_item(&item, window, cx));
            }
        };
        let release = key.clone();
        dialog
            .w(px(560.))
            .overlay(true)
            .overlay_closable(true)
            .keyboard(true)
            .close_button(false)
            .bg(role.overlay)
            .text_color(role.text)
            .border_color(role.divider)
            .rounded(radius::PANEL)
            .p(space::S8)
            .child(
                Command::new(&dialog_state)
                    .filterable(false)
                    .bordered(false)
                    .placeholder(kt!(cx, "kit-palette-placeholder"))
                    .max_h(px(400.))
                    .items(rows)
                    .empty(|_, _, cx| {
                        div()
                            .p(space::S16)
                            .type_body()
                            .text_color(tokens(cx).color.role.muted)
                            .child(kt!(cx, "kit-palette-nothing"))
                    })
                    .on_query(|_, window, _| window.refresh())
                    .on_confirm(confirm),
            )
            .on_close(move |_, window, cx| crate::overlay::release(&release, window, cx))
    });
    opened.set(Some(id));
    state.update(cx, |state, cx| state.focus(window, cx));
}

/// A result: its label (and detail), its kind in a quiet badge, its keystroke in caps.
fn palette_row(item: &PaletteItem, cx: &App) -> crate::gpui::Div {
    let role = tokens(cx).color.role;
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(space::S8)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(div().type_body().truncate().child(item.label.clone()))
                .children(item.detail.clone().map(|detail| {
                    div()
                        .type_caption()
                        .truncate()
                        .text_color(role.muted)
                        .child(detail)
                })),
        )
        .children(
            item.shortcut
                .as_deref()
                .and_then(|binding| binding_keys(binding, &KeyNames::of(cx)))
                .map(|strokes| key_caps(&strokes)),
        )
        .child(badge(kind_title(&item.kind, cx), cx))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str, id: &str, label: &str) -> PaletteItem {
        PaletteItem::new(kind, id, label, |_, _| {})
    }

    fn labels(items: &[PaletteItem]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_ref()).collect()
    }

    fn sample() -> Vec<PaletteItem> {
        vec![
            PaletteItem::page("orders", "Orders", |_, _| {}),
            PaletteItem::page("stock", "Stock", |_, _| {}).keywords(["inventory"]),
            item("Order", "order:41", "Oak table for Marten"),
            item("Order", "order:42", "Walnut shelf"),
            item(ACTION, "action:new", "New order"),
            item(ACTION, "action:theme", "Switch theme"),
        ]
    }

    #[test]
    fn an_empty_query_shows_recent_items_first() {
        let recent = ["order:42".into(), "action:theme".into()];
        let ranked = rank(sample(), "", &recent);
        assert_eq!(
            labels(&ranked),
            vec![
                "Walnut shelf",
                "Switch theme",
                "Orders",
                "Stock",
                "Oak table for Marten",
                "New order"
            ]
        );
    }

    #[test]
    fn a_query_ranks_by_how_it_matches() {
        let ranked = rank(sample(), "order", &[]);
        // The label's start, then a word's start, then the kind ("Order"); others
        // drop out.
        assert_eq!(
            labels(&ranked),
            vec![
                "Orders",
                "New order",
                "Oak table for Marten",
                "Walnut shelf"
            ]
        );
        // Kind and keywords find things too, after any label match.
        assert_eq!(labels(&rank(sample(), "invent", &[])), vec!["Stock"]);
        let ranked = rank(sample(), "o", &[]);
        assert_eq!(ranked.first().unwrap().label.as_ref(), "Orders");
    }

    #[test]
    fn among_equal_matches_recent_comes_first() {
        let recent = ["order:42".into()];
        let ranked = rank(sample(), "w", &recent);
        assert_eq!(labels(&ranked)[0], "Walnut shelf");
        let ranked = rank(sample(), "s", &["action:theme".into()]);
        assert_eq!(
            labels(&ranked),
            vec!["Switch theme", "Stock", "Walnut shelf", "Orders"]
        );
    }

    #[test]
    fn every_item_carries_its_kind() {
        let items = sample();
        let kinds: Vec<&str> = items.iter().map(|i| i.kind.as_ref()).collect();
        assert_eq!(kinds, vec![PAGE, PAGE, "Order", "Order", ACTION, ACTION]);
        // The kind is a badge, not part of the label.
        assert!(
            sample()
                .iter()
                .all(|i| !i.label.starts_with(i.kind.as_ref()))
        );
    }

    #[test]
    fn duplicates_show_once() {
        let mut items = sample();
        items.push(PaletteItem::page("orders", "Orders", |_, _| {}));
        assert_eq!(rank(items, "orders", &[]).len(), 1);
    }

    use crate::gpui::{self, TestAppContext};

    gpui::actions!(palette_test, [Archive]);

    #[gpui::test]
    fn registered_actions_join_and_recent_is_remembered(cx: &mut TestAppContext) {
        use super::super::registry::register;
        cx.update(|cx| {
            register(
                Shortcut::new(Archive, "ctrl-shift-a", "Archive the order").group("Orders"),
                cx,
            )
            .unwrap();
            register(
                Shortcut::new(OpenPalette, "ctrl-k", "Search everything"),
                cx,
            )
            .unwrap();
            add_palette_source(
                |_, _| vec![PaletteItem::page("orders", "Orders", |_, _| {})],
                cx,
            );
            let items = palette_items("", cx);
            let labels: Vec<&str> = items.iter().map(|i| i.label.as_ref()).collect();
            // The palette does not offer itself.
            assert_eq!(labels, vec!["Orders", "Archive the order"]);
            assert_eq!(items[1].kind.as_ref(), ACTION);
            for id in ["a", "b", "a"] {
                note_recent(id, cx);
            }
            assert_eq!(recent_items(cx), vec![SharedString::from("a"), "b".into()]);
        });
    }
}
