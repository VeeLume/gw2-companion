//! Customers: the list under its search, and the open customer's record beside it in a
//! pane: its header starts an order for them (the primary action), and its tabs under
//! the name switch the record's views (overview, orders, notes). What each
//! customer ordered comes with the orders: when those fail, the rows say so on their
//! own, and the names stay.

use std::collections::HashMap;

use veelume_kit::format::{Format, Formatted, Missing};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, Context, Entity, SharedString, Subscription, Task, Window, div, px,
};
use veelume_kit::l10n::{self, Texts};
use veelume_kit::parts::{
    EmptyState, Facet, Facets, Fact, FailedPage, Field, Form, Icon, ListDetail, ListDetailState,
    ListRow, Load, LoadState, PaneAction, PaneHeader, RecordView, RecordViews, RowList, SaveError,
    SearchBar, SearchEvent, Shown, SortKey, SortOption, SortValue, SortWords, Tone, TypeScale as _,
    bar, empty_state, facts, icon, scroll_area, section, section_header, skeleton_facts,
    skeleton_list, toolbar,
};
use veelume_kit::{space, tokens};

use super::orders::status_tone;
use super::{count_of, load, local, money, new_order, open_settings, order_name};
use crate::app::navigate;
use crate::backend::{CustomerRecord, CustomerStats, OrderFilter, Revision, backend, changed};
use crate::model::{Customer, CustomerId};
use crate::route::{CustomerView, Route};

/// The customers' scope, in `t`'s words: words search the name and the town.
fn facets(t: Texts) -> Facets<Customer> {
    Facets::new(
        tr!(t, "customers-search"),
        tr!(t, "noun-customer"),
        tr!(t, "noun-customers"),
    )
    .text(|c: &Customer| c.name.clone().into())
    .text(|c: &Customer| c.town.clone().into())
    .facet(Facet::any(
        "town",
        tr!(t, "suppliers-town"),
        |c: &Customer| c.town.clone().into(),
    ))
    .sort_both(
        "name",
        tr!(t, "suppliers-name"),
        SortWords::Alphabet,
        |c: &Customer| SortValue::Text(c.name.clone().into()),
    )
    .sort(SortOption::new(
        SortKey::descending("since"),
        tr!(t, "customers-since"),
        SortWords::Past,
        |c: &Customer| SortValue::Number(c.since.timestamp() as f64),
    ))
    .sort(SortOption::new(
        SortKey::ascending("since"),
        tr!(t, "customers-since"),
        SortWords::Past,
        |c: &Customer| SortValue::Number(c.since.timestamp() as f64),
    ))
}

/// A record view's name.
fn view_label(view: CustomerView, t: Texts) -> String {
    tr!(t, "customers-view", view = view.id())
}

pub struct CustomersPage {
    open: Option<(CustomerId, CustomerView)>,
    list: LoadState<Vec<Customer>>,
    /// What each customer ordered, from the orders.
    stats: LoadState<HashMap<CustomerId, CustomerStats>>,
    search: Option<Entity<SearchBar<Customer>>>,
    record: Option<LoadState<CustomerRecord>>,
    split: Entity<ListDetailState>,
    /// The open customer's notes, saved as they are typed.
    notes: Option<(CustomerId, Entity<Form>)>,
    /// The language the words were made in.
    words: Texts,
    _loads: [Task<()>; 3],
    _subscriptions: Vec<Subscription>,
}

impl CustomersPage {
    pub fn new(open: Option<(CustomerId, CustomerView)>, cx: &mut Context<'_, Self>) -> Self {
        let split = cx.new(|cx| {
            let mut state = ListDetailState::new(px(460.));
            state.select(open.map(|(id, _)| SharedString::from(id.to_string())), cx);
            state
        });
        let subscriptions = vec![
            cx.observe(&split, |_, _, cx| cx.notify()),
            cx.observe_global::<Revision>(|this, cx| this.load(cx)),
            l10n::observe(cx, |_: &mut Self, cx| cx.notify()),
        ];
        let mut page = Self {
            words: Texts::of(cx),
            open,
            list: LoadState::new(),
            stats: LoadState::new(),
            search: None,
            record: None,
            split,
            notes: None,
            _loads: [Task::ready(()), Task::ready(()), Task::ready(())],
            _subscriptions: subscriptions,
        };
        page.load(cx);
        page
    }

