//! Overview: the workshop at a glance. The dashboard widgets land here.

use veelume_kit::format::Format;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, App, Context, Subscription, Task, Window, div};
use veelume_kit::parts::{
    DataRow, Fact, TypeScale as _, card, facts, page, page_heading, scroll_area, section_header,
    skeleton_facts, skeleton_rows,
};
use veelume_kit::{space, tokens};

use super::{Load, failure, fetch, local, money, pending};
use crate::app::navigate;
use crate::backend::{Overview, Revision, backend};
use crate::model::Subject;
use crate::route::{MaterialsView, Route};

pub struct OverviewPage {
    state: Load<Overview>,
    _load: Task<()>,
    _revision: Subscription,
}

impl OverviewPage {
    pub fn new(cx: &mut Context<'_, Self>) -> Self {
        let mut page = Self {
            state: Load::Loading,
            _load: Task::ready(()),
            _revision: cx.observe_global::<Revision>(|this, cx| this.load(cx)),
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.state.reload();
        self._load = fetch(cx, backend(cx).overview(), |this, result, _| {
            this.state = result.into();
        });
        cx.notify();
    }

    fn orders_card(o: &Overview, cx: &App) -> AnyElement {
        let f = Format::of(cx);
        card(cx)
            .flex()
            .flex_col()
            .gap(space::S12)
            .child(section_header("Orders", None, cx))
            .child(facts(
                [
                    Fact::new("Open", f.count(o.open)),
                    Fact::new("Ready to deliver", f.count(o.ready)),
                    Fact::new("Due this week", f.count(o.due_this_week)),
                    Fact::new("Late", f.count(o.late)),
                    Fact::new("Delivered this month", money(&f, o.revenue_this_month)),
                ],
                cx,
            ))
            .into_any_element()
    }

    fn stock_card(o: &Overview, cx: &App) -> AnyElement {
        let f = Format::of(cx);
        let rows = o.below_reorder.iter().take(6).map(|m| {
            DataRow::new(m.name.clone(), m.unit.quantity(&f, m.stock)).detail(format!(
                "reorder at {}",
                m.unit.quantity(&f, m.reorder_level)
            ))
        });
        card(cx)
            .id("overview-stock")
            .flex()
            .flex_col()
            .gap(space::S8)
            .cursor_pointer()
            .on_click(|_, _, cx| navigate(Route::Materials(MaterialsView::Table), cx))
            .child(section_header(
                "Below reorder level",
                Some(f.count(o.below_reorder.len()).text.into()),
                cx,
            ))
            .child(div().flex().flex_col().children(rows))
            .into_any_element()
    }

    fn activity_card(o: &Overview, cx: &App) -> AnyElement {
        let f = Format::of(cx);
        let rows = o.activity.iter().enumerate().map(|(i, a)| {
            let route = match a.subject {
                Subject::Order(number) => Some(Route::Orders {
                    filter: crate::backend::OrderFilter::All,
                    open: Some(number),
                }),
                Subject::Material(_) => Some(Route::Materials(MaterialsView::Table)),
                Subject::Workshop => None,
            };
            div()
                .id(("activity", i))
                .when_some(route, |el, route| {
                    el.cursor_pointer()
                        .on_click(move |_, _, cx| navigate(route.clone(), cx))
                })
                .child(DataRow::new(a.text.clone(), f.age(&local(&a.at)).text))
        });
        card(cx)
            .flex()
            .flex_col()
            .gap(space::S8)
            .child(section_header("Recent activity", None, cx))
            .child(div().flex().flex_col().children(rows))
            .into_any_element()
    }
}

impl Render for OverviewPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let c = tokens(cx).color.role;
        let today = chrono::Local::now();
        let heading = div()
            .flex()
            .items_baseline()
            .justify_between()
            .gap(space::S12)
            .child(page_heading("Overview"))
            .child(
                div()
                    .type_caption()
                    .text_color(c.muted)
                    .child(f.weekday_date(&today).text),
            );
        let body: Vec<AnyElement> = match &self.state {
            Load::Loading => vec![
                card(cx).child(skeleton_facts(5)).into_any_element(),
                card(cx).child(skeleton_rows(6)).into_any_element(),
            ],
            Load::Failed(error) => {
                let page = cx.entity().downgrade();
                vec![failure(
                    "overview",
                    error,
                    move |_, cx| {
                        page.update(cx, |this, cx| this.load(cx)).ok();
                    },
                    cx,
                )]
            }
            Load::Ready(o) => {
                let mut blocks = vec![Self::orders_card(o, cx)];
                blocks.extend(
                    pending(
                        "Dashboard widgets: KPI tiles for open, ready and late orders with \
                         their trend, and a bar chart of delivered revenue by month \
                         (Overview::revenue_by_month, six months)",
                        cx,
                    )
                    .map(|p| p.min_h(veelume_kit::gpui::px(160.)).into_any_element()),
                );
                blocks.push(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(tokens(cx).metrics.gap)
                        .child(
                            div()
                                .flex_1()
                                .min_w(veelume_kit::gpui::px(260.))
                                .child(Self::stock_card(o, cx)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(veelume_kit::gpui::px(260.))
                                .child(Self::activity_card(o, cx)),
                        )
                        .into_any_element(),
                );
                blocks.extend(
                    pending(
                        "Dashboard widget: stock sparklines beside each material below its \
                         reorder level (Material::history, twelve weeks)",
                        cx,
                    )
                    .map(|p| p.into_any_element()),
                );
                blocks
            }
        };
        scroll_area("overview-scroll").child(page(cx).child(heading).children(body))
    }
}
