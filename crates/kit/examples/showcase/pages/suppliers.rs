//! Suppliers: who delivers what, under its search, and the open supplier's materials
//! beside the list, those running low first. What each supplies comes with the
//! materials: when those fail, the rows say so on their own, and the names stay.

use veelume_kit::format::{Format, Missing};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, Context, Entity, SharedString, Subscription, Task, Window, div, px,
};
use veelume_kit::parts::{
    Button, DataRow, EmptyState, Facet, Facets, Fact, FailedPage, Icon, ListDetail,
    ListDetailState, ListRow, Load, LoadState, RowList, SearchBar, SearchEvent, Shown, SortValue,
    SortWords, Tone, TypeScale as _, bar, detail_header, empty_state, facts, icon, scroll_area,
    skeleton_facts, skeleton_list,
};
use veelume_kit::{space, tokens};

use super::{load, local, open_settings};
use crate::app::{navigate, open_material};
use crate::backend::{MaterialRow, Revision, backend};
use crate::model::{Supplier, SupplierId};
use crate::route::Route;

/// The suppliers' scope: words search the name and the town; the facet is how long
/// they take to deliver.
fn facets() -> Facets<Supplier> {
    Facets::new("Search suppliers by name or town", "supplier", "suppliers")
        .text(|s: &Supplier| s.name.clone().into())
        .text(|s: &Supplier| s.town.clone().into())
        .facet(
            Facet::range("lead", "Lead time", |s: &Supplier| {
                Some(f64::from(s.lead_time_days))
            })
            .band("Within a week", None, Some(6.))
            .band("One to two weeks", Some(6.), Some(11.))
            .band("Longer", Some(11.), None)
            .format(|days, f| f.plural(days.round() as i64, "working day", "working days")),
        )
        .sort_both("name", "Name", SortWords::Alphabet, |s: &Supplier| {
            SortValue::Text(s.name.clone().into())
        })
        .sort_both("lead", "Lead time", SortWords::Amount, |s: &Supplier| {
            SortValue::Number(f64::from(s.lead_time_days))
        })
}

pub struct SuppliersPage {
    open: Option<SupplierId>,
    list: LoadState<Vec<Supplier>>,
    /// Every material, for what each supplier supplies.
    materials: LoadState<Vec<MaterialRow>>,
    search: Option<Entity<SearchBar<Supplier>>>,
    split: Entity<ListDetailState>,
    _loads: [Task<()>; 2],
    _subscriptions: Vec<Subscription>,
}

impl SuppliersPage {
    pub fn new(open: Option<SupplierId>, cx: &mut Context<'_, Self>) -> Self {
        let split = cx.new(|cx| {
            let mut state = ListDetailState::new(px(420.));
            state.select(open.map(|id| SharedString::from(id.to_string())), cx);
            state
        });
        let subscriptions = vec![
            cx.observe(&split, |_, _, cx| cx.notify()),
            cx.observe_global::<Revision>(|this, cx| this.load(cx)),
        ];
        let mut page = Self {
            open,
            list: LoadState::new(),
            materials: LoadState::new(),
            search: None,
            split,
            _loads: [Task::ready(()), Task::ready(())],
            _subscriptions: subscriptions,
        };
        page.load(cx);
        page
    }

    pub fn show(&mut self, open: Option<SupplierId>, cx: &mut Context<'_, Self>) {
        self.open = open;
        self.split.update(cx, |s, cx| {
            s.select(open.map(|id| SharedString::from(id.to_string())), cx)
        });
        cx.notify();
    }

    /// The suppliers the breadcrumb switches between, by name.
    pub fn crumb_suppliers(&self) -> Vec<(SupplierId, String)> {
        self.list
            .data()
            .map(|rows| rows.iter().map(|s| (s.id, s.name.clone())).collect())
            .unwrap_or_default()
    }

    pub fn name_of(&self, id: SupplierId) -> Option<String> {
        self.list
            .data()
            .and_then(|rows| rows.iter().find(|s| s.id == id).map(|s| s.name.clone()))
    }

    /// The supplier shows alone (a narrow window): the title bar has Back.
    pub fn detail_alone(&self, cx: &App) -> bool {
        self.split.read(cx).detail_alone()
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.load_list(cx);
        self.load_materials(cx);
    }

    fn load_list(&mut self, cx: &mut Context<'_, Self>) {
        let request = backend(cx).suppliers();
        self._loads[0] = load(
            self,
            |p| &mut p.list,
            request,
            |this, cx| {
                if let (Some(search), Some(rows)) = (&this.search, this.list.data()) {
                    let rows = rows.clone();
                    search.update(cx, |s, cx| s.set_rows(rows, cx));
                }
            },
            cx,
        );
    }

