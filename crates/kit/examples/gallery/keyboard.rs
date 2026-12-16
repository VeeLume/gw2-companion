//! The keyboard page: a list as one Tab stop with the keyboard's focus ring on a row,
//! controls to Tab through, a menu whose shortcuts come from the registry, and the
//! Keyboard shortcuts page built from the registry. Ctrl+K opens the command palette
//! (pages, orders, actions), Ctrl+/ the shortcuts page, F6 moves between regions.
//!
//! Once drawn, the page moves into the list with the keyboard (so a snapshot shows
//! the ring); `--open palette` then opens the palette, with two items used before.

use std::time::Duration;

use veelume_kit::dev::DevFlags;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyView, App, Context, Entity, FocusHandle, Keystroke, Window, actions, div, px,
};
use veelume_kit::keyboard::{
    self, OpenPalette, PaletteItem, Shortcut, add_palette_source, note_recent, shortcut_for,
};
use veelume_kit::overlay::{Menu, MenuButton, MenuItem, Toast};
use veelume_kit::parts::{
    Button, ButtonVariant, ListRow, RowList, Segmented, SegmentedOption, Switch, TypeScale as _,
    card, page, page_heading, section_header,
};
use veelume_kit::{space, tokens};

actions!(
    gallery_orders,
    [NewOrder, DuplicateOrder, RenameOrder, ArchiveOrder]
);

/// The page's view, kept in the window's element state while the page shows.
pub fn page_view(window: &mut Window, cx: &mut App) -> Entity<KeyboardPage> {
    window.use_keyed_state("keyboard-page", cx, KeyboardPage::new)
}

const ORDERS: [(u32, &str, &str); 6] = [
    (41, "Oak table", "Marten Visser"),
    (42, "Walnut shelf", "Ines Okafor"),
    (43, "Birch stool", "Marten Visser"),
    (44, "Cherry desk", "Lotte de Boer"),
    (45, "Maple bench", "Ines Okafor"),
    (46, "Ash wardrobe", "Pieter Jansen"),
];

const PAGES: [(&str, &str); 7] = [
    ("parts", "Parts"),
    ("icons", "Icons"),
    ("data", "Data"),
    ("overlays", "Overlays"),
    ("settings", "Settings"),
    ("chrome", "Chrome"),
    ("keyboard", "Keyboard"),
];

pub struct KeyboardPage {
    list_focus: FocusHandle,
    selected: Option<usize>,
    tray: bool,
    density: u8,
    shortcuts: AnyView,
}

impl KeyboardPage {
    fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        register(cx);
        let open = DevFlags::from_args(std::env::args().skip(1))
            .value_of("--open")
            .map(str::to_owned);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            this.update_in(cx, |this, window, cx| this.start(open, window, cx))
                .ok();
        })
        .detach();
        Self {
            list_focus: cx.focus_handle(),
            selected: Some(0),
            tray: true,
            density: 0,
            shortcuts: keyboard::shortcuts_view(window, cx),
        }
    }

    /// Move into the list as the keyboard does, then open what `--open` names.
    fn start(&mut self, open: Option<String>, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.list_focus.focus(window, cx);
        // Keys draw the window as they go: press them once this update is over.
        window.defer(cx, move |window, cx| {
            for key in ["down", "down"] {
                window.dispatch_keystroke(Keystroke::parse(key).expect("a key"), cx);
            }
            match open.as_deref() {
                Some("palette") => {
                    note_recent("order:44", cx);
                    note_recent("page:data", cx);
                    keyboard::open_palette(window, cx);
                }
                Some(other) => eprintln!("--open {other}: no such thing on this page"),
                None => {}
            }
        });
    }
}

/// The gallery's own shortcuts and palette items, once per run.
fn register(cx: &mut App) {
    if shortcut_for(&NewOrder, cx).is_some() {
        return;
    }
    keyboard::bind(
        [
            Shortcut::new(NewOrder, "ctrl-n", "New order")
                .group("Orders")
                .description("Start an order for a customer."),
            Shortcut::new(DuplicateOrder, "ctrl-d", "Duplicate the order")
                .group("Orders")
                .context("OrderList"),
            Shortcut::new(RenameOrder, "f2", "Rename the order")
                .group("Orders")
                .context("OrderList"),
            Shortcut::new(ArchiveOrder, "ctrl-e", "Archive the order")
                .group("Orders")
                .context("OrderList")
                .description("Move it out of the open orders; it stays searchable."),
        ],
        cx,
    );
    keyboard::on_window_action::<NewOrder>(|window, cx| ran("New order", window, cx), cx);
    add_palette_source(
        |_, _| {
            PAGES
                .iter()
                .map(|(id, label)| {
                    PaletteItem::page(*id, *label, move |window, cx| ran(label, window, cx))
                })
                .chain(ORDERS.iter().map(|(id, item, customer)| {
                    PaletteItem::new(
                        "Order",
                        format!("order:{id}"),
                        format!("{item} for {customer}"),
                        move |window, cx| ran(item, window, cx),
                    )
                    .detail(format!("Order {id}"))
                    .keywords([customer.to_string()])
                }))
                .collect()
        },
        cx,
    );
}

