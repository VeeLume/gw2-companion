//! Suppliers: who delivers what, and which of their materials run low.

use veelume_kit::format::{Format, Missing};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, Context, Subscription, Task, Window, div};
use veelume_kit::parts::{
    DataRow, Fact, Icon, TypeScale as _, badge, bar, card, facts, icon, page, scroll_area,
    skeleton_facts, skeleton_rows,
};
use veelume_kit::{space, tokens};

use super::{Load, failure, fetch, local, pending};
use crate::backend::{Revision, SupplierRow, backend};

pub struct SuppliersPage {
    state: Load<Vec<SupplierRow>>,
    _load: Task<()>,
    _revision: Subscription,
}

impl SuppliersPage {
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
        self._load = fetch(cx, backend(cx).suppliers(), |this, result, _| {
            this.state = result.into();
        });
        cx.notify();
    }
}

impl Render for SuppliersPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let f = Format::of(cx);
        let r = tokens(cx).color.role;
        let header = bar(cx)
            .child(div().type_heading().child("Suppliers"))
            .children(
                self.state
                    .ready()
                    .map(|rows| badge(f.count(rows.len()).text, cx)),
            );
        let body: Vec<AnyElement> = match &self.state {
            Load::Loading => (0..4)
                .map(|_| {
                    card(cx)
                        .flex()
                        .flex_col()
                        .gap(space::S12)
                        .child(skeleton_facts(3))
                        .child(skeleton_rows(2))
                        .into_any_element()
                })
                .collect(),
            Load::Failed(error) => {
                let page = cx.entity().downgrade();
                vec![failure(
                    "suppliers",
                    error,
                    move |_, cx| {
                        page.update(cx, |this, cx| this.load(cx)).ok();
                    },
                    cx,
                )]
            }
            Load::Ready(rows) => rows
                .iter()
                .map(|row| {
                    let s = &row.supplier;
                    card(cx)
                        .flex()
                        .flex_col()
                        .gap(space::S12)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(space::S8)
                                .child(icon(Icon::Company).color(r.muted))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .type_heading()
                                        .child(s.name.clone()),
                                )
                                .child(badge(s.town.clone(), cx)),
                        )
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
                                .child(DataRow::new("Materials supplied", f.count(row.materials)))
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
                        .into_any_element()
                })
                .collect(),
        };
        div().flex().flex_col().size_full().child(header).child(
            scroll_area("suppliers-scroll").child(
                page(cx)
                    .children(pending(
                        "Suppliers list: data ladder list with search and a detail pane \
                             listing each supplier's materials (the cards below are interim)",
                        cx,
                    ))
                    .children(body),
            ),
        )
    }
}