    fn load_materials(&mut self, cx: &mut Context<'_, Self>) {
        let request = backend(cx).materials();
        self._loads[1] = load(self, |p| &mut p.materials, request, |_, _| {}, cx);
    }

    fn search_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<SearchBar<Supplier>> {
        if let Some(search) = &self.search {
            return search.clone();
        }
        let rows = self.list.data().cloned();
        let search = cx.new(|cx| {
            let mut bar = SearchBar::new("suppliers-search", facets(), Vec::new(), window, cx);
            match rows {
                Some(rows) => bar.set_rows(rows, cx),
                None => bar.set_loading(true, cx),
            }
            bar
        });
        self._subscriptions
            .push(cx.subscribe(&search, |_, _, _: &SearchEvent, cx| cx.notify()));
        self.search = Some(search.clone());
        search
    }

    /// A supplier's row: who they are, and what they supply where that loaded.
    fn row(&self, supplier: &Supplier, f: &Format, cx: &mut Context<'_, Self>) -> ListRow {
        let muted = tokens(cx).color.role.muted;
        let row = ListRow::new(("supplier", supplier.id as usize), supplier.name.clone())
            .leading(icon(Icon::Company).color(muted))
            .detail(supplier.town.clone());
        let supplied = |row: ListRow, materials: &[MaterialRow]| {
            let mine = materials
                .iter()
                .filter(|m| m.material.supplier == supplier.id);
            let low = mine.clone().filter(|m| m.material.below_reorder()).count();
            let row = row.value(f.plural(mine.count(), "material", "materials"));
            if low > 0 {
                let mut low = f.count(low);
                low.text = format!("{} low", low.text);
                low.tone = Tone::Warn;
                row.sub_value(low)
            } else {
                row
            }
        };
        match self.materials.load() {
            Load::Ready(data) | Load::Refreshing(data) => supplied(row, data),
            Load::RefreshFailed(data, problem, since) => {
                supplied(row, data).refresh_failed(problem, *since)
            }
            Load::Failed(problem) => {
                let page = cx.entity().downgrade();
                row.failed(problem, move |_, _, cx| {
                    page.update(cx, |this, cx| this.load_materials(cx)).ok();
                })
            }
            Load::Loading => row,
        }
    }

    fn list_pane(
        &mut self,
        search: &Entity<SearchBar<Supplier>>,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let f = Format::of(cx);
        let (suppliers, narrowed, all): (Vec<Supplier>, bool, usize) = {
            let s = search.read(cx);
            (s.matching_rows(), s.state().is_narrowed(), s.rows().len())
        };
        let body: AnyElement = if suppliers.is_empty() && narrowed {
            let search = search.clone();
            EmptyState::no_matches("suppliers-none", "No suppliers match")
                .body(format!(
                    "Clear the search to see all {}.",
                    f.plural(all, "supplier", "suppliers").text
                ))
                .on_clear(move |_, window, cx| search.update(cx, |s, cx| s.clear(window, cx)))
                .into_any_element()
        } else if suppliers.is_empty() {
            EmptyState::nothing_yet("suppliers-none", "No suppliers yet")
                .icon(Icon::Company)
                .body("Suppliers show up here with the materials they deliver.")
                .into_any_element()
        } else {
            let selected = self
                .open
                .and_then(|id| suppliers.iter().position(|s| s.id == id));
            let ids: Vec<SupplierId> = suppliers.iter().map(|s| s.id).collect();
            let rows: Vec<ListRow> = suppliers.iter().map(|s| self.row(s, &f, cx)).collect();
            let (select, enter) = (ids.clone(), ids);
            RowList::new("suppliers-list", rows)
                .label("Suppliers")
                .selected(selected)
                .on_select(move |row, _, cx| {
                    if let Some(&id) = select.get(*row) {
                        navigate(Route::Suppliers(Some(id)), cx);
                    }
                })
                .on_open(move |row, _, cx| {
                    if let Some(&id) = enter.get(*row) {
                        navigate(Route::Suppliers(Some(id)), cx);
                    }
                })
                .into_any_element()
        };
        let list = self
            .list
            .view("suppliers")
            .skeleton(|| skeleton_list(12, true, true))
            .data(move |_| body)
            .render(cx);
        scroll_area("suppliers-scroll")
            .p(space::S4)
            .child(list)
            .into_any_element()
    }

