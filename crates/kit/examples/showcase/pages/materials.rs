//! Materials: a table of every material with its stock (counted stock is entered in
//! its cell), their totals, and the materials on a shelf per category under each
//! category's stock value. The stock says how old its count is once past an hour.

use std::time::Duration;

use veelume_kit::format::{Better, Format, Formatted};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, AsyncWindowContext, Context, Entity, Subscription, Task, WeakEntity, Window,
    div, px,
};
use veelume_kit::parts::{
    Column, Fact, FailedPage, FigureTile, Icon, IconSize, LoadState, Segmented, SegmentedOption,
    Shelf, Shown, SortKey, Table, TableEvent, Tile, Tone, Total, TypeScale as _, ViewState,
    WidgetCard, WidgetContent, Width, badge, bar, card, facts, icon, parse_number, scroll_area,
    skeleton_facts, status_text,
};
use veelume_kit::{radius, space, tokens};

use super::{load, money, open_settings};
use crate::app::{OpenMaterial, navigate};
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

/// Past this, the stock says how old its count is.
const STALE_AFTER: Duration = Duration::from_secs(60 * 60);

pub struct MaterialsPage {
    view: MaterialsView,
    state: LoadState<Vec<MaterialRow>>,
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
            state: LoadState::new(),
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
        if self.state.data().is_none() {
            self.table
                .update(cx, |t, cx| t.set_loading(Some(LOADING_ROWS), cx));
        }
        let request = backend(cx).materials();
        self._load = load(
            self,
            |p| &mut p.state,
            request,
            |this, cx| {
                let Some(rows) = this.state.data().cloned() else {
                    return;
                };
                // The stock is as old as its oldest count.
                if let Some(counted) = rows.iter().map(|r| r.material.counted).min() {
                    this.state.set_as_of(counted);
                }
                this.table.update(cx, |t, cx| {
                    t.set_rows(rows, cx);
                    t.set_loading(None, cx);
                });
            },
            cx,
        );
    }

    /// Select the material the app asked to open, once the table has it.
    fn select_asked(&mut self, cx: &mut Context<'_, Self>) {
        let Some(id) = cx.try_global::<OpenMaterial>().and_then(|o| o.0) else {
            return;
        };
        if self.state.data().is_none() {
            return;
        }
        cx.set_global(OpenMaterial(None));
        self.table.update(cx, |t, cx| {
            let at = t.rows().iter().position(|r| r.material.id == id);
            t.select(at, cx);
        });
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
            .data()
            .and_then(|rows| rows.iter().find(|r| r.material.id == id))
            .map_or(stock, |r| r.material.stock);
        self.message = None;
        let request = backend(cx).set_stock(id, stock);
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let result = request.await;
                this.update_in(cx, |this, window, cx| match result {
                    Ok(material) => {
                        this.message =
                            Some((Tone::Good, format!("Stock of {} saved.", material.name)));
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
                })
                .ok();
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
                    .data()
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

    /// Each category's stock value over the last twelve weeks, with its change.
    fn category_values(&self, cx: &App) -> AnyElement {
        let f = Format::of(cx);
        let gap = tokens(cx).metrics.gap;
        let cards = Category::ALL.into_iter().enumerate().map(|(i, category)| {
            let tile: AnyElement = match self.state.data() {
                None => FigureTile::skeleton().into_any_element(),
                Some(rows) => {
                    let items: Vec<&MaterialRow> = rows
                        .iter()
                        .filter(|r| r.material.category == category)
                        .collect();
                    let weeks = items
                        .iter()
                        .map(|r| r.material.history.len())
                        .max()
                        .unwrap_or(0);
                    let values: Vec<i64> = (0..weeks)
                        .map(|week| {
                            items
                                .iter()
                                .map(|r| {
                                    let m = &r.material;
                                    let at = week + m.history.len() - weeks;
                                    i64::from(m.history.get(at).copied().unwrap_or(0))
                                        * m.unit_price
                                })
                                .sum()
                        })
                        .collect();
                    let now: i64 = items.iter().map(|r| r.material.stock_value()).sum();
                    let first = values.first().copied().unwrap_or(now);
                    let change = if first == 0 {
                        0.
                    } else {
                        (now - first) as f64 / first as f64
                    };
                    FigureTile::new(money(&f, now), "Stock value")
                        .change(
                            f.change(change, 0, Better::Up),
                            Some("from 12 weeks ago".into()),
                        )
                        .sparkline(values.iter().map(|&v| v as f64).collect())
                        .into_any_element()
                }
            };
            div()
                .flex_1()
                .min_w(px(200.))
                .flex()
                .flex_col()
                .child(WidgetCard::new(
                    ("category-value", i),
                    category.name(),
                    WidgetContent::new(tile),
                ))
        });
        div()
            .flex()
            .flex_wrap()
            .gap(gap)
            .children(cards)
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
                let Some(rows) = self.state.data() else {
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
            .children(shelves)
            .into_any_element()
    }
}

impl Render for MaterialsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.select_asked(cx);
        if let Shown::Failed(problem) = self.state.shown(cx) {
            let page = cx.entity().downgrade();
            return div()
                .size_full()
                .child(
                    FailedPage::new("materials-failed", "Materials", problem.clone())
                        .on_retry(move |_, _, cx| {
                            page.update(cx, |this, cx| this.load(cx)).ok();
                        })
                        .on_settings(open_settings),
                )
                .into_any_element();
        }
        let t = tokens(cx);
        let f = Format::of(cx);
        let header = self.header(cx);
        let message = self
            .message
            .as_ref()
            .map(|(tone, text)| status_text(*tone, text.clone(), cx));
        let totals = match self.state.data() {
            Some(rows) => Self::totals(rows, cx),
            None => card(cx).child(skeleton_facts(4)).into_any_element(),
        };
        let page = cx.entity().downgrade();
        let body: AnyElement = match self.view {
            MaterialsView::Table => {
                // The header (with the count's age) over the table, which fills the
                // rest: a load view's header part and its content part.
                let header = self
                    .state
                    .view("stock")
                    .header(
                        "Stock",
                        self.state
                            .data()
                            .map(|rows| f.count(rows.len()).text.into()),
                    )
                    .stale_after(STALE_AFTER)
                    .skeleton(div)
                    .on_retry(move |_, _, cx| {
                        page.update(cx, |this, cx| this.load(cx)).ok();
                    })
                    .render(cx);
                let (skeleton, data) = (self.table.clone(), self.table.clone());
                let table = self
                    .state
                    .view("stock-table")
                    .skeleton(move || div().size_full().child(skeleton))
                    .data(move |_| div().size_full().child(data))
                    .render(cx);
                let stock = div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .child(header)
                    .child(div().flex_1().min_h_0().child(table));
                div()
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
                            .child(stock),
                    )
                    .into_any_element()
            }
            MaterialsView::Tiles => scroll_area("materials-shelves")
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(t.metrics.gap)
                        .p(t.metrics.padding)
                        .children(message)
                        .child(totals)
                        .child(self.category_values(cx))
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
            .into_any_element()
    }
}
