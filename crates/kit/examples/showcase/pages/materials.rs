//! Materials: a table of every material with its stock (counted stock is entered in
//! its cell), their totals, and the materials on a shelf per category.

use veelume_kit::format::{Format, Formatted};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, App, Context, Entity, Subscription, Task, Window, div, px};
use veelume_kit::parts::{
    Column, Fact, Icon, IconSize, Segmented, SegmentedOption, Shelf, SortKey, Table, TableEvent,
    Tile, Tone, Total, TypeScale as _, ViewState, Width, badge, bar, card, facts, icon,
    parse_number, scroll_area, skeleton_facts, status_text,
};
use veelume_kit::{radius, space, tokens};

use super::{Load, failure, fetch, fetch_in, money, pending};
use crate::app::navigate;
use crate::backend::{MaterialRow, Revision, backend, changed};
use crate::model::{Category, MaterialId};
use crate::route::{MaterialsView, Route};

/// Skeleton rows while the materials load.
const LOADING_ROWS: usize = 12;

/// How hard a material presses for reordering: its reorder level against its stock
/// (1 at the level, more below it).
fn pressure(row: &MaterialRow) -> f64 {
    let m = &row.material;
    f64::from(m.reorder_level) / f64::from(m.stock.max(1))
}

fn stock_tone(row: &MaterialRow) -> Tone {
    match &row.material {
        m if m.stock == 0 => Tone::Bad,
        m if m.below_reorder() => Tone::Warn,
        _ => Tone::Normal,
    }
}

fn columns() -> Vec<Column<MaterialRow>> {
    vec![
        Column::text("name", "Material", |r: &MaterialRow| {
            Some(r.material.name.clone().into())
        })
        .width(Width::fr_min(2., 168.))
        .priority(100),
        Column::text("supplier", "Supplier", |r: &MaterialRow| {
            Some(r.supplier.clone().into())
        })
        .width(Width::fr_min(1., 120.))
        .priority(20),
        Column::number(
            "price",
            "Unit price",
            |r: &MaterialRow| Some(r.material.unit_price as f64),
            |v, f| money(f, v.round() as i64),
        )
        .priority(40),
        Column::number(
            "stock",
            "Stock",
            |r: &MaterialRow| Some(f64::from(r.material.stock)),
            |v, f| f.count(v.round() as i64),
        )
        .text_by(|r: &MaterialRow, f| Some(r.material.unit.quantity(f, r.material.stock)))
        .tone(stock_tone)
        .note(
            "What is on the shelves, as last counted. Amber below the reorder level, red \
             when none is left. Double click or press Enter to enter a count.",
        )
        .editable(
            |r: &MaterialRow, _| r.material.stock.to_string(),
            |text, f| match parse_number(text, f) {
                Some(v) if v >= 0. && v.fract() == 0. && v <= f64::from(u32::MAX) => Ok(v as u32),
                Some(_) => Err("Enter the stock as a whole number, 0 or more.".into()),
                None => Err("Enter the stock as a number, like 12.".into()),
            },
            |r: &mut MaterialRow, stock| r.material.stock = stock,
        )
        .priority(90),
        Column::number(
            "reorder",
            "Reorder at",
            |r: &MaterialRow| Some(pressure(r)),
            |v, f| f.decimal(v, 2),
        )
        .text_by(|r: &MaterialRow, f| Some(r.material.unit.quantity(f, r.material.reorder_level)))
        .heat()
        .note(
            "The stock at which to order more. The warmer the cell, the closer the stock \
             is to it; it sorts by that closeness.",
        )
        .priority(50),
        Column::number(
            "value",
            "Value",
            |r: &MaterialRow| Some(r.material.stock_value() as f64),
            |v, f| money(f, v.round() as i64),
        )
        .bar(None)
        .total(Total::Sum)
        .width(Width::fr_min(1., 112.))
        .note("Stock times unit price.")
        .priority(70),
        Column::sparkline("trend", "Last 12 weeks", |r: &MaterialRow| {
            r.material.history.iter().map(|&v| f64::from(v)).collect()
        })
        .note("Stock at the end of each of the last twelve weeks, oldest first.")
        .priority(30),
    ]
}

