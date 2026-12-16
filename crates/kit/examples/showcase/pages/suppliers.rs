//! Suppliers: who delivers what, and the open supplier's materials beside the list,
//! those running low first.

use veelume_kit::format::{Format, Missing};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, Context, Entity, SharedString, Subscription, Task, Window, div, px,
};
use veelume_kit::parts::{
    Button, DataRow, Fact, Icon, ListDetail, ListDetailState, ListRow, Tone, TypeScale as _, badge,
    bar, detail_header, empty_state, facts, icon, scroll_area, section_header, skeleton_facts,
    skeleton_list,
};
use veelume_kit::{space, tokens};

use super::{Load, failure, fetch, local, pending};
use crate::app::navigate;
use crate::backend::{MaterialRow, Revision, SupplierRow, backend};
use crate::model::SupplierId;
use crate::route::{MaterialsView, Route};

pub struct SuppliersPage {
    open: Option<SupplierId>,
    state: Load<Vec<SupplierRow>>,
    /// Every material, for the open supplier's list.
    materials: Load<Vec<MaterialRow>>,
    split: Entity<ListDetailState>,
    _load: Task<()>,
    _materials: Task<()>,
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
            state: Load::Loading,
            materials: Load::Loading,
            split,
            _load: Task::ready(()),
            _materials: Task::ready(()),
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
        self.state
            .ready()
            .map(|rows| {
                rows.iter()
                    .map(|r| (r.supplier.id, r.supplier.name.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn name_of(&self, id: SupplierId) -> Option<String> {
        self.state.ready().and_then(|rows| {
            rows.iter()
                .find(|r| r.supplier.id == id)
                .map(|r| r.supplier.name.clone())
        })
    }

    /// The supplier shows alone (a narrow window): the title bar has Back.
    pub fn detail_alone(&self, cx: &App) -> bool {
        self.split.read(cx).detail_alone()
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.state.reload();
        self.materials.reload();
        self._load = fetch(cx, backend(cx).suppliers(), |this, result, _| {
            this.state = result.into();
        });
        self._materials = fetch(cx, backend(cx).materials(), |this, result, _| {
            this.materials = result.into();
        });
        cx.notify();
    }

    fn list_pane(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        match &self.state {
            Load::Loading => div()
                .p(space::S4)
                .child(skeleton_list(12, true, true))
                .into_any_element(),
            Load::Failed(error) => {
                let page = cx.entity().downgrade();
                div()
                    .p(space::S12)
                    .child(failure(
                        "suppliers",
                        error,
                        move |_, cx| {
                            page.update(cx, |this, cx| this.load(cx)).ok();
                        },
                        cx,
                    ))
                    .into_any_element()
            }
            Load::Ready(rows) => {
                let muted = tokens(cx).color.role.muted;
                scroll_area("suppliers-list")
                    .p(space::S4)
                    .children(rows.iter().map(|row| {
                        let id = row.supplier.id;
                        let item =
                            ListRow::new(("supplier", id as usize), row.supplier.name.clone())
                                .leading(icon(Icon::Company).color(muted))
                                .detail(row.supplier.town.clone())
                                .value(f.plural(row.materials, "material", "materials"))
                                .selected(self.open == Some(id))
                                .on_click(move |_, _, cx| navigate(Route::Suppliers(Some(id)), cx));
                        if row.below_reorder > 0 {
                            let mut low = f.count(row.below_reorder);
                            low.text = format!("{} low", low.text);
                            low.tone = Tone::Warn;
                            item.sub_value(low)
                        } else {
                            item
                        }
                    }))
                    .into_any_element()
            }
        }
    }

    fn detail_pane(&self, id: SupplierId, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let close = Button::icon_only("supplier-close", icon(Icon::Close))
            .on_click(|_, _, cx| navigate(Route::Suppliers(None), cx))
            .into_any_element();
        let row = self
            .state
            .ready()
            .and_then(|rows| rows.iter().find(|r| r.supplier.id == id));
        let name = row.map_or_else(|| format!("Supplier {id}"), |r| r.supplier.name.clone());
        let body: AnyElement = match row {
            None => div()
                .flex()
                .flex_col()
                .gap(space::S16)
                .child(skeleton_facts(3))
                .child(skeleton_list(4, true, false))
                .into_any_element(),
            Some(row) => {
                let s = &row.supplier;
                let mut supplied: Vec<&MaterialRow> = self
                    .materials
                    .ready()
                    .map(|all| all.iter().filter(|m| m.material.supplier == id).collect())
                    .unwrap_or_default();
                supplied.sort_by_key(|m| (!m.material.below_reorder(), m.material.name.clone()));
                let materials: AnyElement = match &self.materials {
                    Load::Ready(_) => div()
                        .flex()
                        .flex_col()
                        .children(supplied.iter().map(|m| {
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
                                .on_click(|_, _, cx| {
                                    navigate(Route::Materials(MaterialsView::Table), cx)
                                })
                        }))
                        .into_any_element(),
                    _ => skeleton_list(4, true, false).into_any_element(),
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(space::S16)
                    .child(facts(
                        [
                            Fact::new("Contact", s.contact.clone()),
                            Fact::new("Email", s.email.clone()),
                            Fact::new(
                                "Lead time",
                                f.plural(s.lead_time_days, "working day", "working days"),
                            ),
                        ],
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(DataRow::new(
                                "Below reorder level",
                                f.count(row.below_reorder),
                            ))
                            .child(DataRow::new(
                                "Last delivery",
                                row.last_delivery.map_or_else(
                                    || f.missing(&Missing::NoneYet).text,
                                    |at| f.age(&local(&at)).text.text,
                                ),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(space::S4)
                            .child(section_header(
                                "Materials",
                                Some(f.count(row.materials).text.into()),
                                cx,
                            ))
                            .child(materials),
                    )
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(detail_header(name, Some(close), cx))
            .child(
                scroll_area("supplier-detail")
                    .child(div().p(tokens(cx).metrics.padding).child(body)),
            )
            .into_any_element()
    }
}

impl Render for SuppliersPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let header = bar(cx)
            .child(div().type_heading().child("Suppliers"))
            .children(
                self.state
                    .ready()
                    .map(|rows| badge(f.count(rows.len()).text, cx)),
            );
        let list = self.list_pane(cx);
        let detail = self.open.map(|id| self.detail_pane(id, cx));
        let padding = tokens(cx).metrics.padding;
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .children(
                pending(
                    "Search and filter: a search field over name and town, with a filter \
                     for suppliers whose materials run low",
                    cx,
                )
                .map(|p| p.m(space::S8)),
            )
            .child(
                div().flex_1().min_h_0().child(
                    ListDetail::new("suppliers-split", &self.split, list)
                        .detail(detail)
                        .empty(div().p(padding).child(empty_state(
                            "No supplier open",
                            "Pick a supplier to see what they deliver here.",
                            cx,
                        ))),
                ),
            )
    }
}
