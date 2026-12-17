use std::rc::Rc;

use super::measure::label_width;
use crate::gpui::component::Icon as ComponentIcon;
use crate::gpui::component::searchable_list::{SearchableListItem, SearchableVec};
use crate::gpui::component::select::{Select, SelectEvent, SelectState};
use crate::gpui::prelude::*;
use crate::gpui::{
    App, Context, ElementId, Entity, Focusable as _, Pixels, SharedString, Subscription, Window,
    div, px,
};
use crate::icons::{Icon, IconSize, IconWeight};
use crate::keyboard::{FocusRing as _, focus_visible};
use crate::parts::{TypeScale as _, icon};
use crate::{space, tokens};

/// One record or page a crumb can switch to.
#[derive(Clone, Debug, PartialEq)]
pub struct CrumbItem {
    pub id: SharedString,
    pub label: SharedString,
}

impl CrumbItem {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

impl SearchableListItem for CrumbItem {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &SharedString {
        &self.id
    }

    fn matches(&self, query: &str) -> bool {
        crumb_matches(&self.label, query)
    }
}

/// Whether a crumb's sibling labelled `label` is found by `query`: every word of the
/// query occurs in the label, in any order, ignoring case ("ord 42" finds
/// "Order 1042"). An empty query finds everything.
pub fn crumb_matches(label: &str, query: &str) -> bool {
    let label = label.to_lowercase();
    query
        .split_whitespace()
        .all(|word| label.contains(&word.to_lowercase()))
}

/// One step of a breadcrumb: where you are at that level, and the places beside it
/// (the other pages, the other orders) its popup switches to.
#[derive(Clone, Debug, PartialEq)]
pub struct Crumb {
    pub id: SharedString,
    pub label: SharedString,
    pub siblings: Vec<CrumbItem>,
}

impl Crumb {
    /// A crumb with nothing to switch to: a plain label.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            siblings: Vec::new(),
        }
    }

    /// What the crumb's popup lists, itself included (it is added first if missing).
    pub fn siblings(mut self, siblings: Vec<CrumbItem>) -> Self {
        self.siblings = siblings;
        if !self.siblings.is_empty() && !self.siblings.iter().any(|s| s.id == self.id) {
            self.siblings
                .insert(0, CrumbItem::new(self.id.clone(), self.label.clone()));
        }
        self
    }
}

/// Called with the crumb's level (0 is the first) and the id chosen in its popup.
pub type CrumbHandler = Rc<dyn Fn(usize, &SharedString, &mut Window, &mut App)>;

/// Where you are, as crumbs in the title bar (Orders, then Order 1042), and how you
/// switch: each crumb with siblings opens a popup listing them (arrows and Enter to
/// go, Esc to close), under a search field once there are more than
/// [`SEARCH_FROM`] (type to filter): a search over a handful reads as busywork. A crumb before the last
/// carries a chevron towards the next; the last one, the record, a caret.
///
/// The popup is gpui-component's searchable `Select`; its state lives with the view
/// that renders the breadcrumb, one per level.
#[derive(IntoElement)]
pub struct Breadcrumb {
    id: ElementId,
    crumbs: Vec<Crumb>,
    last_only: bool,
    on_select: Option<CrumbHandler>,
}

impl Breadcrumb {
    pub fn new(id: impl Into<ElementId>, crumbs: Vec<Crumb>) -> Self {
        Self {
            id: id.into(),
            crumbs,
            last_only: false,
            on_select: None,
        }
    }

    /// Only the last crumb, as the title of a phone's title bar (which still switches
    /// the record).
    pub fn last_only(mut self, last_only: bool) -> Self {
        self.last_only = last_only;
        self
    }

