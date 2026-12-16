//! The data ladder on a workshop's materials: a list, aligned rows, a table (sorted,
//! grouped, totals, a column chooser, an editable reorder level), a table that
//! scrolls sideways with its first column pinned, tiles on shelves, inline visuals,
//! and the skeleton of each.

use std::rc::Rc;

use chrono::{DateTime, Duration, Utc};
use veelume_kit::format::{Currency, Format, Formatted, Missing};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, App, Context, Entity, Subscription, Window, div, px};
use veelume_kit::parts::{
    AlignedRows, Column, Fact, Icon, ListRow, Segment, Shelf, SortKey, Table, TableEvent, Tile,
    Total, TypeScale as _, ViewState, Width, card, facts, heat, icon, page, page_heading,
    parse_number, scroll_area, skeleton_list, sparkline, stacked_bar, toned_badge, value_bar,
};
use veelume_kit::{Tone, space, t, tokens};

use crate::Words;

/// One material on the workshop's shelves.
#[derive(Clone, Debug)]
struct Material {
    name: &'static str,
    category: &'static str,
    supplier: &'static str,
    stock: f64,
    unit: &'static str,
    /// Whole units; `None` when nobody set one.
    reorder: Option<f64>,
    /// Euro cents per unit.
    price: i64,
    /// Days since the last delivery; `None` before the first.
    delivered_days_ago: Option<i64>,
    /// Stock at the end of each of the last eight weeks.
    trend: [f64; 8],
}

impl Material {
    fn value(&self) -> f64 {
        self.stock * self.price as f64
    }

    fn delivered(&self) -> Option<DateTime<Utc>> {
        self.delivered_days_ago
            .map(|days| Utc::now() - Duration::days(days) - Duration::hours(3))
    }

    fn stock_tone(&self) -> Tone {
        match self.reorder {
            _ if self.stock <= 0. => Tone::Bad,
            Some(level) if self.stock < level => Tone::Warn,
            _ => Tone::Normal,
        }
    }
}

/// One row of the data, positionally: the list below reads as a table.
#[allow(clippy::too_many_arguments)]
const fn m(
    name: &'static str,
    category: &'static str,
    supplier: &'static str,
    stock: f64,
    unit: &'static str,
    reorder: Option<f64>,
    price: i64,
    delivered_days_ago: Option<i64>,
    trend: [f64; 8],
) -> Material {
    Material {
        name,
        category,
        supplier,
        stock,
        unit,
        reorder,
        price,
        delivered_days_ago,
        trend,
    }
}

fn materials() -> Vec<Material> {
    vec![
        m(
            "Oak board 20 mm",
            "Timber",
            "Holz Becker",
            42.,
            "m",
            Some(30.),
            1890,
            Some(6),
            [60., 58., 55., 51., 50., 47., 44., 42.],
        ),
        m(
            "Beech dowel 8 mm",
            "Timber",
            "Holz Becker",
            380.,
            "pcs",
            Some(200.),
            12,
            Some(20),
            [500., 470., 460., 430., 420., 400., 390., 380.],
        ),
        m(
            "Birch plywood 12 mm",
            "Timber",
            "Platten Nord",
            9.,
            "sheets",
            Some(12.),
            3450,
            Some(41),
            [20., 18., 16., 15., 13., 12., 10., 9.],
        ),
        m(
            "Walnut veneer",
            "Timber",
            "Furnier Koch",
            14.5,
            "m\u{b2}",
            None,
            2200,
            None,
            [14.5, 14.5, 14.5, 14.5, 14.5, 14.5, 14.5, 14.5],
        ),
        m(
            "Steel angle 30 mm",
            "Metal",
            "Stahl Wagner",
            64.,
            "m",
            Some(40.),
            640,
            Some(2),
            [30., 28., 70., 68., 66., 66., 65., 64.],
        ),
        m(
            "Brass hinge",
            "Metal",
            "Beschlag Roth",
            0.,
            "pcs",
            Some(24.),
            395,
            Some(75),
            [40., 34., 30., 22., 15., 8., 2., 0.],
        ),
        m(
            "Aluminium sheet 2 mm",
            "Metal",
            "Stahl Wagner",
            6.,
            "sheets",
            Some(4.),
            5120,
            Some(13),
            [8., 8., 7., 7., 7., 6., 6., 6.],
        ),
        m(
            "Wood screw 4\u{d7}40",
            "Fasteners",
            "Beschlag Roth",
            2400.,
            "pcs",
            Some(1000.),
            3,
            Some(9),
            [3000., 2900., 2800., 2700., 2600., 2550., 2450., 2400.],
        ),
        m(
            "Threaded insert M6",
            "Fasteners",
            "Beschlag Roth",
            150.,
            "pcs",
            Some(200.),
            28,
            Some(33),
            [260., 240., 230., 210., 190., 170., 160., 150.],
        ),
        m(
            "Hardwax oil",
            "Finishes",
            "Farben Lange",
            7.5,
            "l",
            Some(5.),
            4290,
            Some(4),
            [3., 3., 2.5, 10., 9., 8.5, 8., 7.5],
        ),
        m(
            "Shellac flakes",
            "Finishes",
            "Farben Lange",
            1.2,
            "kg",
            Some(2.),
            3800,
            Some(120),
            [2.5, 2.4, 2.2, 2., 1.8, 1.6, 1.4, 1.2],
        ),
        m(
            "Sanding disc P120",
            "Abrasives",
            "Schleif Schulz",
            85.,
            "pcs",
            Some(100.),
            45,
            Some(17),
            [200., 180., 160., 140., 120., 110., 95., 85.],
        ),
        m(
            "Sanding disc P240",
            "Abrasives",
            "Schleif Schulz",
            240.,
            "pcs",
            Some(100.),
            52,
            Some(17),
            [300., 290., 280., 275., 265., 255., 250., 240.],
        ),
        m(
            "Steel wool 0000",
            "Abrasives",
            "Schleif Schulz",
            12.,
            "pads",
            None,
            160,
            Some(58),
            [12., 12., 12., 12., 12., 12., 12., 12.],
        ),
    ]
}