/// What a palette item or a shortcut did, said in a toast.
fn ran(what: &str, window: &mut Window, cx: &mut App) {
    Toast::new(format!("{what} chosen")).show(window, cx);
}

impl Render for KeyboardPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let rows: Vec<ListRow> = ORDERS
            .iter()
            .map(|(id, item, customer)| {
                ListRow::new(("order", *id as usize), *item)
                    .detail(*customer)
                    .chevron(true)
            })
            .collect();
        let list = RowList::new("orders", rows)
            .label("Open orders")
            .track_focus(&self.list_focus)
            .selected(self.selected)
            .on_select(cx.listener(|this, row: &usize, _, cx| {
                this.selected = Some(*row);
                cx.notify();
            }))
            .on_open(cx.listener(|_, row: &usize, window, cx| {
                ran(ORDERS[*row].1, window, cx);
            }));
        let menu = MenuButton::new("order-menu", "Order", |_, cx| {
            Menu::new()
                .item(MenuItem::new("New order").shortcut_for(&NewOrder, cx))
                .item(MenuItem::new("Duplicate").shortcut_for(&DuplicateOrder, cx))
                .item(MenuItem::new("Rename").shortcut_for(&RenameOrder, cx))
                .item(MenuItem::new("Search everything").shortcut_for(&OpenPalette, cx))
                .item(
                    MenuItem::new("Archive")
                        .shortcut_for(&ArchiveOrder, cx)
                        .destructive(),
                )
        });
        let controls = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::S12)
            .child(
                Button::new("kb-save", "Save order")
                    .on_click(|_, window, cx| ran("Save order", window, cx)),
            )
            .child(
                Button::new("kb-discard", "Discard changes")
                    .variant(ButtonVariant::Outline)
                    .on_click(|_, window, cx| ran("Discard changes", window, cx)),
            )
            .child(
                Segmented::new(
                    "kb-density",
                    vec![
                        SegmentedOption::new(0u8, "Compact"),
                        SegmentedOption::new(1u8, "Comfortable"),
                    ],
                    self.density,
                )
                .on_change(cx.listener(|this, value: &u8, _, cx| {
                    this.density = *value;
                    cx.notify();
                })),
            )
            .child(Switch::new("kb-tray", self.tray).on_change(cx.listener(
                |this, on: &bool, _, cx| {
                    this.tray = *on;
                    cx.notify();
                },
            )))
            .child(menu);
        let hint = |text: &'static str| {
            div()
                .type_caption()
                .text_color(t.color.role.muted)
                .child(text)
        };
        page(cx)
            .child(page_heading("Keyboard"))
            .child(
                card(cx)
                    .flex()
                    .flex_col()
                    .gap(space::S12)
                    .child(section_header("Open orders", Some("6".into()), cx))
                    .child(hint(
                        "One Tab stop: arrows, Home and End move, a letter jumps, Space selects, Enter opens.",
                    ))
                    .child(
                        div()
                            .key_context("OrderList")
                            .on_action(cx.listener(|_, _: &DuplicateOrder, window, cx| {
                                ran("Duplicate the order", window, cx)
                            }))
                            .on_action(cx.listener(|_, _: &RenameOrder, window, cx| {
                                ran("Rename the order", window, cx)
                            }))
                            .on_action(cx.listener(|_, _: &ArchiveOrder, window, cx| {
                                ran("Archive the order", window, cx)
                            }))
                            .child(list),
                    ),
            )
            .child(
                card(cx)
                    .flex()
                    .flex_col()
                    .gap(space::S12)
                    .child(section_header("Controls", None, cx))
                    .child(hint(
                        "Each takes focus by Tab and acts on Enter or Space; a click leaves focus where it was.",
                    ))
                    .child(controls),
            )
            .child(
                card(cx)
                    .flex()
                    .flex_col()
                    .gap(space::S8)
                    .child(section_header("Keyboard shortcuts", None, cx))
                    .child(hint("The settings page the registry builds. Ctrl+/ opens it anywhere."))
                    .child(
                        div()
                            .h(px(520.))
                            .rounded(t.radius_surface)
                            .border_1()
                            .border_color(t.color.role.divider)
                            .overflow_hidden()
                            .child(self.shortcuts.clone()),
                    ),
            )
    }
}