    fn detail_pane(&self, id: SupplierId, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let close = Button::icon_only("supplier-close", icon(Icon::Close))
            .on_click(|_, _, cx| navigate(Route::Suppliers(None), cx))
            .into_any_element();
        let supplier = self
            .list
            .data()
            .and_then(|rows| rows.iter().find(|s| s.id == id))
            .cloned();
        let name = supplier
            .as_ref()
            .map_or_else(|| format!("Supplier {id}"), |s| s.name.clone());
        let about = match &supplier {
            None => skeleton_facts(3).into_any_element(),
            Some(s) => facts(
                [
                    Fact::new("Contact", s.contact.clone()),
                    Fact::new("Email", s.email.clone()),
                    Fact::new(
                        "Lead time",
                        f.plural(s.lead_time_days, "working day", "working days"),
                    ),
                ],
                cx,
            )
            .into_any_element(),
        };
        let mut supplied: Vec<MaterialRow> = self
            .materials
            .data()
            .map(|all| {
                all.iter()
                    .filter(|m| m.material.supplier == id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        supplied.sort_by_key(|m| (!m.material.below_reorder(), m.material.name.clone()));
        let low = supplied
            .iter()
            .filter(|m| m.material.below_reorder())
            .count();
        let last = supplied.iter().map(|m| m.material.last_delivery).max();
        let page = cx.entity().downgrade();
        let materials = self
            .materials
            .view("supplied")
            .header(
                "Materials",
                self.materials
                    .data()
                    .map(|_| f.count(supplied.len()).text.into()),
            )
            .skeleton(|| skeleton_list(4, true, false))
            .on_retry(move |_, _, cx| {
                page.update(cx, |this, cx| this.load_materials(cx)).ok();
            })
            .on_settings(open_settings)
            .data(|_| {
                div()
                    .flex()
                    .flex_col()
                    .child(DataRow::new("Below reorder level", f.count(low)))
                    .child(DataRow::new(
                        "Last delivery",
                        last.map_or_else(
                            || f.missing(&Missing::NoneYet).text,
                            |at| f.age(&local(&at)).text.text,
                        ),
                    ))
                    .child(
                        RowList::new(
                            "supplied-list",
                            supplied
                                .iter()
                                .map(|m| {
                                    let m = &m.material;
                                    let mut stock = m.unit.quantity(&f, m.stock);
                                    if m.below_reorder() {
                                        stock.tone = Tone::Warn;
                                    }
                                    ListRow::new(("supplied", m.id as usize), m.name.clone())
                                        .detail(m.category.name())
                                        .value(stock)
                                        .sub_value(format!(
                                            "reorder at {}",
                                            m.unit.quantity(&f, m.reorder_level)
                                        ))
                                        .chevron(true)
                                })
                                .collect(),
                        )
                        .label("Materials")
                        .on_open({
                            let ids: Vec<u32> = supplied.iter().map(|m| m.material.id).collect();
                            move |row: &usize, _, cx| {
                                if let Some(&id) = ids.get(*row) {
                                    open_material(id, cx);
                                }
                            }
                        }),
                    )
            })
            .render(cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(detail_header(name, Some(close), cx))
            .child(
                scroll_area("supplier-detail").child(
                    div()
                        .p(tokens(cx).metrics.padding)
                        .flex()
                        .flex_col()
                        .gap(space::S16)
                        .child(about)
                        .child(materials),
                ),
            )
            .into_any_element()
    }
}

impl Render for SuppliersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let search = self.search_bar(window, cx);
        if let Shown::Failed(problem) = self.list.shown(cx) {
            let page = cx.entity().downgrade();
            return div()
                .size_full()
                .child(
                    FailedPage::new("suppliers-failed", "Suppliers", problem.clone())
                        .on_retry(move |_, _, cx| {
                            page.update(cx, |this, cx| this.load(cx)).ok();
                        })
                        .on_settings(open_settings),
                )
                .into_any_element();
        }
        let t = tokens(cx);
        let header = bar(cx).child(div().type_heading().child("Suppliers"));
        let list = self.list_pane(&search, cx);
        let detail = self.open.map(|id| self.detail_pane(id, cx));
        let page = div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(
                div()
                    .px(t.metrics.padding)
                    .py(space::S8)
                    .border_b_1()
                    .border_color(t.color.role.divider)
                    .child(search.clone()),
            )
            .child(
                div().flex_1().min_h_0().child(
                    ListDetail::new("suppliers-split", &self.split, list)
                        .detail(detail)
                        .empty(div().p(t.metrics.padding).child(empty_state(
                            "No supplier open",
                            "Pick a supplier to see what they deliver here.",
                            cx,
                        ))),
                ),
            );
        SearchBar::scope(&search, page).into_any_element()
    }
}
