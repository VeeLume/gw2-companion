//! The overlays page: a button for each overlay, a list renamed in place with a
//! stepper in each row and a context menu, both delete guards, a toast with Undo,
//! an edit popover and a dialog whose save can be refused.
//!
//! `--open menu|context|popover|dialog|refused|confirm|sheet|toast|rename` opens one
//! once the page has drawn, so a snapshot shows it open (`refused` presses the
//! dialog's save with no name, `rename` starts renaming the list in place).

use std::time::Duration;

use veelume_kit::dev::DevFlags;
use veelume_kit::format::Format;
use veelume_kit::gpui::component::input::InputState;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    self, App, Context, Entity, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput,
    SharedString, Window, div,
};
use veelume_kit::overlay::{
    AfterPress, Dialog, Emphasis, Guard, Menu, MenuButton, MenuItem, OverlayAction, PopoverButton,
    Removal, Sheet, Toast, context_menu,
};
use veelume_kit::parts::{
    Button, EditableText, EditableTextEvent, Fact, PageWidth, Stepper, TextField, TextRole, Tone,
    TypeScale as _, badge, facts, page_heading, page_of, section, status_text,
};
use veelume_kit::{space, tokens};

/// The page's view, kept in the window's element state while the page shows.
pub fn page_view(window: &mut Window, cx: &mut App) -> Entity<OverlaysPage> {
    window.use_keyed_state("overlays-page", cx, OverlaysPage::new)
}

#[derive(Clone)]
struct Order {
    id: u32,
    name: SharedString,
    quantity: i64,
    gone: bool,
    pinned: bool,
    focus: FocusHandle,
}

pub struct OverlaysPage {
    orders: Vec<Order>,
    show_archived: bool,
    compact_rows: bool,
    note: Option<SharedString>,
    /// The list's name, renamed in place.
    list_name: Entity<EditableText>,
    /// The New list dialog's field, and why its save was refused.
    new_list: Entity<InputState>,
    new_list_error: Option<SharedString>,
    /// The edit popover's stepper value until Apply.
    draft: i64,
    menu_focus: FocusHandle,
    popover_focus: FocusHandle,
}

/// Order 42's quantity is what the edit popover sets.
const POPOVER_ORDER: u32 = 42;