pub struct MaterialsPage {
    view: MaterialsView,
    state: Load<Vec<MaterialRow>>,
    table: Entity<Table<MaterialRow>>,
    message: Option<(Tone, String)>,
    _load: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl MaterialsPage {
    pub fn new(view: MaterialsView, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let table = cx.new(|cx| {
            let mut table = Table::new("materials", columns(), Vec::new(), cx)
                .view_state(ViewState {
                    sort: vec![SortKey::descending("reorder")],
                    ..ViewState::default()
                })
                .group_by(|r: &MaterialRow| r.material.category.name().into())
                .totals(true)
                .label("Materials");
            table.set_loading(Some(LOADING_ROWS), cx);
            table
        });
        let subscriptions = vec![
            cx.subscribe_in(&table, window, |this, _, event: &TableEvent, window, cx| {
                if let TableEvent::Edited { row, column } = event
                    && column.as_ref() == "stock"
                {
                    this.save_stock(*row, window, cx);
                }
            }),
            cx.observe_global::<Revision>(|this, cx| this.load(cx)),
        ];
        let mut page = Self {
            view,
            state: Load::Loading,
            table,
            message: None,
            _load: Task::ready(()),
            _subscriptions: subscriptions,
        };
        page.load(cx);
        page
    }

    #[cfg(test)]
    pub fn table(&self) -> Entity<Table<MaterialRow>> {
        self.table.clone()
    }

    #[cfg(test)]
    pub fn message(&self) -> Option<&(Tone, String)> {
        self.message.as_ref()
    }

    pub fn show(&mut self, view: MaterialsView, cx: &mut Context<'_, Self>) {
        self.view = view;
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.state.reload();
        if matches!(self.state, Load::Loading) {
            self.table
                .update(cx, |t, cx| t.set_loading(Some(LOADING_ROWS), cx));
        }
        self._load = fetch(cx, backend(cx).materials(), |this, result, cx| {
            this.state = result.into();
            let rows = this.state.ready().cloned().unwrap_or_default();
            this.table.update(cx, |t, cx| {
                t.set_rows(rows, cx);
                t.set_loading(None, cx);
            });
        });
        cx.notify();
    }

    /// A count was entered in the table: store it, or put the cell back with the
    /// backend's refusal under it.
    fn save_stock(&mut self, row: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(edited) = self.table.read(cx).rows().get(row).cloned() else {
            return;
        };
        let id: MaterialId = edited.material.id;
        let stock = edited.material.stock;
        let before = self
            .state
            .ready()
            .and_then(|rows| rows.iter().find(|r| r.material.id == id))
            .map_or(stock, |r| r.material.stock);
        self.message = None;
        fetch_in(
            window,
            cx,
            backend(cx).set_stock(id, stock),
            move |this, result, window, cx| match result {
                Ok(material) => {
                    this.message = Some((Tone::Good, format!("Stock of {} saved.", material.name)));
                    changed(cx);
                }
                Err(error) => this.table.update(cx, |t, cx| {
                    t.update_rows(
                        |rows| {
                            if let Some(r) = rows.iter_mut().find(|r| r.material.id == id) {
                                r.material.stock = before;
                            }
                        },
                        cx,
                    );
                    let at = t.rows().iter().position(|r| r.material.id == id);
                    if let Some(at) = at {
                        t.reject_edit(
                            at,
                            "stock",
                            &stock.to_string(),
                            error.to_string(),
                            window,
                            cx,
                        );
                    }
                }),
            },
        )
        .detach();
        cx.notify();
    }

    /// Open the table on a material (a tile was picked).
    fn open_in_table(&mut self, id: MaterialId, cx: &mut Context<'_, Self>) {
        self.table.update(cx, |t, cx| {
            let at = t.rows().iter().position(|r| r.material.id == id);
            t.select(at, cx);
        });
        navigate(Route::Materials(MaterialsView::Table), cx);
    }

    fn header(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        bar(cx)
            .child(div().type_heading().child("Materials"))
            .children(
                self.state
                    .ready()
                    .map(|rows| badge(f.count(rows.len()).text, cx)),
            )
            .child(div().flex_1())
            .child(
                Segmented::new(
                    "materials-view",
                    vec![
                        SegmentedOption::new(MaterialsView::Table, "Stock"),
                        SegmentedOption::new(MaterialsView::Tiles, "Shelves"),
                    ],
                    self.view,
                )
                .on_change(|view: &MaterialsView, _, cx| navigate(Route::Materials(*view), cx)),
            )
            .into_any_element()
    }

    fn totals(rows: &[MaterialRow], cx: &App) -> AnyElement {
        let f = Format::of(cx);
        let value: i64 = rows.iter().map(|r| r.material.stock_value()).sum();
        let below = rows.iter().filter(|r| r.material.below_reorder()).count();
        card(cx)
            .child(facts(
                [
                    Fact::new("Materials", f.count(rows.len())),
                    Fact::new("Stock value", money(&f, value)),
                    Fact::new("Below reorder level", f.count(below)),
                    Fact::new("Categories", f.count(Category::ALL.len())),
                ],
                cx,
            ))
            .into_any_element()
    }

    /// A material's picture: its glyph on a quiet ground.
    fn visual(row: &MaterialRow, cx: &App) -> AnyElement {
        let r = tokens(cx).color.role;
        div()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .rounded(radius::CONTROL)
            .bg(r.sunk)
            .child(
                icon(row.material.icon.unwrap_or(Icon::Stock))
                    .size(IconSize::Exact(px(32.)))
                    .color(r.muted),
            )
            .into_any_element()
    }

    fn shelves(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let shelves: Vec<Shelf> = Category::ALL
            .into_iter()
            .enumerate()
            .map(|(i, category)| {
                let shelf = Shelf::new(("shelf", i), category.name())
                    .on_show_all(|_, _, cx| navigate(Route::Materials(MaterialsView::Table), cx));
                let Some(rows) = self.state.ready() else {
                    return shelf.loading(6);
                };
                let items: Vec<&MaterialRow> = rows
                    .iter()
                    .filter(|r| r.material.category == category)
                    .collect();
                shelf
                    .count(f.count(items.len()).text)
                    .tiles(items.into_iter().map(|row| {
                        let id = row.material.id;
                        let mut stock: Formatted =
                            row.material.unit.quantity(&f, row.material.stock);
                        stock.tone = stock_tone(row);
                        Tile::new(("tile", id as usize), row.material.name.clone())
                            .visual(Self::visual(row, cx))
                            .fact(stock)
                            .on_click(cx.listener(move |this, _, _, cx| this.open_in_table(id, cx)))
                    }))
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(space::S16)
            .children(pending(
                "Dashboard widget: each category's stock value over twelve weeks, beside \
                 its shelf",
                cx,
            ))
            .children(shelves)
            .into_any_element()
    }
}

impl Render for MaterialsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let header = self.header(cx);
        let message = self
            .message
            .as_ref()
            .map(|(tone, text)| status_text(*tone, text.clone(), cx));
        let totals = match &self.state {
            Load::Ready(rows) => Self::totals(rows, cx),
            _ => card(cx).child(skeleton_facts(4)).into_any_element(),
        };
        let body: AnyElement = match (&self.state, self.view) {
            (Load::Failed(error), _) => {
                let page = cx.entity().downgrade();
                div()
                    .p(t.metrics.padding)
                    .child(failure(
                        "materials",
                        error,
                        move |_, cx| {
                            page.update(cx, |this, cx| this.load(cx)).ok();
                        },
                        cx,
                    ))
                    .into_any_element()
            }
            (_, MaterialsView::Table) => div()
                .flex()
                .flex_col()
                .size_full()
                .gap(t.metrics.gap)
                .p(t.metrics.padding)
                .children(message)
                .child(totals)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .rounded(t.radius_surface)
                        .border_1()
                        .border_color(t.color.role.divider)
                        .bg(t.color.card)
                        .overflow_hidden()
                        .child(self.table.clone()),
                )
                .into_any_element(),
            (_, MaterialsView::Tiles) => scroll_area("materials-shelves")
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(t.metrics.gap)
                        .p(t.metrics.padding)
                        .children(message)
                        .child(totals)
                        .child(self.shelves(cx)),
                )
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
    }
}