    /// The language changed (drawn next, with the window at hand): the search's
    /// scope in the new words.
    fn reword(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let t = Texts::of(cx);
        if self.words.locale() == t.locale() {
            return;
        }
        self.words = t;
        // The notes form is made again; what it holds is saved as typed.
        self.notes = None;
        if let Some(search) = self.search.clone() {
            search.update(cx, |s, cx| s.set_facets(facets(t), window, cx));
        }
    }

    pub fn show(&mut self, open: Option<(CustomerId, CustomerView)>, cx: &mut Context<'_, Self>) {
        let other_customer = open.map(|o| o.0) != self.open.map(|o| o.0);
        self.open = open;
        if other_customer {
            self.record = None;
            self.load_record(cx);
        }
        self.split.update(cx, |s, cx| {
            s.select(open.map(|(id, _)| SharedString::from(id.to_string())), cx)
        });
        cx.notify();
    }

    /// The customers the breadcrumb switches between, by name.
    pub fn crumb_customers(&self) -> Vec<(CustomerId, String)> {
        self.list
            .data()
            .map(|rows| rows.iter().map(|c| (c.id, c.name.clone())).collect())
            .unwrap_or_default()
    }

    /// The open customer's name, once known.
    pub fn name_of(&self, id: CustomerId) -> Option<String> {
        let from_record = self
            .record
            .as_ref()
            .and_then(LoadState::data)
            .filter(|r| r.row.customer.id == id)
            .map(|r| r.row.customer.name.clone());
        from_record.or_else(|| {
            self.list
                .data()
                .and_then(|rows| rows.iter().find(|c| c.id == id).map(|c| c.name.clone()))
        })
    }

    /// The record shows alone (a narrow window): its pane has Back.
    pub fn detail_alone(&self, cx: &App) -> bool {
        self.split.read(cx).detail_alone()
    }

    /// The open customer's notes form, once their record is in.
    #[cfg(test)]
    pub fn notes(&self) -> Option<Entity<Form>> {
        self.notes.as_ref().map(|(_, form)| form.clone())
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.load_list(cx);
        self.load_stats(cx);
        self.load_record(cx);
    }

    fn load_list(&mut self, cx: &mut Context<'_, Self>) {
        let request = backend(cx).customers();
        self._loads[0] = load(self, |p| &mut p.list, request, Self::apply_rows, cx);
    }

    fn load_stats(&mut self, cx: &mut Context<'_, Self>) {
        let request = backend(cx).customer_stats();
        let request = async move { request.await.map(|stats| stats.into_iter().collect()) };
        self._loads[1] = load(self, |p| &mut p.stats, request, |_, _| {}, cx);
    }

    fn load_record(&mut self, cx: &mut Context<'_, Self>) {
        let Some((id, _)) = self.open else {
            self.record = None;
            return;
        };
        let request = backend(cx).customer(id);
        self._loads[2] = load(
            self,
            |p| p.record.get_or_insert_with(LoadState::new),
            request,
            |_, _| {},
            cx,
        );
    }

    fn apply_rows(&mut self, cx: &mut Context<'_, Self>) {
        if let (Some(search), Some(rows)) = (&self.search, self.list.data()) {
            let rows = rows.clone();
            search.update(cx, |s, cx| s.set_rows(rows, cx));
        }
    }

