//! Materials: every material with its stock (counted stock is entered here), their
//! totals, and a tile per category.

use veelume_kit::format::Format;
use veelume_kit::gpui::component::input::InputState;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, App, Context, Entity, Subscription, Task, Window, div, px};
use veelume_kit::parts::{
    Button, ButtonSize, ButtonVariant, Fact, Icon, Segmented, SegmentedOption, TextField, Tone,
    TypeScale as _, badge, bar, card, facts, icon, page, scroll_area, section_header,
    skeleton_facts, skeleton_rows, status_text, text_field_state,
};
use veelume_kit::{space, tokens};

use super::{Load, failure, fetch, list_row, money, pending};
use crate::app::navigate;
use crate::backend::{MaterialRow, Revision, backend, changed};
use crate::model::{Category, MaterialId};
use crate::route::{MaterialsView, Route};

/// A stock count being entered.
struct Count {
    material: MaterialId,
    field: Entity<InputState>,
    saving: bool,
    error: Option<String>,
}

pub struct MaterialsPage {
    view: MaterialsView,
    state: Load<Vec<MaterialRow>>,
    count: Option<Count>,
    message: Option<(Tone, String)>,
    _load: Task<()>,
    _revision: Subscription,
}

impl MaterialsPage {
    pub fn new(view: MaterialsView, cx: &mut Context<'_, Self>) -> Self {
        let mut page = Self {
            view,
            state: Load::Loading,
            count: None,
            message: None,
            _load: Task::ready(()),
            _revision: cx.observe_global::<Revision>(|this, cx| this.load(cx)),
        };
        page.load(cx);
        page
    }

    pub fn show(&mut self, view: MaterialsView, cx: &mut Context<'_, Self>) {
        self.view = view;
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.state.reload();
        self._load = fetch(cx, backend(cx).materials(), |this, result, _| {
            this.state = result.into();
        });
        cx.notify();
    }

    fn start_count(&mut self, id: MaterialId, window: &mut Window, cx: &mut Context<'_, Self>) {
        let stock = self
            .state
            .ready()
            .and_then(|rows| rows.iter().find(|r| r.material.id == id))
            .map(|r| r.material.stock.to_string())
            .unwrap_or_default();
        let field = text_field_state("Counted stock", false, window, cx);
        field.update(cx, |field, cx| field.set_value(stock, window, cx));
        self.count = Some(Count {
            material: id,
            field,
            saving: false,
            error: None,
        });
        self.message = None;
        cx.notify();
    }

