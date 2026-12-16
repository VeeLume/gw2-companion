//! The overlays page: a button for each overlay, a list with a context menu, both
//! delete guards on a small list, a toast with Undo.
//!
//! `--open menu|context|popover|dialog|confirm|sheet|toast` opens one once the page has
//! drawn, so a snapshot shows it open.

use std::time::Duration;

use veelume_kit::dev::DevFlags;
use veelume_kit::format::Format;
use veelume_kit::gpui::component::button::Button as StepButton;
use veelume_kit::gpui::component::input::InputState;
use veelume_kit::gpui::component::{Disableable as _, Icon as ComponentIcon};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    self, App, Context, Entity, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput,
    SharedString, Window, div,
};
use veelume_kit::overlay::{
    Dialog, Emphasis, Guard, Menu, MenuButton, MenuItem, OverlayAction, PopoverButton, Removal,
    Sheet, Toast, context_menu, overlay_button,
};
use veelume_kit::parts::{
    Fact, Icon, IconWeight, TextField, Tone, TypeScale as _, card, facts, page, page_heading,
    section_header, status_text,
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
    gone: bool,
    pinned: bool,
    focus: FocusHandle,
}

pub struct OverlaysPage {
    orders: Vec<Order>,
    show_archived: bool,
    compact_rows: bool,
    note: Option<SharedString>,
    name: Entity<InputState>,
    /// The quantity the popover sets, and its stepper's value until Apply.
    quantity: u32,
    draft: u32,
    menu_focus: FocusHandle,
    popover_focus: FocusHandle,
}

impl OverlaysPage {
    fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let orders = [
            (41, "Oak planks, 40 boards"),
            (42, "Brass hinges, 200 pieces"),
            (43, "Linseed oil, 12 litres"),
        ]
        .into_iter()
        .map(|(id, name)| Order {
            id,
            name: name.into(),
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
        Self {
            orders,
            show_archived: false,
            compact_rows: true,
            note: None,
            name: cx.new(|cx| InputState::new(window, cx).default_value("Workshop restock")),
            quantity: 200,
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
            "dialog" => self.rename_dialog().open(window, cx),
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

    fn rename_dialog(&self) -> Dialog {
        let name = self.name.clone();
        Dialog::new("Rename list")
            .body("The list keeps its orders.")
            .content(move |_, _| TextField::new(&name))
            .action(OverlayAction::new("Keep the name", Emphasis::Secondary))
            .action(OverlayAction::new("Rename", Emphasis::Primary))
    }

    /// A popover that changes one setting in place: the quantity of an order, with a
    /// stepper.
    fn quantity_popover(&self, cx: &mut Context<'_, Self>) -> PopoverButton {
        let this = cx.entity().downgrade();
        let (shown, keep, apply) = (this.clone(), this.clone(), this.clone());
        PopoverButton::new("quantity", "Change quantity")
            .title("Quantity")
            .body("How many brass hinges order 42 asks for.")
            .content(move |_, cx| {
                let draft = shown.upgrade().map_or(0, |p| p.read(cx).draft);
                let control = tokens(cx).metrics.control;
                let step = |id: &'static str, glyph: Icon, label: &'static str, by: i64| {
                    let this = this.clone();
                    StepButton::new(id)
                        .icon(ComponentIcon::empty().path(glyph.path(IconWeight::Regular)))
                        .outline()
                        .size(control)
                        .tooltip(label)
                        .on_click(move |_, _, cx| {
                            this.update(cx, |p, cx| {
                                p.draft = (i64::from(p.draft) + by).clamp(0, 9999) as u32;
                                cx.notify();
                            })
                            .ok();
                        })
                };
                div()
                    .flex()
                    .items_center()
                    .gap(space::S8)
                    .child(step("less", Icon::Remove, "Ten fewer", -10))
                    .child(
                        div()
                            .flex_1()
                            .text_center()
                            .type_figure()
                            .child(Format::of(cx).count(i64::from(draft)).text),
                    )
                    .child(step("more", Icon::Add, "Ten more", 10))
            })
            .action(
                OverlayAction::new("Keep the quantity", Emphasis::Secondary).on_press(
                    move |_, cx| {
                        keep.update(cx, |p, cx| {
                            p.draft = p.quantity;
                            cx.notify();
                        })
                        .ok();
                    },
                ),
            )
            .action(
                OverlayAction::new("Apply", Emphasis::Primary).on_press(move |_, cx| {
                    apply
                        .update(cx, |p, cx| {
                            p.quantity = p.draft;
                            p.note = Some(format!("Order 42 now asks for {}.", p.quantity).into());
                            cx.notify();
                        })
                        .ok();
                }),
            )
            .track_focus(&self.popover_focus)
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
        let (show, rows, rename) = (self.show_archived, self.compact_rows, self.name.clone());
        MenuButton::new("view-menu", "View", move |_, _| {
            let (a, b, c) = (this.clone(), this.clone(), this.clone());
            let rename = rename.clone();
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
                    MenuItem::new("Rename list")
                        .shortcut("F2")
                        .on_select(move |window, cx| {
                            let name = rename.clone();
                            Dialog::new("Rename list")
                                .content(move |_, _| TextField::new(&name))
                                .action(OverlayAction::new("Keep the name", Emphasis::Secondary))
                                .action(OverlayAction::new("Rename", Emphasis::Primary))
                                .open(window, cx);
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
            .h(t.metrics.table_row)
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
            .child(
                overlay_button(("delete", id as usize), "Delete", Emphasis::Secondary, cx)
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
                overlay_button("open-dialog", "Rename list", Emphasis::Secondary, cx)
                    .on_click(cx.listener(|p, _, window, cx| p.rename_dialog().open(window, cx))),
            )
            .child(
                overlay_button("open-sheet", "Show details", Emphasis::Secondary, cx)
                    .on_click(cx.listener(|p, _, window, cx| p.details_sheet().open(window, cx))),
            )
            .child(
                overlay_button("open-toast", "Save settings", Emphasis::Secondary, cx)
                    .on_click(|_, window, cx| Toast::new("Settings saved").show(window, cx)),
            );
        let count = visible.len();
        page(cx)
            .child(page_heading("Overlays"))
            .child(triggers)
            .child(
                card(cx)
                    .flex()
                    .flex_col()
                    .gap(space::S8)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(section_header("Purchase orders", Some(count.to_string().into()), cx))
                            .child(
                                overlay_button("delete-all", "Delete all", Emphasis::Destructive, cx)
                                    .disabled(count == 0)
                                    .on_click(cx.listener(|p, _, window, cx| p.delete_all(window, cx))),
                            ),
                    )
                    .children(rows)
                    .when(count == 0, |d| {
                        d.child(div().type_body().text_color(role.muted).child("No purchase orders."))
                    }),
            )
            .child(
                div()
                    .type_caption()
                    .text_color(role.muted)
                    .child("Right click a row, or focus it and press Shift+F10, for its menu. Ctrl+Alt+T reaches the latest toast."),
            )
            .children(self.note.clone().map(|note| status_text(Tone::Muted, note, cx)))
    }
}
