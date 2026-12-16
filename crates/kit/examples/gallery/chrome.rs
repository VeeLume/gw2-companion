//! The chrome page: the app frame (title bar, breadcrumb switcher, record views,
//! sidebar or bottom bar, list with detail) at each breakpoint, as small frames
//! inside the page; and `--chrome`, which draws the gallery itself in a frame.

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{self, AnyElement, App, Context, Entity, SharedString, Window, div, px};
use veelume_kit::parts::{
    AppFrame, Backdrop, Breadcrumb, Crumb, CrumbItem, Fact, Icon, ListDetail, ListDetailState,
    NavItem, RecordView, RecordViews, TypeScale as _, empty_state, facts, icon, page_heading,
    scroll_area, section_header,
};
use veelume_kit::{Breakpoint, space, tokens};

/// Orders in the demo: number and customer.
const ORDERS: &[(u32, &str)] = &[
    (1038, "Ada Ironbrand"),
    (1039, "Rytlock Brimstone"),
    (1040, "Caithe"),
    (1041, "Logan Thackeray"),
    (1042, "Zojja"),
    (1043, "Eir Stegalkin"),
    (1044, "Marjory Delaqua"),
    (1045, "Kasmeer Meade"),
    (1046, "Braham Eirsson"),
    (1047, "Taimi"),
];

fn pages() -> Vec<NavItem> {
    vec![
        NavItem::new("home", "Home", Icon::Home),
        NavItem::new("orders", "Orders", Icon::Folder).sub_pages(vec![
            NavItem::new("open", "Open", Icon::Clock),
            NavItem::new("archive", "Archive", Icon::Calendar),
        ]),
        NavItem::new("customers", "Customers", Icon::Account),
        NavItem::new("products", "Products", Icon::Star),
        NavItem::new("reports", "Reports", Icon::Dashboard),
    ]
}

fn footer() -> Vec<NavItem> {
    vec![NavItem::new("settings", "Settings", Icon::Settings)]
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
                collapsed: false,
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
        let on_orders = demo.page.as_ref() == "orders";
        let page_label = pages()
            .into_iter()
            .chain(footer())
            .find(|p| p.id == demo.page)
            .map_or_else(|| demo.page.clone(), |p| p.label);
        let page_siblings = pages()
            .into_iter()
            .chain(footer())
            .map(|p| CrumbItem::new(p.id, p.label))
            .collect();
        let mut crumbs = vec![Crumb::new(demo.page.clone(), page_label).siblings(page_siblings)];
        if let (true, Some(order)) = (on_orders, selected.clone()) {
            let label = order_label(&order);
            crumbs.push(
                Crumb::new(order, label).siblings(
                    ORDERS
                        .iter()
                        .map(|(n, _)| CrumbItem::new(format!("o-{n}"), format!("Order {n}")))
                        .collect(),
                ),
            );
        }
        let views = (on_orders && selected.is_some()).then(|| {
            RecordViews::new(
                ("views", ix),
                vec![
                    RecordView::new("overview", "Overview"),
                    RecordView::new("items", "Items"),
                    RecordView::new("shipping", "Shipping"),
                    RecordView::new("notes", "Notes"),
                ],
            )
            .selected(demo.view.clone())
            .on_select(cx.listener(move |this, id: &SharedString, _, cx| {
                this.demos[ix].view = id.clone();
                cx.notify();
            }))
        });
        let content = if on_orders {
            self.orders(ix, cx).into_any_element()
        } else {
            div()
                .p(tokens(cx).metrics.padding)
                .child(empty_state(
                    "Nothing here yet",
                    "Pick Orders to see a list with its detail.",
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
                        if level == 0 {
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
            .when_some(views, AppFrame::views)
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
            .nav(pages(), footer())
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
                .child(div().type_label().child(format!("Order {n}")))
                .child(div().type_caption().text_color(r.muted).child(customer))
        });
        let list = scroll_area(("orders-list", ix)).children(rows);
        let detail = selected.map(|order| {
            let customer = ORDERS
                .iter()
                .find(|(n, _)| format!("o-{n}") == order.as_ref())
                .map_or("", |(_, c)| c);
            div()
                .flex()
                .flex_col()
                .gap(t.metrics.gap)
                .p(t.metrics.padding)
                .child(page_heading(order_label(&order)))
                .child(facts(
                    [
                        Fact::new("Customer", customer),
                        Fact::new("Items", "3"),
                        Fact::new("Placed", "12 December"),
                    ],
                    cx,
                ))
                .child(section_header("Items", Some("3".into()), cx))
        });
        ListDetail::new(("orders", ix), &self.demos[ix].orders, list)
            .detail(detail)
            .empty(div().p(t.metrics.padding).child(empty_state(
                "No order selected",
                "Pick an order to see it here.",
                cx,
            )))
    }
}

fn order_label(id: &str) -> String {
    format!("Order {}", id.trim_start_matches("o-"))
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
                .border_color(r.border)
                .overflow_hidden()
                .child(frame)
        };
        let section = |title: &'static str| div().pt(space::S8).type_heading().child(title);
        let expanded = boxed(self.frame(0, cx), None, px(420.));
        let medium = boxed(self.frame(1, cx), Some(px(520.)), px(580.));
        let compact = boxed(self.frame(2, cx), Some(px(360.)), px(580.));
        let column = |title: &'static str, frame: gpui::Div| {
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
                .child(page_heading("Window chrome"))
                .child(section("Expanded"))
                .child(expanded)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(t.metrics.gap)
                        .child(column("Medium, narrow", medium))
                        .child(column("Compact", compact)),
                ),
        )
    }
}

/// The gallery itself in a frame (`--chrome`): its pages in the sidebar, the page as
/// a breadcrumb that switches it.
pub fn framed(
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
                    Crumb::new("gallery", "Gallery"),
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