    fn save_count(&mut self, cx: &mut Context<'_, Self>) {
        let Some(count) = self.count.as_mut() else {
            return;
        };
        let text = count.field.read(cx).value();
        let Ok(stock) = text.trim().parse::<u32>() else {
            count.error = Some("Enter the stock as a whole number, like 12.".into());
            cx.notify();
            return;
        };
        count.saving = true;
        count.error = None;
        let id = count.material;
        fetch(
            cx,
            backend(cx).set_stock(id, stock),
            |this, result, cx| match result {
                Ok(material) => {
                    this.count = None;
                    this.message =
                        Some((Tone::Success, format!("Stock of {} saved.", material.name)));
                    changed(cx);
                }
                Err(error) => {
                    if let Some(count) = this.count.as_mut() {
                        count.saving = false;
                        count.error = Some(error.to_string());
                    }
                }
            },
        )
        .detach();
        cx.notify();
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
                        SegmentedOption::new(MaterialsView::Tiles, "Categories"),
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

    fn count_editor(&self, count: &Count, cx: &mut Context<'_, Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(space::S4)
            .px(space::S12)
            .py(space::S8)
            .bg(tokens(cx).color.role.layer)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S8)
                    .child(div().w(px(160.)).child(TextField::new(&count.field)))
                    .child(
                        Button::new("count-save", "Save count")
                            .size(ButtonSize::Field)
                            .loading(count.saving)
                            .on_click(cx.listener(|this, _, _, cx| this.save_count(cx))),
                    )
                    .child(
                        Button::new("count-cancel", "Cancel")
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.count = None;
                                cx.notify();
                            })),
                    ),
            )
            .children(
                count
                    .error
                    .clone()
                    .map(|e| status_text(Tone::Destructive, e, cx)),
            )
            .into_any_element()
    }

    fn table(&self, rows: &[MaterialRow], cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let mut groups = Vec::new();
        for category in Category::ALL {
            let in_group: Vec<&MaterialRow> = rows
                .iter()
                .filter(|r| r.material.category == category)
                .collect();
            let mut items: Vec<AnyElement> = Vec::new();
            for row in in_group.iter().copied() {
                let m = &row.material;
                let id = m.id;
                let mut value = m.unit.quantity(&f, m.stock);
                if m.below_reorder() {
                    value.tone = veelume_kit::format::Tone::Bad;
                }
                let editing = self.count.as_ref().filter(|c| c.material == id);
                items.push(
                    list_row(
                        format!("material-{id}"),
                        m.name.clone(),
                        Some(format!("{} from {}", money(&f, m.unit_price), row.supplier).into()),
                        Some(value),
                        editing.is_some(),
                        cx,
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.start_count(id, window, cx)),
                    )
                    .into_any_element(),
                );
                if let Some(count) = editing {
                    items.push(self.count_editor(count, cx));
                }
            }
            groups.push(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(space::S12)
                            .pt(space::S16)
                            .pb(space::S4)
                            .child(section_header(
                                category.name(),
                                Some(f.count(in_group.len()).text.into()),
                                cx,
                            )),
                    )
                    .children(items)
                    .into_any_element(),
            );
        }
        div().flex().flex_col().children(groups).into_any_element()
    }

    fn tiles(rows: &[MaterialRow], cx: &App) -> AnyElement {
        let f = Format::of(cx);
        let tiles = Category::ALL.into_iter().map(|category| {
            let items: Vec<&MaterialRow> = rows
                .iter()
                .filter(|r| r.material.category == category)
                .collect();
            let value: i64 = items.iter().map(|r| r.material.stock_value()).sum();
            let below = items.iter().filter(|r| r.material.below_reorder()).count();
            card(cx)
                .flex()
                .flex_col()
                .gap(space::S12)
                .w(px(260.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(space::S8)
                        .child(icon(Icon::Stock).color(tokens(cx).color.role.muted))
                        .child(div().type_heading().child(category.name())),
                )
                .child(facts(
                    [
                        Fact::new("Materials", f.count(items.len())),
                        Fact::new("Stock value", money(&f, value)),
                        Fact::new("Below reorder", f.count(below)),
                    ],
                    cx,
                ))
                .children(pending(
                    "Dashboard widget: sparkline of the category's stock value over twelve weeks",
                    cx,
                ))
        });
        div()
            .flex()
            .flex_wrap()
            .gap(tokens(cx).metrics.gap)
            .children(tiles)
            .into_any_element()
    }
}

impl Render for MaterialsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let header = self.header(cx);
        let message = self
            .message
            .as_ref()
            .map(|(tone, text)| status_text(*tone, text.clone(), cx));
        let body: Vec<AnyElement> = match &self.state {
            Load::Loading => vec![
                card(cx).child(skeleton_facts(4)).into_any_element(),
                card(cx).child(skeleton_rows(12)).into_any_element(),
            ],
            Load::Failed(error) => {
                let page = cx.entity().downgrade();
                vec![failure(
                    "materials",
                    error,
                    move |_, cx| {
                        page.update(cx, |this, cx| this.load(cx)).ok();
                    },
                    cx,
                )]
            }
            Load::Ready(rows) => {
                let rows = rows.clone();
                match self.view {
                    MaterialsView::Table => {
                        let mut blocks = vec![Self::totals(&rows, cx)];
                        blocks.extend(
                            pending(
                                "Materials table: data ladder table with name, category, \
                                 supplier, unit price, stock and value columns, the stock \
                                 cells editable in place, sorting and a totals row (replaces \
                                 the interim rows below)",
                                cx,
                            )
                            .map(|p| p.into_any_element()),
                        );
                        blocks.push(
                            card(cx)
                                .p_0()
                                .child(self.table(&rows, cx))
                                .into_any_element(),
                        );
                        blocks
                    }
                    MaterialsView::Tiles => vec![Self::totals(&rows, cx), Self::tiles(&rows, cx)],
                }
            }
        };
        div().flex().flex_col().size_full().child(header).child(
            scroll_area("materials-scroll")
                .child(page(cx).max_w(px(1100.)).children(message).children(body)),
        )
    }
}