impl OverlaysPage {
    fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let orders = [
            (41, "Oak planks", 40),
            (42, "Brass hinges", 200),
            (43, "Linseed oil, litres", 12),
        ]
        .into_iter()
        .map(|(id, name, quantity)| Order {
            id,
            name: name.into(),
            quantity,
            gone: false,
            pinned: false,
            focus: cx.focus_handle(),
        })
        .collect();
        let open = DevFlags::from_args(std::env::args().skip(1))
            .value_of("--open")
            .map(str::to_owned);
        if let Some(open) = open {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                this.update_in(cx, |this, window, cx| this.open(&open, window, cx))
                    .ok();
            })
            .detach();
        }
        let list_name =
            cx.new(|cx| EditableText::new("Workshop restock", cx).role(TextRole::Heading));
        cx.subscribe(&list_name, |this, _, event: &EditableTextEvent, cx| {
            let EditableTextEvent::Saved(name) = event;
            this.note = Some(format!("The list is now called {name}.").into());
            cx.notify();
        })
        .detach();
        Self {
            orders,
            show_archived: false,
            compact_rows: true,
            note: None,
            list_name,
            new_list: cx.new(|cx| InputState::new(window, cx).placeholder("Spring restock")),
            new_list_error: None,
            draft: 200,
            menu_focus: cx.focus_handle(),
            popover_focus: cx.focus_handle(),
        }
    }

    /// Open the overlay `--open` names, the way a user would reach it.
    fn open(&mut self, which: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        match which {
            // Keys go in after this update: they reach this view again.
            "menu" => {
                self.menu_focus.focus(window, cx);
                window.defer(cx, |window, cx| press(window, cx, "enter"));
            }
            "popover" => {
                self.popover_focus.focus(window, cx);
                window.defer(cx, |window, cx| press(window, cx, "enter"));
            }
            "context" => {
                if let Some(order) = self.orders.first() {
                    order.focus.focus(window, cx);
                    window.defer(cx, |window, cx| press(window, cx, "shift-f10"));
                }
            }
            "dialog" => self.new_list_dialog(cx).open(window, cx),
            "refused" => {
                self.new_list_dialog(cx).open(window, cx);
                let this = cx.entity().downgrade();
                window.defer(cx, move |window, cx| {
                    this.update(cx, |p, cx| p.create_list(window, cx)).ok();
                });
            }
            "rename" => self.list_name.update(cx, |name, cx| name.edit(window, cx)),
            "confirm" => self.delete_all(window, cx),
            "sheet" => self.details_sheet().open(window, cx),
            "toast" => {
                if let Some(id) = self.orders.first().map(|o| o.id) {
                    self.delete_order(id, Guard::Undo, window, cx);
                }
            }
            other => eprintln!("--open {other}: no such overlay"),
        }
    }

    /// Create the list the dialog names: refused, and the dialog kept open, while the
    /// name is empty.
    fn create_list(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> AfterPress {
        let name = self.new_list.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.new_list_error = Some("Enter a name for the list.".into());
            cx.notify();
            return AfterPress::StayOpen;
        }
        self.new_list_error = None;
        self.note = Some(format!("{name} created.").into());
        self.new_list
            .update(cx, |field, cx| field.set_value("", window, cx));
        cx.notify();
        AfterPress::Close
    }

    /// A dialog keeps its anatomy: title, sentence, the field, the button row. Its
    /// save checks the name and keeps the dialog open when it refuses.
    fn new_list_dialog(&self, cx: &mut Context<'_, Self>) -> Dialog {
        let field = self.new_list.clone();
        let page = cx.entity().downgrade();
        let shown = page.clone();
        Dialog::new("New list")
            .body("A list keeps the orders for one restock together.")
            .content(move |_, cx| {
                let error = shown
                    .upgrade()
                    .and_then(|p| p.read(cx).new_list_error.clone());
                div()
                    .flex()
                    .flex_col()
                    .gap(space::S4)
                    .child(TextField::new(&field).invalid(error.is_some()))
                    .children(error.map(|e| status_text(Tone::Bad, e, cx)))
            })
            .action(OverlayAction::new("Discard", Emphasis::Secondary))
            .action(
                OverlayAction::new("Create list", Emphasis::Primary).on_submit(
                    move |window, cx| {
                        page.update(cx, |p, cx| p.create_list(window, cx))
                            .unwrap_or(AfterPress::Close)
                    },
                ),
            )
    }

    /// An edit popover: the stepper at its natural width and one Apply on its line;
    /// Enter applies, Esc or a click outside drops the draft.
    fn quantity_popover(&self, cx: &mut Context<'_, Self>) -> PopoverButton {
        let this = cx.entity().downgrade();
        let (shown, apply, cancel) = (this.clone(), this.clone(), this);
        PopoverButton::new("quantity", "Change quantity")
            .content(move |_, cx| {
                let draft = shown.upgrade().map_or(0, |p| p.read(cx).draft);
                let shown = shown.clone();
                Stepper::new("quantity-stepper", draft)
                    .range(0, 9999)
                    .step(10)
                    .label("Quantity")
                    .on_change(move |value, _, cx| {
                        shown
                            .update(cx, |p, cx| {
                                p.draft = *value;
                                cx.notify();
                            })
                            .ok();
                    })
            })
            .confirm(
                OverlayAction::new("Apply", Emphasis::Primary).on_press(move |_, cx| {
                    apply
                        .update(cx, |p, cx| {
                            let draft = p.draft;
                            p.set_quantity(POPOVER_ORDER, draft, cx);
                        })
                        .ok();
                }),
            )
            .on_cancel(move |_, cx| {
                cancel
                    .update(cx, |p, cx| {
                        p.draft = p.quantity_of(POPOVER_ORDER);
                        cx.notify();
                    })
                    .ok();
            })
            .track_focus(&self.popover_focus)
    }

    fn quantity_of(&self, id: u32) -> i64 {
        self.orders
            .iter()
            .find(|o| o.id == id)
            .map_or(0, |o| o.quantity)
    }

    fn set_quantity(&mut self, id: u32, quantity: i64, cx: &mut Context<'_, Self>) {
        if let Some(order) = self.orders.iter_mut().find(|o| o.id == id) {
            order.quantity = quantity;
            let count = Format::of(cx).count(quantity).text;
            self.note = Some(format!("Order {id} now asks for {count}.").into());
        }
        if id == POPOVER_ORDER {
            self.draft = quantity;
        }
        cx.notify();
    }

    fn details_sheet(&self) -> Sheet {
        Sheet::new("Order 42").content(|_, cx| {
            div()
                .flex()
                .flex_col()
                .gap(space::S16)
                .child(facts(
                    [
                        Fact::new("Item", "Brass hinges"),
                        Fact::new("Quantity", "200"),
                        Fact::new("Supplier", "Northwind Hardware"),
                    ],
                    cx,
                ))
                .child(
                    div()
                        .type_body()
                        .text_color(tokens(cx).color.role.muted)
                        .child("The side sheet leaves the list beside it usable."),
                )
        })
    }

    fn set_gone(&mut self, id: u32, gone: bool, cx: &mut Context<'_, Self>) {
        if let Some(order) = self.orders.iter_mut().find(|o| o.id == id) {
            order.gone = gone;
        }
        cx.notify();
    }

    fn delete_order(
        &mut self,
        id: u32,
        guard: Guard,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let this = cx.entity().downgrade();
        let (hide, show, commit) = (this.clone(), this.clone(), this);
        Removal::new(format!("Delete order {id}"), format!("Order {id} deleted"))
            .consequence("Its place in the queue is lost.")
            .keep("Keep the order")
            .on_remove(move |_, cx| {
                hide.update(cx, |p, cx| p.set_gone(id, true, cx)).ok();
            })
            .on_restore(move |_, cx| {
                show.update(cx, |p, cx| {
                    p.set_gone(id, false, cx);
                    p.note = Some(format!("Order {id} is back.").into());
                })
                .ok();
            })
            .on_commit(move |_, cx| {
                commit
                    .update(cx, |p, cx| {
                        p.orders.retain(|o| o.id != id);
                        p.note = Some(format!("Order {id} removed for good.").into());
                        cx.notify();
                    })
                    .ok();
            })
            .run(guard, window, cx);
    }

    fn delete_all(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let ids: Vec<u32> = self
            .orders
            .iter()
            .filter(|o| !o.gone)
            .map(|o| o.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let count = ids.len();
        let this = cx.entity().downgrade();
        let (hide, commit) = (this.clone(), this);
        let hidden = ids.clone();
        let (action, done, keep) = if count == 1 {
            (
                "Delete 1 order".to_string(),
                "1 order deleted".to_string(),
                "Keep it",
            )
        } else {
            (
                format!("Delete {count} orders"),
                format!("{count} orders deleted"),
                "Keep them",
            )
        };
        Removal::new(action, done)
            .consequence("Their places in the queue are lost, and this cannot be undone.")
            .keep(keep)
            .on_remove(move |_, cx| {
                hide.update(cx, |p, cx| {
                    for id in &hidden {
                        p.set_gone(*id, true, cx);
                    }
                })
                .ok();
            })
            .on_commit(move |_, cx| {
                commit
                    .update(cx, |p, cx| {
                        p.orders.retain(|o| !ids.contains(&o.id));
                        p.note = Some("Every order removed for good.".into());
                        cx.notify();
                    })
                    .ok();
            })
            .run(Guard::Confirm, window, cx);
    }

    fn view_menu(&self, cx: &mut Context<'_, Self>) -> MenuButton {
        let this = cx.entity().downgrade();
        let (show, rows) = (self.show_archived, self.compact_rows);
        let name = self.list_name.downgrade();
        MenuButton::new("view-menu", "View", move |_, _| {
            let (a, b, c) = (this.clone(), this.clone(), this.clone());
            let name = name.clone();
            Menu::new()
                .item(
                    MenuItem::new("Show archived")
                        .toggle(show)
                        .shortcut("Ctrl+H")
                        .on_select(move |_, cx| {
                            a.update(cx, |p, cx| {
                                p.show_archived = !p.show_archived;
                                cx.notify();
                            })
                            .ok();
                        }),
                )
                .item(
                    MenuItem::new("Compact rows")
                        .toggle(rows)
                        .on_select(move |_, cx| {
                            b.update(cx, |p, cx| {
                                p.compact_rows = !p.compact_rows;
                                cx.notify();
                            })
                            .ok();
                        }),
                )
                .item(
                    MenuItem::new("Clear the list")
                        .destructive()
                        .on_select(move |window, cx| {
                            c.update(cx, |p, cx| p.delete_all(window, cx)).ok();
                        }),
                )
                .separator()
                .item(
                    // Rename happens on the name itself, not in a dialog.
                    MenuItem::new("Rename list")
                        .shortcut("F2")
                        .on_select(move |window, cx| {
                            name.update(cx, |name, cx| name.edit(window, cx)).ok();
                        }),
                )
        })
        .track_focus(&self.menu_focus)
    }

    fn order_row(
        &self,
        order: &Order,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> gpui::AnyElement {
        let t = tokens(cx);
        let role = t.color.role;
        let id = order.id;
        let this = cx.entity().downgrade();
        let pinned = order.pinned;
        let focused = order.focus.is_focused(window);
        let row = div()
            .id(("order", id as usize))
            .track_focus(&order.focus)
            .flex()
            .items_center()
            .gap(space::S8)
            .h(t.metrics.list_row)
            .px(space::S8)
            .rounded(t.radius_control)
            .when(focused, |d| d.bg(role.hover))
            .hover(|s| s.bg(role.hover))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .type_body()
                    .child(order.name.clone()),
            )
            // The quantity is edited in the row: its stepper sits here.
            .child(
                Stepper::new(("order-quantity", id as usize), order.quantity)
                    .range(0, 9999)
                    .step(10)
                    .label("Quantity")
                    .on_change(cx.listener(move |p, value: &i64, _, cx| {
                        p.set_quantity(id, *value, cx);
                    })),
            )
            .child(
                Button::new(("delete", id as usize), "Delete")
                    .variant(Emphasis::Secondary.variant())
                    .on_click(cx.listener(move |p, _, window, cx| {
                        p.delete_order(id, Guard::Undo, window, cx)
                    })),
            );
        context_menu(row, window, move |_, _| {
            let (a, b, c) = (this.clone(), this.clone(), this.clone());
            Menu::new()
                .item(MenuItem::new("Open").shortcut("Enter"))
                .item(MenuItem::new("Duplicate").shortcut("Ctrl+D"))
                .item(
                    MenuItem::new("Pinned")
                        .toggle(pinned)
                        .on_select(move |_, cx| {
                            a.update(cx, |p, cx| {
                                if let Some(o) = p.orders.iter_mut().find(|o| o.id == id) {
                                    o.pinned = !o.pinned;
                                }
                                cx.notify();
                            })
                            .ok();
                        }),
                )
                .item(
                    MenuItem::new("Delete")
                        .destructive()
                        .shortcut("Del")
                        .on_select(move |window, cx| {
                            b.update(cx, |p, cx| p.delete_order(id, Guard::Undo, window, cx))
                                .ok();
                        }),
                )
                .item(
                    MenuItem::new("Delete, asking first")
                        .destructive()
                        .on_select(move |window, cx| {
                            c.update(cx, |p, cx| p.delete_order(id, Guard::Confirm, window, cx))
                                .ok();
                        }),
                )
        })
    }
}