/// The materials' columns. Columns are not `Clone` (they hold closures), so each view
/// that shows them builds its own.
fn columns(cx: &App) -> Vec<Column<Material>> {
    let not_set = t!(cx, Words, "data-not-set");
    let (whole, number) = (
        t!(cx, Words, "data-enter-whole"),
        t!(cx, Words, "data-enter-number"),
    );
    let eur = Rc::new(Currency::EUR);
    let price = {
        let eur = eur.clone();
        move |v: f64, f: &Format| f.money(v.round() as i64, &eur)
    };
    let value = move |v: f64, f: &Format| f.money(v.round() as i64, &eur);
    vec![
        Column::text("name", t!(cx, Words, "data-material"), |r: &Material| {
            Some(r.name.into())
        })
        .width(Width::fr_min(2., 152.))
        .priority(100),
        Column::text(
            "category",
            t!(cx, Words, "data-category"),
            |r: &Material| Some(r.category.into()),
        )
        .width(Width::fr_min(1., 88.))
        .priority(20),
        Column::text(
            "supplier",
            t!(cx, Words, "data-supplier"),
            |r: &Material| Some(r.supplier.into()),
        )
        .width(Width::fr_min(1., 112.))
        .hidden(),
        Column::number(
            "stock",
            t!(cx, Words, "data-stock"),
            |r: &Material| Some(r.stock),
            |v, f| f.decimal(v, 1),
        )
        .text_by(|r: &Material, f| {
            let decimals = if r.stock.fract() == 0. { 0 } else { 1 };
            Some(f.amount(r.stock, decimals, r.unit))
        })
        .tone(Material::stock_tone)
        .note(t!(cx, Words, "data-stock-note"))
        .priority(90),
        Column::number(
            "reorder",
            t!(cx, Words, "data-reorder"),
            |r: &Material| r.reorder,
            |v, f| f.count(v.round() as i64),
        )
        .missing(Missing::Custom(not_set.into()))
        .note(t!(cx, Words, "data-reorder-note"))
        .editable(
            |r: &Material, f| {
                r.reorder
                    .map(|v| f.count(v.round() as i64).text)
                    .unwrap_or_default()
            },
            move |text, f| {
                if text.trim().is_empty() {
                    return Ok(None);
                }
                match parse_number(text, f) {
                    Some(v) if v >= 0. && v.fract() == 0. => Ok(Some(v)),
                    Some(_) => Err(whole.clone().into()),
                    None => Err(number.clone().into()),
                }
            },
            |r: &mut Material, v| r.reorder = v,
        )
        .priority(40),
        Column::number(
            "price",
            t!(cx, Words, "data-unit-price"),
            |r: &Material| Some(r.price as f64),
            price,
        )
        .heat()
        .total(Total::Average)
        .priority(50),
        Column::number(
            "value",
            t!(cx, Words, "data-value"),
            |r: &Material| Some(r.value()),
            value,
        )
        .bar(None)
        .width(Width::fr_min(1., 112.))
        .total(Total::Sum)
        .note(t!(cx, Words, "data-value-note"))
        .priority(70),
        Column::formatted(
            "delivered",
            t!(cx, Words, "data-last-delivery"),
            |r: &Material, f| r.delivered().map(|at| f.age(&at).text),
        )
        .sort_by(|r: &Material| match r.delivered_days_ago {
            Some(days) => veelume_kit::parts::SortValue::Number(-(days as f64)),
            None => veelume_kit::parts::SortValue::Missing,
        })
        .missing(Missing::NoneYet)
        .width(Width::Fit)
        .priority(30),
        Column::sparkline("trend", t!(cx, Words, "data-trend"), |r: &Material| {
            r.trend.to_vec()
        })
        .note(t!(cx, Words, "data-trend-note"))
        .priority(10),
    ]
}

