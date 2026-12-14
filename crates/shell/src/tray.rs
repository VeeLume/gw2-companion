//! The tray icon: left click shows the window, the menu offers Show and Quit.
//!
//! tray-icon delivers its events on the main thread from its own window procedure,
//! outside GPUI; they are forwarded as [`Command`]s into the shell's command loop.

use futures::channel::mpsc::UnboundedSender;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::Command;

pub fn install(
    name: &str,
    icon_png: &[u8],
    commands: UnboundedSender<Command>,
) -> anyhow::Result<TrayIcon> {
    let image = image::load_from_memory(icon_png)?.into_rgba8();
    let (width, height) = image.dimensions();
    let icon = tray_icon::Icon::from_rgba(image.into_raw(), width, height)?;

    let show = MenuItem::with_id("show", format!("Show {name}"), true, None);
    let quit = MenuItem::with_id("quit", "Quit", true, None);
    let menu = Menu::with_items(&[&show, &PredefinedMenuItem::separator(), &quit])?;

    let to_menu = commands.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        let command = match event.id.as_ref() {
            "show" => Command::Show,
            "quit" => Command::Quit,
            _ => return,
        };
        let _ = to_menu.unbounded_send(command);
    })));
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        let show = matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            }
        );
        if show {
            let _ = commands.unbounded_send(Command::Show);
        }
    }));

    Ok(TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip(name)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?)
}
