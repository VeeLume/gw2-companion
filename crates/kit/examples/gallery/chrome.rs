//! The chrome page: the app frame (title bar, breadcrumb switcher, sidebar or bottom
//! bar, list with detail, the record's views in its pane header) at each breakpoint,
//! as small frames inside the page; and `--chrome`, which draws the gallery itself in
//! a frame. `--state collapsed` starts the expanded frame's sidebar collapsed.

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{self, AnyElement, App, Context, Entity, SharedString, Window, div, px};
use veelume_kit::parts::{
    AppFrame, Backdrop, Breadcrumb, Crumb, CrumbItem, Fact, Icon, ListDetail, ListDetailState,
    NavItem, PaneHeader, RecordView, RecordViews, TypeScale as _, empty_state, facts, icon,
    nav_crumbs, page_heading, scroll_area, section_header,
};
use veelume_kit::{Breakpoint, space, t, tokens};

use crate::Words;

/// Orders in the demo: number and customer.
const ORDERS: &[(u32, &str)] = &[
    (1038, "Ada Lindqvist"),
    (1039, "Bram Okafor"),
    (1040, "Carla Mendes"),
    (1041, "Dev Patel"),
    (1042, "Elif Kaya"),
    (1043, "Finn Hargreaves"),
    (1044, "Greta Novak"),
    (1045, "Hana Sato"),
    (1046, "Ivo Brandt"),
    (1047, "Jun Park"),
];

fn pages(cx: &App) -> Vec<NavItem> {
    vec![
        NavItem::new("home", t!(cx, Words, "demo-home"), Icon::Home),
        NavItem::new("orders", t!(cx, Words, "demo-orders"), Icon::Folder).sub_pages(vec![
            NavItem::new("open", t!(cx, Words, "demo-open"), Icon::Clock),
            NavItem::new("archive", t!(cx, Words, "demo-archive"), Icon::Calendar),
        ]),
        NavItem::new("customers", t!(cx, Words, "demo-customers"), Icon::Account),
        NavItem::new("products", t!(cx, Words, "demo-products"), Icon::Star),
        NavItem::new("reports", t!(cx, Words, "demo-reports"), Icon::Dashboard),
    ]
}

fn footer(cx: &App) -> Vec<NavItem> {
    vec![NavItem::new(
        "settings",
        t!(cx, Words, "nav-settings"),
        Icon::Settings,
    )]
}

/// One small frame's state: what a view would keep.
struct Demo {
    breakpoint: Breakpoint,
    page: SharedString,
    view: SharedString,
    expanded: Vec<SharedString>,
    collapsed: bool,
    orders: Entity<ListDetailState>,
}

pub struct ChromePage {
    demos: Vec<Demo>,
}

impl ChromePage {
    pub fn new(cx: &mut Context<'_, Self>) -> Self {
        let demos = [
            Breakpoint::Expanded,
            Breakpoint::Medium,
            Breakpoint::Compact,
        ]
        .into_iter()
        .map(|breakpoint| {
            let collapsed = veelume_kit::dev::DevFlags::from_args(std::env::args().skip(1))
                .value_of("--state")
                == Some("collapsed");
            let orders = cx.new(|cx| {
                let mut state = ListDetailState::new(px(320.));
                state.select(Some("o-1042".into()), cx);
                state
            });
            cx.observe(&orders, |_, _, cx| cx.notify()).detach();
            Demo {
                breakpoint,
                page: "orders".into(),
                view: "overview".into(),
                expanded: Vec::new(),
                collapsed,
                orders,
            }
        })
        .collect();
        Self { demos }
    }