/// The few columns the aligned rows show: name over category, stock, value, delivery.
fn aligned_columns(cx: &App) -> Rc<[Column<Material>]> {
    let all = columns(cx);
    let mut keep: Vec<Column<Material>> = all
        .into_iter()
        .filter(|c| matches!(c.key().as_ref(), "stock" | "value" | "delivered"))
        .collect();
    keep.insert(
        0,
        Column::text("name", t!(cx, Words, "data-material"), |r: &Material| {
            Some(r.name.into())
        })
        .detail(|r: &Material, _| Some(Formatted::from(r.category)))
        .width(Width::fr_min(1., 152.))
        .priority(100),
    );
    keep.into()
}

pub struct DataPage {
    table: Entity<Table<Material>>,
    wide: Entity<Table<Material>>,
    loading: Entity<Table<Material>>,
    aligned: Rc<[Column<Material>]>,
    list_selected: usize,
    aligned_selected: Option<usize>,
    _subscriptions: Vec<Subscription>,
}

impl DataPage {
    fn new(_window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let table = cx.new(|cx| {
            let mut table = Table::new("materials", columns(cx), materials(), cx)
                .view_state(ViewState {
                    sort: vec![SortKey::descending("value")],
                    ..ViewState::default()
                })
                .group_by(|r: &Material| r.category.into())
                .totals(true)
                .label(t!(cx, Words, "data-materials"));
            table.select(Some(1), cx);
            table
        });
        let wide = cx.new(|cx| {
            Table::new("materials-wide", columns(cx), materials(), cx)
                .scroll_x(true)
                .totals(true)
                .label(t!(cx, Words, "data-materials-all"))
        });
        let loading = cx.new(|cx| {
            let mut table = Table::new("materials-loading", columns(cx), Vec::new(), cx);
            table.set_loading(Some(4), cx);
            table
        });
        let subscription = cx.subscribe(&table, |_, _, event: &TableEvent, cx| {
            if matches!(event, TableEvent::Selected(_) | TableEvent::Edited { .. }) {
                cx.notify();
            }
        });
        Self {
            table,
            wide,
            loading,
            aligned: aligned_columns(cx),
            list_selected: 0,
            aligned_selected: Some(1),
            _subscriptions: vec![subscription],
        }
    }

    fn section(title: String, cx: &App) -> impl IntoElement {
        div()
            .pt(space::S8)
            .type_label()
            .text_color(tokens(cx).color.role.muted)
            .child(title)
    }