    fn search_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<SearchBar<Customer>> {
        if let Some(search) = &self.search {
            return search.clone();
        }
        let rows = self.list.data().cloned();
        let t = Texts::of(cx);
        let search = cx.new(|cx| {
            let mut bar = SearchBar::new("customers-search", facets(t), Vec::new(), window, cx);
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

    /// A customer's row: who they are, and what they ordered where that loaded.
    fn row(&self, customer: &Customer, f: &Format, cx: &mut Context<'_, Self>) -> ListRow {
        let muted = tokens(cx).color.role.muted;
        let row = ListRow::new(("customer", customer.id as usize), customer.name.clone())
            .leading(icon(Icon::Person).color(muted))
            .detail(customer.town.clone());
        let stats = |row: ListRow, stats: &HashMap<CustomerId, CustomerStats>| {
            let stats = stats.get(&customer.id).copied().unwrap_or_default();
            let mut spent = money(f, stats.spent);
            spent.tone = Tone::Muted;
            row.value(count_of(
                f,
                stats.orders,
                tr!(f, "noun-order"),
                tr!(f, "noun-orders"),
            ))
            .sub_value(spent)
        };
        match self.stats.load() {
            Load::Ready(data) | Load::Refreshing(data) => stats(row, data),
            Load::RefreshFailed(data, problem, since) => {
                stats(row, data).refresh_failed(problem, *since)
            }
            Load::Failed(problem) => {
                let page = cx.entity().downgrade();
                row.failed(problem, move |_, _, cx| {
                    page.update(cx, |this, cx| this.load_stats(cx)).ok();
                })
            }
            Load::Loading => row,
        }
    }

    fn list_pane(
        &mut self,
        search: &Entity<SearchBar<Customer>>,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let f = Format::of(cx);
        let t = Texts::of(cx);
        let view = self.open.map_or(CustomerView::Overview, |(_, view)| view);
        let (customers, narrowed, all): (Vec<Customer>, bool, usize) = {
            let s = search.read(cx);
            (s.matching_rows(), s.state().is_narrowed(), s.rows().len())
        };
        let body: AnyElement = if customers.is_empty() && narrowed {
            let search = search.clone();
            let every = count_of(&f, all, tr!(t, "noun-customer"), tr!(t, "noun-customers")).text;
            EmptyState::no_matches("customers-none", tr!(t, "customers-no-match"))
                .body(tr!(t, "list-clear-search", things = every))
                .on_clear(move |_, window, cx| search.update(cx, |s, cx| s.clear(window, cx)))
                .into_any_element()
        } else if customers.is_empty() {
            EmptyState::nothing_yet("customers-none", tr!(t, "customers-empty"))
                .icon(Icon::Person)
                .body(tr!(t, "customers-empty-body"))
                .into_any_element()
        } else {
            let selected = self
                .open
                .and_then(|(id, _)| customers.iter().position(|c| c.id == id));
            let ids: Vec<CustomerId> = customers.iter().map(|c| c.id).collect();
            let rows: Vec<ListRow> = customers.iter().map(|c| self.row(c, &f, cx)).collect();
            let open = move |row: &usize, _: &mut Window, cx: &mut App| {
                if let Some(id) = ids.get(*row) {
                    navigate(Route::Customers(Some((*id, view))), cx);
                }
            };
            let open = std::rc::Rc::new(open);
            let (select, enter) = (open.clone(), open);
            RowList::new("customers-list", rows)
                .label(tr!(t, "nav-customers"))
                .selected(selected)
                .on_select(move |row, window, cx| select(row, window, cx))
                .on_open(move |row, window, cx| enter(row, window, cx))
                .into_any_element()
        };
        let list = self
            .list
            .view("customers")
            .skeleton(|| skeleton_list(14, true, true))
            .data(move |_| body)
            .render(cx);
        scroll_area("customers-scroll")
            .p(space::S4)
            .child(list)
            .into_any_element()
    }

    /// The open customer's notes form, made when their record is in.
    fn notes_form(
        &mut self,
        id: CustomerId,
        notes: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<Form> {
        if let Some((open, form)) = &self.notes
            && *open == id
        {
            return form.clone();
        }
        let t = Texts::of(cx);
        let field = Field::multi_line("notes", tr!(t, "profile-notes"))
            .optional()
            .value(notes.to_owned())
            .placeholder(tr!(t, "customers-notes-placeholder"))
            .hint(tr!(t, "customers-notes-hint"));
        let form = cx.new(|cx| {
            Form::save_as_you_go(
                vec![field],
                move |entry, cx| {
                    let text = entry
                        .value
                        .text()
                        .map(ToString::to_string)
                        .unwrap_or_default();
                    let request = backend(cx).save_notes(id, text);
                    let t = Texts::of(cx);
                    cx.spawn(async move |cx| {
                        request.await.map_err(|e| {
                            SaveError::new(tr!(t, "not-saved", reason = e.message(t)))
                        })?;
                        cx.update(changed);
                        Ok(())
                    })
                },
                window,
                cx,
            )
        });
        self.notes = Some((id, form.clone()));
        form
    }

    fn record_body(
        &mut self,
        record: &CustomerRecord,
        view: CustomerView,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let f = Format::of(cx);
        let t = Texts::of(cx);
        let c = &record.row.customer;
        let id = c.id;
        match view {
            CustomerView::Overview => div()
                .flex()
                .flex_col()
                .gap(space::S16)
                .child(facts(
                    [
                        Fact::new(tr!(t, "suppliers-town"), c.town.clone()),
                        Fact::new(tr!(t, "suppliers-contact"), c.contact.clone()),
                        Fact::new(tr!(t, "customers-since"), f.date(&local(&c.since))),
                    ],
                    cx,
                ))
                .child(facts(
                    [
                        Fact::new(tr!(t, "nav-orders"), f.count(record.row.orders)),
                        Fact::new(
                            tr!(t, "customers-delivered-value"),
                            money(&f, record.row.spent),
                        ),
                        Fact::new(
                            tr!(t, "customers-last-order"),
                            record.row.last_order.map_or_else(
                                || f.missing(&Missing::NoneYet),
                                |at| f.age(&local(&at)).text,
                            ),
                        ),
                    ],
                    cx,
                ))
                .when(!c.notes.is_empty(), |el| {
                    el.child(
                        section(section_header(tr!(t, "profile-notes"), None, cx), cx)
                            .child(div().type_body().child(c.notes.clone())),
                    )
                })
                .into_any_element(),
            CustomerView::Orders if record.orders.is_empty() => {
                EmptyState::nothing_yet("customer-orders-none", tr!(t, "customers-no-orders"))
                    .icon(Icon::Document)
                    .body(tr!(t, "customers-no-orders-body", name = c.name.as_str()))
                    .action(tr!(t, "new-order"), move |_, window, cx| {
                        new_order::open(Some(id), window, cx);
                    })
                    .into_any_element()
            }
            CustomerView::Orders => div()
                .flex()
                .flex_col()
                .child(div().pb(space::S4).child(section_header(
                    tr!(t, "nav-orders"),
                    Some(f.count(record.orders.len()).text.into()),
                    cx,
                )))
                // The rows' own inset in the pane's padding: their names line up
                // with the header above.
                .child(
                    div().mx(-space::S12).child(
                        RowList::new(
                            "customer-orders",
                            record
                                .orders
                                .iter()
                                .map(|o| {
                                    let mut status = Formatted::from(o.status.label(t));
                                    status.tone = status_tone(o.status);
                                    let due = f.date(&local(&o.due));
                                    let mut detail =
                                        Formatted::from(tr!(t, "customers-due", date = due.text));
                                    if o.late {
                                        detail.tone = Tone::Bad;
                                    }
                                    ListRow::new(
                                        ("customer-order", o.number as usize),
                                        order_name(o.number, t),
                                    )
                                    .detail(detail)
                                    .value(money(&f, o.total))
                                    .sub_value(status)
                                    .chevron(true)
                                })
                                .collect(),
                        )
                        .label(tr!(t, "nav-orders"))
                        .on_open({
                            let numbers: Vec<u32> =
                                record.orders.iter().map(|o| o.number).collect();
                            move |row: &usize, _, cx| {
                                if let Some(&number) = numbers.get(*row) {
                                    navigate(
                                        Route::Orders {
                                            filter: OrderFilter::All,
                                            open: Some(number),
                                        },
                                        cx,
                                    )
                                }
                            }
                        })
                        .on_select({
                            let numbers: Vec<u32> =
                                record.orders.iter().map(|o| o.number).collect();
                            move |row: &usize, _, cx| {
                                if let Some(&number) = numbers.get(*row) {
                                    navigate(
                                        Route::Orders {
                                            filter: OrderFilter::All,
                                            open: Some(number),
                                        },
                                        cx,
                                    )
                                }
                            }
                        }),
                    ),
                )
                .into_any_element(),
            CustomerView::Notes => {
                let form = self.notes_form(id, &c.notes, window, cx);
                div()
                    .flex()
                    .flex_col()
                    .gap(space::S12)
                    .child(form.read(cx).field("notes"))
                    .into_any_element()
            }
        }
    }

    fn record_pane(
        &mut self,
        id: CustomerId,
        view: CustomerView,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let t = Texts::of(cx);
        let name = self
            .name_of(id)
            .unwrap_or_else(|| tr!(t, "customer-name", id = id.to_string()));
        let views = RecordViews::new(
            "customer-views",
            CustomerView::ALL
                .map(|v| RecordView::new(v.id(), view_label(v, t)))
                .to_vec(),
        )
        .selected(view.id())
        .on_select(move |picked, _, cx| {
            let view = CustomerView::ALL
                .into_iter()
                .find(|v| v.id() == picked.as_ref())
                .unwrap_or_default();
            navigate(Route::Customers(Some((id, view))), cx);
        });
        let mut header = PaneHeader::new("customer-pane", name)
            .primary(
                PaneAction::new(tr!(t, "customers-new-order"), move |window, cx| {
                    new_order::open(Some(id), window, cx);
                })
                .icon(Icon::Add),
            )
            .action(PaneAction::new(
                tr!(t, "customers-show-orders"),
                move |_, cx| navigate(Route::Customers(Some((id, CustomerView::Orders))), cx),
            ))
            .action(PaneAction::new(
                tr!(t, "customers-edit-notes"),
                move |_, cx| navigate(Route::Customers(Some((id, CustomerView::Notes))), cx),
            ))
            .views(views);
        header = if self.detail_alone(cx) {
            header.on_back(|_, _, cx| navigate(Route::Customers(None), cx))
        } else {
            header.on_close(|_, _, cx| navigate(Route::Customers(None), cx))
        };
        let record = self
            .record
            .as_ref()
            .and_then(LoadState::data)
            .filter(|r| r.row.customer.id == id)
            .cloned();
        let body = record.map(|r| self.record_body(&r, view, window, cx));
        let page = cx.entity().downgrade();
        let body = match &self.record {
            None => skeleton_record().into_any_element(),
            Some(state) => state
                .view("customer")
                .skeleton(skeleton_record)
                .on_retry(move |_, _, cx| {
                    page.update(cx, |this, cx| this.load_record(cx)).ok();
                })
                .on_settings(open_settings)
                .data(move |_| body.unwrap_or_else(|| div().into_any_element()))
                .render(cx),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(
                scroll_area("customer-record")
                    .child(div().p(tokens(cx).metrics.padding).child(body)),
            )
            .into_any_element()
    }
}

/// A record while it loads: two rows of facts.
fn skeleton_record() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(space::S16)
        .child(skeleton_facts(3))
        .child(skeleton_facts(3))
}

impl Render for CustomersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.reword(window, cx);
        let search = self.search_bar(window, cx);
        if let Shown::Failed(problem) = self.list.shown(cx) {
            let page = cx.entity().downgrade();
            return div()
                .size_full()
                .child(
                    FailedPage::new(
                        "customers-failed",
                        tr!(cx, "nav-customers"),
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
        let header = bar(cx).child(div().type_heading().child(tr!(cx, "nav-customers")));
        let list = self.list_pane(&search, cx);
        let detail = self
            .open
            .map(|(id, view)| self.record_pane(id, view, window, cx));
        let alone = self.detail_alone(cx);
        let page = div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            // A record shown alone (a phone) has the whole page: no search over it.
            .when(!alone, |el| {
                el.child(toolbar(cx).child(div().flex_1().min_w_0().child(search.clone())))
            })
            .child(
                div().flex_1().min_h_0().child(
                    ListDetail::new("customers-split", &self.split, list)
                        .detail(detail)
                        .empty(div().p(t.metrics.padding).child(empty_state(
                            tr!(cx, "customers-none-open"),
                            tr!(cx, "customers-none-open-body"),
                            cx,
                        ))),
                ),
            );
        SearchBar::scope(&search, page).into_any_element()
    }
}