    fn frame(&self, ix: usize, cx: &mut Context<'_, Self>) -> AppFrame {
        let demo = &self.demos[ix];
        let state = demo.orders.read(cx);
        let selected = state.selected().cloned();
        let alone = state.detail_alone();
        let nav: Vec<NavItem> = pages(cx).into_iter().chain(footer(cx)).collect();
        // Orders and its sub pages all show the orders list.
        let mut crumbs = nav_crumbs(&nav, &demo.page);
        let page_levels = crumbs.len();
        let on_orders = crumbs.first().is_some_and(|c| c.id.as_ref() == "orders");
        if let (true, Some(order)) = (on_orders, selected.clone()) {
            let label = order_label(&order, cx);
            crumbs.push(
                Crumb::new(order, label).siblings(
                    ORDERS
                        .iter()
                        .map(|(n, _)| {
                            CrumbItem::new(
                                format!("o-{n}"),
                                t!(cx, Words, "demo-order", number = n.to_string()),
                            )
                        })
                        .collect(),
                ),
            );
        }
        let content = if on_orders {
            self.orders(ix, cx).into_any_element()
        } else {
            div()
                .p(tokens(cx).metrics.padding)
                .child(empty_state(
                    t!(cx, Words, "demo-empty-title"),
                    t!(cx, Words, "demo-empty-body"),
                    cx,
                ))
                .into_any_element()
        };
        let orders = demo.orders.clone();
        let this = cx.entity().downgrade();
        let hover = tokens(cx).color.role.hover;
        AppFrame::new(("demo-frame", ix))
            .live(false)
            .breakpoint(demo.breakpoint)
            .breadcrumb(Breadcrumb::new(("crumbs", ix), crumbs).on_select(
                move |level, id, _, cx| {
                    this.update(cx, |this, cx| {
                        if level < page_levels {
                            this.demos[ix].page = id.clone();
                        } else {
                            let id = Some(id.clone());
                            this.demos[ix].orders.update(cx, |s, cx| s.select(id, cx));
                        }
                        cx.notify();
                    })
                    .ok();
                },
            ))
            .trailing(
                div()
                    .id(("demo-refresh", ix))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(tokens(cx).metrics.control)
                    .rounded(tokens(cx).radius_control)
                    .hover(move |s| s.bg(hover))
                    .child(icon(Icon::Refresh)),
            )
            .when(alone, |frame| {
                frame.on_back(move |_, _, cx| orders.update(cx, |s, cx| s.back(cx)))
            })
            .nav(pages(cx), footer(cx))
            .selected(demo.page.clone())
            .expanded(demo.expanded.clone())
            .collapsed(demo.collapsed)
            .on_select(cx.listener(move |this, id: &SharedString, _, cx| {
                this.demos[ix].page = id.clone();
                cx.notify();
            }))
            .on_expand(cx.listener(move |this, id: &SharedString, _, cx| {
                let expanded = &mut this.demos[ix].expanded;
                match expanded.iter().position(|e| e == id) {
                    Some(at) => {
                        expanded.remove(at);
                    }
                    None => expanded.push(id.clone()),
                }
                cx.notify();
            }))
            .on_collapse(cx.listener(move |this, collapsed: &bool, _, cx| {
                this.demos[ix].collapsed = *collapsed;
                cx.notify();
            }))
            .child(content)
    }

    fn orders(&self, ix: usize, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let r = t.color.role;
        let state = self.demos[ix].orders.clone();
        let selected = state.read(cx).selected().cloned();
        let rows = ORDERS.iter().map(|&(n, customer)| {
            let id: SharedString = format!("o-{n}").into();
            let on = selected.as_ref() == Some(&id);
            let state = state.clone();
            div()
                .id(SharedString::from(format!("order-{ix}-{n}")))
                .flex()
                .flex_col()
                .justify_center()
                .h(t.metrics.list_row)
                .px(space::S12)
                .border_b_1()
                .border_color(r.divider)
                .cursor_pointer()
                .map(|el| {
                    if on {
                        el.bg(r.accent_tint)
                    } else {
                        el.hover(move |s| s.bg(r.hover))
                    }
                })
                .on_click(move |_, _, cx| {
                    let id = Some(id.clone());
                    state.update(cx, |s, cx| s.select(id, cx));
                })
                .child(div().type_label().child(order_label(&format!("o-{n}"), cx)))
                .child(div().type_caption().text_color(r.muted).child(customer))
        });
        let list = scroll_area(("orders-list", ix)).children(rows);
        // The record's views, under its title in the pane they switch.
        let views = RecordViews::new(
            ("views", ix),
            vec![
                RecordView::new("overview", t!(cx, Words, "demo-overview")),
                RecordView::new("items", t!(cx, Words, "demo-items")),
                RecordView::new("shipping", t!(cx, Words, "demo-shipping")),
                RecordView::new("notes", t!(cx, Words, "demo-notes")),
            ],
        )
        .selected(self.demos[ix].view.clone())
        .on_select(cx.listener(move |this, id: &SharedString, _, cx| {
            this.demos[ix].view = id.clone();
            cx.notify();
        }));
        let detail = selected.map(|order| {
            let customer = ORDERS
                .iter()
                .find(|(n, _)| format!("o-{n}") == order.as_ref())
                .map_or("", |(_, c)| c);
            let body = div()
                .flex()
                .flex_col()
                .gap(t.metrics.gap)
                .p(t.metrics.padding)
                .child(facts(
                    [
                        Fact::new(t!(cx, Words, "demo-customer"), customer),
                        Fact::new(t!(cx, Words, "demo-items"), "3"),
                        Fact::new(
                            t!(cx, Words, "demo-placed"),
                            veelume_kit::format::Format::of(cx)
                                .weekday_date(
                                    &chrono::NaiveDate::from_ymd_opt(2026, 12, 12)
                                        .unwrap_or_default()
                                        .and_hms_opt(12, 0, 0)
                                        .unwrap_or_default()
                                        .and_utc(),
                                )
                                .text,
                        ),
                    ],
                    cx,
                ))
                .child(section_header(
                    t!(cx, Words, "demo-items"),
                    Some("3".into()),
                    cx,
                ));
            div()
                .flex()
                .flex_col()
                .size_full()
                .child(PaneHeader::new(("order-header", ix), order_label(&order, cx)).views(views))
                .child(body)
        });
        // A press outside the list and the detail (the demo's title bar) closes it.
        ListDetail::new(("orders", ix), &self.demos[ix].orders, list)
            .dismiss_on_outside_click(true)
            .detail(detail)
            .empty(div().p(t.metrics.padding).child(empty_state(
                t!(cx, Words, "demo-no-order-title"),
                t!(cx, Words, "demo-no-order-body"),
                cx,
            )))
    }
}