    fn list(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let rows = materials();
        card(cx)
            .p(space::S4)
            .flex()
            .flex_col()
            .children(rows.into_iter().take(5).enumerate().map(|(i, r)| {
                let decimals = if r.stock.fract() == 0. { 0 } else { 1 };
                let mut stock = f.amount(r.stock, decimals, r.unit);
                stock.tone = r.stock_tone();
                ListRow::new(("list", i), r.name)
                    .leading(swatch(r.category, px(24.), cx))
                    .detail(r.category)
                    .value(stock)
                    .sub_value(f.money(r.value().round() as i64, &Currency::EUR))
                    .chevron(true)
                    .selected(self.list_selected == i)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.list_selected = i;
                        cx.notify();
                    }))
            }))
    }

    fn one_line_list(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        card(cx)
            .p(space::S4)
            .flex()
            .flex_col()
            .child(
                ListRow::new("one-1", "Timber")
                    .leading(icon(Icon::Folder))
                    .value(f.count(4)),
            )
            .child(
                ListRow::new("one-2", "Metal")
                    .leading(icon(Icon::Folder))
                    .value(f.count(3)),
            )
            .child(
                ListRow::new("one-3", "Fasteners")
                    .leading(icon(Icon::Folder))
                    .value(f.count(2)),
            )
    }

    fn aligned(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let rows: Rc<[Material]> = materials().into_iter().take(4).collect::<Vec<_>>().into();
        card(cx).p(space::S4).child(
            AlignedRows::new("aligned", self.aligned.clone(), rows)
                .selected(self.aligned_selected)
                .on_select(cx.listener(|this, i: &usize, _, cx| {
                    this.aligned_selected = Some(*i);
                    cx.notify();
                })),
        )
    }

    /// The selected record's facts: what a detail pane beside the table would show.
    fn detail(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let table = self.table.read(cx);
        let Some(r) = table.selected_row().cloned() else {
            return card(cx).child(
                div()
                    .type_body()
                    .text_color(tokens(cx).color.role.muted)
                    .child(t!(cx, Words, "data-select")),
            );
        };
        let decimals = if r.stock.fract() == 0. { 0 } else { 1 };
        let reorder = r.reorder.map_or_else(
            || f.missing(&Missing::Custom(t!(cx, Words, "data-not-set").into())),
            |v| f.count(v as i64),
        );
        card(cx)
            .flex()
            .flex_col()
            .gap(space::S8)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S8)
                    .child(div().type_heading().child(r.name))
                    .when(r.stock_tone() == Tone::Warn, |el| {
                        el.child(toned_badge(
                            t!(cx, Words, "data-below-reorder"),
                            Tone::Warn,
                            cx,
                        ))
                    })
                    .when(r.stock_tone() == Tone::Bad, |el| {
                        el.child(toned_badge(t!(cx, Words, "data-none-left"), Tone::Bad, cx))
                    }),
            )
            .child(facts(
                [
                    Fact::new(
                        t!(cx, Words, "data-stock"),
                        f.amount(r.stock, decimals, r.unit),
                    ),
                    Fact::new(t!(cx, Words, "data-reorder"), reorder),
                    Fact::new(t!(cx, Words, "data-supplier"), r.supplier),
                    Fact::new(
                        t!(cx, Words, "data-value"),
                        f.money(r.value().round() as i64, &Currency::EUR),
                    ),
                ],
                cx,
            ))
    }

    fn visuals(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let rows = materials();
        let max = rows.iter().map(Material::value).fold(0., f64::max);
        let (lo, hi) = rows
            .iter()
            .map(|r| r.price as f64)
            .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let by_category = |name: &str| {
            rows.iter()
                .filter(|r| r.category == name)
                .map(Material::value)
                .sum::<f64>()
        };
        let segments = vec![
            Segment::new("Timber", by_category("Timber"), Tone::Normal),
            Segment::new("Metal", by_category("Metal"), Tone::Info),
            Segment::new("Fasteners", by_category("Fasteners"), Tone::Good),
            Segment::new("Finishes", by_category("Finishes"), Tone::Warn),
            Segment::new("Abrasives", by_category("Abrasives"), Tone::Muted),
        ];
        let label = |text: &'static str| {
            div()
                .w(px(160.))
                .flex_none()
                .type_caption()
                .text_color(tokens(cx).color.role.muted)
                .child(text)
        };
        card(cx)
            .flex()
            .flex_col()
            .gap(space::S12)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S12)
                    .child(label("Bar, value against the largest"))
                    .child(
                        div().flex().flex_col().flex_1().gap(space::S6).children(
                            rows.iter()
                                .take(3)
                                .map(|r| value_bar(r.value(), max, Tone::Normal, cx)),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S12)
                    .child(label("Stacked bar, value by category"))
                    .child(div().flex_1().child(stacked_bar(&segments, cx))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S12)
                    .child(label("Sparkline, stock by week"))
                    .children(rows.iter().take(4).map(|r| {
                        div()
                            .w(px(96.))
                            .child(sparkline(r.trend.to_vec(), r.stock_tone(), cx))
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S12)
                    .child(label("Heat, unit price"))
                    .children(rows.iter().take(6).map(|r| {
                        div()
                            .px(space::S8)
                            .py(space::S4)
                            .rounded(veelume_kit::radius::CONTROL)
                            .bg(heat(r.price as f64, lo, hi, cx))
                            .type_figure()
                            .child(f.money(r.price, &Currency::EUR).text)
                    })),
            )
    }

    fn shelves(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let rows = materials();
        let shelf = |id: &'static str, category: &'static str| {
            let items: Vec<&Material> = rows.iter().filter(|r| r.category == category).collect();
            Shelf::new(id, category)
                .count(f.count(items.len()).text)
                .on_show_all(|_, _, _| {})
                .tiles(items.into_iter().enumerate().map(|(i, r)| {
                    let decimals = if r.stock.fract() == 0. { 0 } else { 1 };
                    let mut stock = f.amount(r.stock, decimals, r.unit);
                    stock.tone = r.stock_tone();
                    Tile::new((id, i), r.name)
                        .visual(swatch(r.category, px(40.), cx))
                        .fact(stock)
                        .selected(id == "shelf-timber" && i == 0)
                        .on_click(|_, _, _| {})
                }))
        };
        div()
            .flex()
            .flex_col()
            .gap(space::S16)
            .child(shelf("shelf-timber", "Timber"))
            .child(shelf("shelf-metal", "Metal"))
    }

    fn skeletons(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(space::S12)
            .child(card(cx).p(space::S4).child(skeleton_list(3, true, true)))
            .child(
                card(cx).p(space::S4).child(
                    AlignedRows::new(
                        "aligned-loading",
                        self.aligned.clone(),
                        Rc::from(Vec::<Material>::new()),
                    )
                    .loading(3),
                ),
            )
            .child(
                div()
                    .rounded(veelume_kit::radius::SURFACE)
                    .border_1()
                    .border_color(tokens(cx).color.role.divider)
                    .overflow_hidden()
                    .child(self.loading.clone()),
            )
            .child(Shelf::new("shelf-loading", "Timber").loading(4))
    }
}