/// A key pressed and released, as a user would.
fn press(window: &mut Window, cx: &mut App, key: &'static str) {
    let Ok(keystroke) = Keystroke::parse(key) else {
        return;
    };
    window.dispatch_event(
        PlatformInput::KeyDown(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        }),
        cx,
    );
    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
}

impl Render for OverlaysPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let role = t.color.role;
        let visible: Vec<Order> = self.orders.iter().filter(|o| !o.gone).cloned().collect();
        let rows: Vec<_> = visible
            .iter()
            .map(|o| self.order_row(o, window, cx))
            .collect();
        let triggers = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::S8)
            .child(self.view_menu(cx))
            .child(self.quantity_popover(cx))
            .child(
                Button::new("open-dialog", "New list")
                    .variant(Emphasis::Secondary.variant())
                    .on_click(
                        cx.listener(|p, _, window, cx| p.new_list_dialog(cx).open(window, cx)),
                    ),
            )
            .child(
                Button::new("open-sheet", "Show details")
                    .variant(Emphasis::Secondary.variant())
                    .on_click(cx.listener(|p, _, window, cx| p.details_sheet().open(window, cx))),
            )
            .child(
                Button::new("open-toast", "Save settings")
                    .variant(Emphasis::Secondary.variant())
                    .on_click(|_, window, cx| Toast::new("Settings saved").show(window, cx)),
            );
        let count = visible.len();
        // The list is a section: its name (renamed in place) and count over its rows,
        // on the page's ground, no box around it.
        let header = div()
            .flex()
            .items_center()
            .gap(space::S8)
            .h(t.metrics.header.section)
            .child(self.list_name.clone())
            .child(badge(count.to_string(), cx))
            .child(div().flex_1())
            .child(
                Button::new("delete-all", "Delete all")
                    .variant(Emphasis::Destructive.variant())
                    .disabled(count == 0)
                    .on_click(cx.listener(|p, _, window, cx| p.delete_all(window, cx))),
            );
        page_of(PageWidth::Readable, cx)
            .child(page_heading("Overlays"))
            .child(triggers)
            .child(
                section(header, cx)
                    .children(rows)
                    .when(count == 0, |d| {
                        d.child(div().type_body().text_color(role.muted).child("No purchase orders."))
                    }),
            )
            .child(
                div()
                    .type_caption()
                    .text_color(role.muted)
                    .child("Click the list's name, or press F2 on it, to rename it. Right click a row, or focus it and press Shift+F10, for its menu. Ctrl+Alt+T reaches the latest toast."),
            )
            .children(self.note.clone().map(|note| status_text(Tone::Muted, note, cx)))
    }
}