fn order_label(id: &str, cx: &App) -> String {
    let number = id.trim_start_matches("o-");
    t!(cx, Words, "demo-order", number = number)
}

impl Render for ChromePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let r = t.color.role;
        let boxed = |frame: AppFrame, width: Option<gpui::Pixels>, height: gpui::Pixels| {
            div()
                .flex_none()
                .when_some(width, |el, w| el.w(w))
                .when(width.is_none(), |el| el.w_full())
                .h(height)
                .rounded(t.radius_panel)
                .border_1()
                .border_color(r.divider)
                .overflow_hidden()
                .child(frame)
        };
        let section = |title: String| div().pt(space::S8).type_heading().child(title);
        let expanded = boxed(self.frame(0, cx), None, px(420.));
        let medium = boxed(self.frame(1, cx), Some(px(520.)), px(580.));
        let compact = boxed(self.frame(2, cx), Some(px(360.)), px(580.));
        let column = |title: String, frame: gpui::Div| {
            div()
                .flex()
                .flex_col()
                .gap(t.metrics.gap)
                .child(section(title))
                .child(frame)
        };
        scroll_area("chrome-scroll").child(
            div()
                .flex()
                .flex_col()
                .gap(t.metrics.gap)
                .p(t.metrics.padding)
                .child(page_heading(t!(cx, Words, "chrome-title")))
                .child(section(t!(cx, Words, "chrome-expanded")))
                .child(expanded)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(t.metrics.gap)
                        .child(column(t!(cx, Words, "chrome-medium"), medium))
                        .child(column(t!(cx, Words, "chrome-compact"), compact)),
                ),
        )
    }
}

/// The gallery itself in a frame (`--chrome`): its pages in the sidebar, the page as
/// a breadcrumb that switches it.
pub fn framed(
    title: String,
    nav: Vec<NavItem>,
    page: SharedString,
    backdrop: Backdrop,
    body: AnyElement,
    on_select: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
) -> AppFrame {
    let on_select = std::rc::Rc::new(on_select);
    let label = nav
        .iter()
        .find(|n| n.id == page)
        .map_or_else(|| page.clone(), |n| n.label.clone());
    let siblings = nav
        .iter()
        .map(|n| CrumbItem::new(n.id.clone(), n.label.clone()))
        .collect();
    let crumb_select = on_select.clone();
    AppFrame::new("gallery-frame")
        .backdrop(backdrop)
        .breadcrumb(
            Breadcrumb::new(
                "gallery-crumbs",
                vec![
                    Crumb::new("gallery", title),
                    Crumb::new(page.clone(), label).siblings(siblings),
                ],
            )
            .on_select(move |_, id, window, cx| crumb_select(id, window, cx)),
        )
        .nav(nav, Vec::new())
        .selected(page)
        .on_select(move |id, window, cx| on_select(id, window, cx))
        .child(body)
}