    pub fn on_select(
        mut self,
        f: impl Fn(usize, &SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

/// A crumb's popup gets its search field with more siblings than this.
pub const SEARCH_FROM: usize = 10;

/// Whether a popup over `items` gets a search field.
fn searchable(items: &[CrumbItem]) -> bool {
    items.len() > SEARCH_FROM
}

/// The popup state behind one level's crumb.
struct CrumbSwitcher {
    select: Entity<SelectState<SearchableVec<CrumbItem>>>,
    items: Vec<CrumbItem>,
    level: usize,
    on_select: Option<CrumbHandler>,
    _confirm: Subscription,
}

impl CrumbSwitcher {
    fn new(crumb: &Crumb, level: usize, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let items = crumb.siblings.clone();
        let (select, confirm) = Self::select(&items, window, cx);
        Self {
            select,
            items,
            level,
            on_select: None,
            _confirm: confirm,
        }
    }

    /// The popup's state over `items`, searchable by their count, and its confirm.
    fn select(
        items: &[CrumbItem],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> (Entity<SelectState<SearchableVec<CrumbItem>>>, Subscription) {
        let search = searchable(items);
        let list = SearchableVec::new(items.to_vec());
        let select = cx.new(|cx| SelectState::new(list, None, window, cx).searchable(search));
        let confirm = cx.subscribe_in(
            &select,
            window,
            |this: &mut Self, _, event: &SelectEvent<_>, window, cx| {
                let SelectEvent::Confirm(Some(id)) = event else {
                    return;
                };
                if let Some(f) = this.on_select.clone() {
                    f(this.level, id, window, cx);
                }
            },
        );
        (select, confirm)
    }

    /// Bring the popup in step with `crumb`: its siblings, and itself selected.
    fn sync(&mut self, crumb: &Crumb, window: &mut Window, cx: &mut Context<'_, Self>) {
        let current = crumb.id.clone();
        if searchable(&self.items) != searchable(&crumb.siblings) {
            // gpui-component sets a select's search only as it is built.
            self.items = crumb.siblings.clone();
            (self.select, self._confirm) = Self::select(&self.items, window, cx);
        } else if self.items != crumb.siblings {
            self.items = crumb.siblings.clone();
            let items = SearchableVec::new(self.items.clone());
            self.select
                .update(cx, |select, cx| select.set_items(items, window, cx));
        }
        let selected = self.select.read(cx).selected_value().cloned();
        if selected.as_ref() != Some(&current) {
            self.select.update(cx, |select, cx| {
                select.set_selected_value(&current, window, cx)
            });
        }
    }
}

/// How wide a crumb's trigger is: its label, the gap and icon, the inset and border.
fn crumb_width(label: Pixels, rem: Pixels) -> Pixels {
    label + rem + space::S8 * 2. + px(4.)
}

impl RenderOnce for Breadcrumb {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let r = t.color.role;
        let count = self.crumbs.len();
        let first = if self.last_only {
            count.saturating_sub(1)
        } else {
            0
        };
        let on_select = self.on_select;
        let mut row = div()
            .id(self.id.clone())
            .flex()
            .items_center()
            .gap(space::S2)
            .min_w_0()
            .overflow_hidden();
        for (level, crumb) in self.crumbs.into_iter().enumerate().skip(first) {
            let last = level + 1 == count;
            let color = if last { r.text } else { r.muted };
            let glyph = if last { Icon::Expand } else { Icon::Open };
            if crumb.siblings.is_empty() {
                row = row.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(space::S4)
                        .px(space::S8)
                        .type_label()
                        .text_color(color)
                        .child(crumb.label.clone())
                        .when(!last, |el| {
                            el.child(icon(Icon::Open).size(IconSize::Text).color(r.faint))
                        }),
                );
                continue;
            }
            let switcher = window.with_element_namespace(self.id.clone(), |window| {
                window.use_keyed_state(("crumb", level), cx, |window, cx| {
                    CrumbSwitcher::new(&crumb, level, window, cx)
                })
            });
            let select = switcher.update(cx, |switcher, cx| {
                switcher.level = level;
                switcher.on_select = on_select.clone();
                switcher.sync(&crumb, window, cx);
                switcher.select.clone()
            });
            let width =
                crumb_width(label_width(&crumb.label, window, cx), window.rem_size()).min(px(280.));
            // The select takes focus (a Tab stop; Enter opens it): the kit's ring shows
            // around the crumb while it came from the keyboard.
            let focus = select.read(cx).focus_handle(cx);
            let ring = focus_visible(&focus, window, cx);
            row = row.child(
                div()
                    .id(("crumb", level))
                    .relative()
                    .focus_ring(ring, t.radius_control, cx)
                    .flex_none()
                    .w(width)
                    .rounded(t.radius_control)
                    .text_color(color)
                    .occlude()
                    .hover(move |s| s.bg(r.hover))
                    .child(
                        Select::new(&select)
                            .id(("crumb-select", level))
                            .appearance(false)
                            .icon(ComponentIcon::empty().path(glyph.path(IconWeight::Regular)))
                            .menu_width(px(280.))
                            // Shown only when the crumb is not among its siblings: its
                            // own name, never gpui-component's "Please select".
                            .placeholder(crumb.label.clone())
                            .search_placeholder(crate::l10n::kt!(cx, "kit-crumb-search"))
                            .w_full()
                            .h(t.metrics.control)
                            .px(space::S8)
                            .type_label(),
                    ),
            );
        }
        row
    }
}

/// The crumbs for page `id` in a nav tree: one per level from the top down to the
/// page, named by the items' labels, each offering its level's pages as siblings. A
/// sub page reads `Orders > Archive`, and either crumb switches within its level.
/// Append crumbs for a record below the page yourself. Empty when `id` is not in
/// `items`.
pub fn nav_crumbs(items: &[crate::parts::NavItem], id: &str) -> Vec<Crumb> {
    let mut crumbs = Vec::new();
    let mut level = items;
    for item in super::nav_trail(items, id) {
        let siblings = level
            .iter()
            .map(|i| CrumbItem::new(i.id.clone(), i.label.clone()))
            .collect();
        crumbs.push(Crumb::new(item.id.clone(), item.label.clone()).siblings(siblings));
        level = &item.sub_pages;
    }
    crumbs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::component::searchable_list::SearchableListDelegate as _;
    use crate::gpui::{self, EmptyView, TestAppContext};

    #[test]
    fn every_word_of_the_query_must_occur() {
        assert!(crumb_matches("Order 1042", ""));
        assert!(crumb_matches("Order 1042", "order"));
        assert!(crumb_matches("Order 1042", "ORD 42"));
        assert!(crumb_matches("Order 1042", "1042 ord"));
        assert!(!crumb_matches("Order 1042", "order 1043"));
        assert!(!crumb_matches("Customers", "order"));
    }

    /// The popup's list filters with [`crumb_matches`].
    #[gpui::test]
    fn the_popup_filters_its_siblings_by_words(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let window = cx.add_window(|_, _| EmptyView);
        window
            .update(cx, |_, window, cx| {
                let mut list = SearchableVec::new(
                    (1040..1046)
                        .map(|n| CrumbItem::new(format!("o-{n}"), format!("Order {n}")))
                        .collect::<Vec<_>>(),
                );
                assert_eq!(list.items_count(0), 6);
                drop(list.perform_search("ord 42", window, cx));
                assert_eq!(list.items_count(0), 1);
                drop(list.perform_search("order", window, cx));
                assert_eq!(list.items_count(0), 6);
                drop(list.perform_search("invoice", window, cx));
                assert_eq!(list.items_count(0), 0);
            })
            .unwrap();
    }

    #[test]
    fn only_a_long_list_of_siblings_gets_a_search() {
        let items = |n: usize| {
            (0..n)
                .map(|i| CrumbItem::new(format!("p-{i}"), format!("Page {i}")))
                .collect::<Vec<_>>()
        };
        assert!(!searchable(&items(6)), "a handful: no search");
        assert!(!searchable(&items(SEARCH_FROM)));
        assert!(searchable(&items(SEARCH_FROM + 1)));
    }

    #[test]
    fn a_crumb_lists_itself_among_its_siblings() {
        let crumb = Crumb::new("o-1042", "Order 1042")
            .siblings(vec![CrumbItem::new("o-1041", "Order 1041")]);
        assert_eq!(crumb.siblings[0].id.as_ref(), "o-1042");
        assert_eq!(crumb.siblings.len(), 2);
        let crumb = Crumb::new("o-1", "Order 1").siblings(vec![
            CrumbItem::new("o-0", "Order 0"),
            CrumbItem::new("o-1", "Order 1"),
        ]);
        assert_eq!(crumb.siblings.len(), 2, "not added twice");
        assert!(
            Crumb::new("home", "Home")
                .siblings(Vec::new())
                .siblings
                .is_empty()
        );
    }

    #[test]
    fn nav_crumbs_follow_the_nav_down_to_a_sub_page() {
        use crate::parts::{Icon, NavItem};
        let nav = vec![
            NavItem::new("home", "Home", Icon::Home),
            NavItem::new("orders", "Orders", Icon::Folder).sub_pages(vec![
                NavItem::new("open", "Open", Icon::Clock),
                NavItem::new("archive", "Archive", Icon::Calendar),
            ]),
        ];
        let crumbs = super::nav_crumbs(&nav, "archive");
        let labels: Vec<&str> = crumbs.iter().map(|c| c.label.as_ref()).collect();
        assert_eq!(labels, ["Orders", "Archive"]);
        let siblings: Vec<&str> = crumbs[1]
            .siblings
            .iter()
            .map(|s| s.label.as_ref())
            .collect();
        assert_eq!(siblings, ["Open", "Archive"]);
        assert_eq!(crumbs[0].siblings.len(), 2);
        assert!(super::nav_crumbs(&nav, "nowhere").is_empty());
    }
}