/// A material's picture: a tinted square with its category's initial, in the
/// category's tone.
fn swatch(category: &str, size: veelume_kit::gpui::Pixels, cx: &App) -> AnyElement {
    let c = tokens(cx).color;
    let tone = match category {
        "Timber" => Tone::Normal,
        "Metal" => Tone::Info,
        "Fasteners" => Tone::Good,
        "Finishes" => Tone::Warn,
        _ => Tone::Muted,
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(size)
        .rounded(veelume_kit::radius::CONTROL)
        .bg(tone.tint(&c))
        .text_color(tone.text(&c))
        .when(size > px(32.), |el| el.type_heading())
        .when(size <= px(32.), |el| el.type_caption())
        .font_weight(veelume_kit::gpui::FontWeight::SEMIBOLD)
        .child(category[..1].to_string())
        .into_any_element()
}

impl Render for DataPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let c = tokens(cx).color;
        // A table among other sections takes its rows' height; the page scrolls.
        let framed = |table: Entity<Table<Material>>| {
            div()
                .flex()
                .flex_col()
                .rounded(veelume_kit::radius::SURFACE)
                .border_1()
                .border_color(c.role.divider)
                .bg(c.card)
                .overflow_hidden()
                .child(table)
        };
        let sections: Vec<AnyElement> = vec![
            Self::section(t!(cx, Words, "data-list"), cx).into_any_element(),
            self.list(cx).into_any_element(),
            self.one_line_list(cx).into_any_element(),
            Self::section(t!(cx, Words, "data-aligned"), cx).into_any_element(),
            self.aligned(cx).into_any_element(),
            Self::section(t!(cx, Words, "data-table"), cx).into_any_element(),
            framed(self.table.clone()).into_any_element(),
            self.detail(cx).into_any_element(),
            Self::section(t!(cx, Words, "data-table-wide"), cx).into_any_element(),
            framed(self.wide.clone()).into_any_element(),
            Self::section(t!(cx, Words, "data-tiles"), cx).into_any_element(),
            self.shelves(cx).into_any_element(),
            Self::section(t!(cx, Words, "data-visuals"), cx).into_any_element(),
            self.visuals(cx).into_any_element(),
            Self::section(t!(cx, Words, "data-loading"), cx).into_any_element(),
            self.skeletons(cx).into_any_element(),
        ];
        page(cx)
            .max_w(px(1100.))
            .child(page_heading(t!(cx, Words, "nav-data")))
            .children(sections)
    }
}

/// The page, kept across frames.
pub fn page_view(window: &mut Window, cx: &mut App) -> AnyElement {
    let page = window.use_keyed_state("gallery-data-page", cx, DataPage::new);
    scroll_area("data-scroll").child(page).into_any_element()
}
