//! Materials: a table of every material with its stock (counted stock is entered in
//! its cell), their totals, and the materials on a shelf per category under each
//! category's stock value. The page's header says how old the count is once past an
//! hour. One surface: the totals are a strip of facts over the table, not a card.

use std::time::Duration;

use veelume_kit::format::{Better, Format, Formatted};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, AsyncWindowContext, Context, Entity, Subscription, Task, WeakEntity, Window,
    div, px,
};
use veelume_kit::l10n::{self, Texts};
use veelume_kit::parts::{
    Column, Fact, FailedPage, FigureTile, Icon, IconSize, LoadState, Segmented, SegmentedOption,
    Shelf, Shown, SortKey, Table, TableEvent, Tile, Tone, Total, TypeScale as _, ViewState,
    WidgetCard, WidgetContent, Width, badge, bar, facts, icon, parse_number, scroll_area,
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

fn columns(t: Texts) -> Vec<Column<MaterialRow>> {
    let (whole, number) = (
        tr!(t, "materials-stock-whole"),
        tr!(t, "materials-stock-number"),
    );
    vec![
        Column::text("name", tr!(t, "noun-material-title"), |r: &MaterialRow| {
            Some(r.material.name.clone().into())
        })
        .width(Width::fr_min(2., 168.))
        .priority(100),
        Column::text(
            "supplier",
            tr!(t, "noun-supplier-title"),
            |r: &MaterialRow| Some(r.supplier.clone().into()),
        )
        .width(Width::fr_min(1., 120.))
        .priority(20),
        Column::number(
            "price",
            tr!(t, "materials-unit-price"),
            |r: &MaterialRow| Some(r.material.unit_price as f64),
            |v, f| money(f, v.round() as i64),
        )
        .priority(40),
        Column::number(
            "stock",
            tr!(t, "materials-stock"),
            |r: &MaterialRow| Some(f64::from(r.material.stock)),
            |v, f| f.count(v.round() as i64),
        )
        .text_by(|r: &MaterialRow, f| Some(r.material.unit.quantity(f, r.material.stock)))
        .tone(stock_tone)
        .note(tr!(t, "materials-stock-note"))
        .editable(
            |r: &MaterialRow, _| r.material.stock.to_string(),
            move |text, f| match parse_number(text, f) {
                Some(v) if v >= 0. && v.fract() == 0. && v <= f64::from(u32::MAX) => Ok(v as u32),
                Some(_) => Err(whole.clone().into()),
                None => Err(number.clone().into()),
            },
            |r: &mut MaterialRow, stock| r.material.stock = stock,
        )
        .priority(90),
        Column::number(
            "reorder",
            tr!(t, "materials-reorder"),
            |r: &MaterialRow| Some(pressure(r)),
            |v, f| f.decimal(v, 2),
        )
        .text_by(|r: &MaterialRow, f| Some(r.material.unit.quantity(f, r.material.reorder_level)))
        .heat()
        .note(tr!(t, "materials-reorder-note"))
        .priority(50),
        Column::number(
            "value",
            tr!(t, "materials-value"),
            |r: &MaterialRow| Some(r.material.stock_value() as f64),
            |v, f| money(f, v.round() as i64),
        )
        .bar(None)
        .total(Total::Sum)
        .width(Width::fr_min(1., 112.))
        .note(tr!(t, "materials-value-note"))
        .priority(70),
        Column::sparkline("trend", tr!(t, "materials-trend"), |r: &MaterialRow| {
            r.material.history.iter().map(|&v| f64::from(v)).collect()
        })
        .note(tr!(t, "materials-trend-note"))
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
        let t = Texts::of(cx);
        let table = cx.new(|cx| {
            let mut table = Table::new("materials", columns(t), Vec::new(), cx)
                .view_state(ViewState {
                    sort: vec![SortKey::descending("reorder")],
                    ..ViewState::default()
                })
                .group_by(move |r: &MaterialRow| r.material.category.name(t).into())
                .totals(true)
                .label(tr!(t, "nav-materials"));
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
            // The columns, groups and name in the new words; the message is dropped.
            l10n::observe(cx, |this: &mut Self, cx| {
                let t = Texts::of(cx);
                this.message = None;
                this.table.update(cx, |table, cx| {
                    table.set_columns(columns(t), cx);
                    table.set_group_by(
                        move |r: &MaterialRow| r.material.category.name(t).into(),
                        cx,
                    );
                    table.set_label(tr!(t, "nav-materials"), cx);
                });
            }),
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
                        let text = tr!(cx, "materials-stock-saved", name = material.name.as_str());
                        this.message = Some((Tone::Good, text));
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
                                error.message(Texts::of(cx)),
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

    /// The page's header: its name and count, what the count's state says (its age,
    /// refreshing, a failed refresh), then the view switch.
    fn header(&self, status: Option<AnyElement>, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        bar(cx)
            .child(
                div()
                    .flex_none()
                    .type_heading()
                    .child(tr!(cx, "nav-materials")),
            )
            .children(
                self.state
                    .data()
                    .map(|rows| badge(f.count(rows.len()).text, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .children(status),
            )
            .child(
                Segmented::new(
                    "materials-view",
                    vec![
                        SegmentedOption::new(MaterialsView::Table, tr!(cx, "materials-stock")),
                        SegmentedOption::new(MaterialsView::Tiles, tr!(cx, "materials-shelves")),
                    ],
                    self.view,
                )
                .on_change(|view: &MaterialsView, _, cx| navigate(Route::Materials(*view), cx)),
            )
            .into_any_element()
    }

    /// The totals as facts, straight on the page.
    fn totals(rows: &[MaterialRow], cx: &App) -> AnyElement {
        let f = Format::of(cx);
        let t = f.texts();
        let value: i64 = rows.iter().map(|r| r.material.stock_value()).sum();
        let below = rows.iter().filter(|r| r.material.below_reorder()).count();
        let mut below = f.count(below);
        if below.text != f.count(0).text {
            below.tone = Tone::Warn;
        }
        facts(
            [
                Fact::new(tr!(t, "materials-stock-value"), money(&f, value)),
                Fact::new(tr!(t, "suppliers-below-reorder"), below),
                Fact::new(tr!(t, "materials-categories"), f.count(Category::ALL.len())),
            ],
            cx,
        )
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
                    FigureTile::new(money(&f, now), tr!(f, "materials-stock-value"))
                        .change(
                            f.change(change, 0, Better::Up),
                            Some(tr!(f, "materials-from-12-weeks").into()),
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
                    category.name(f.texts()),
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
                let shelf = Shelf::new(("shelf", i), category.name(f.texts()))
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
                    FailedPage::new(
                        "materials-failed",
                        tr!(cx, "nav-materials"),
                        problem.clone(),
                    )
                    .on_retry(move |_, _, cx| {
                        page.update(cx, |this, cx| this.load(cx)).ok();
                    })
                    .on_settings(open_settings),
                )
                .into_any_element();
        }
        let t = tokens(cx);
        let message = self
            .message
            .as_ref()
            .map(|(tone, text)| status_text(*tone, text.clone(), cx));
        let totals = match self.state.data() {
            Some(rows) => Self::totals(rows, cx),
            None => skeleton_facts(3).into_any_element(),
        };
        let page = cx.entity().downgrade();
        // What the count's state says goes in the page's header; the table fills the
        // rest of the page.
        let (skeleton, data) = (self.table.clone(), self.table.clone());
        let parts = self
            .state
            .view("stock")
            .fill()
            .stale_after(STALE_AFTER)
            .on_retry(move |_, _, cx| {
                page.update(cx, |this, cx| this.load(cx)).ok();
            })
            .skeleton(move || div().size_full().child(skeleton))
            .data(move |_| div().size_full().child(data))
            .render_parts(cx);
        let header = self.header(parts.status, cx);
        let body: AnyElement = match self.view {
            MaterialsView::Table => div()
                .flex()
                .flex_col()
                .size_full()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(space::S8)
                        .px(t.metrics.padding)
                        .py(space::S12)
                        .border_b_1()
                        .border_color(t.color.role.divider)
                        .child(totals)
                        .children(message),
                )
                .child(div().flex_1().min_h_0().child(parts.body))
                .into_any_element(),
            MaterialsView::Tiles => scroll_area("materials-shelves")
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(t.metrics.gap)
                        .p(t.metrics.padding)
                        .child(totals)
                        .children(message)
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
