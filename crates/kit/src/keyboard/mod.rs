//! The keyboard: every action reachable without the mouse, under one set of rules.
//!
//! - Focus shows as a 2 px ring in the focus colour just outside the control, only
//!   when focus came from the keyboard ([`focus_visible`], [`FocusRing`]). The kit's
//!   buttons, segmented controls, switches, nav items and list rows take focus and act
//!   on Enter and Space.
//! - F6 and Shift+F6 move between the window's regions (title bar, sidebar, main
//!   content, detail pane, toasts; [`Region`]).
//! - A list or a table is one Tab stop: arrows, Home and End, Page Up and Page Down
//!   move, typing finds a row by its first letters, Enter opens and Space selects
//!   ([`ListNav`]).
//! - Shortcuts are registered by name ([`Shortcut`], [`bind`]) with a default
//!   keystroke, a group and a description; a clash in the same context is refused.
//!   Menus, tooltips, the palette and the shortcuts page read the keys from the
//!   registry, written the Windows way (`Ctrl+Shift+K`).
//! - Ctrl+K opens the command palette over pages, records and actions
//!   ([`open_palette`]); Ctrl+/ opens the Keyboard shortcuts page
//!   ([`ShortcutsPage`]).
//!
//! [`init`] (run by [`crate::init`]) registers the kit's own shortcuts.

mod focus;
mod keys;
mod list_nav;
mod palette;
mod region;
mod registry;
mod shortcuts_page;

#[cfg(test)]
mod tests;

pub use focus::{FocusRing, RING_GAP, RING_WIDTH, focus_visible, note_pointer, part_focus};
pub use keys::{KeyNames, binding_keys, keystroke_keys, keystroke_text};
pub use list_nav::{ListKey, ListNav, TYPE_AHEAD_PAUSE};
pub use palette::{
    ACTION, PAGE, PaletteItem, RECENT_COUNT, add_palette_source, note_recent, open_palette,
    palette_items, rank, recent_items,
};
pub use region::{
    Region, RegionExt, cycle_region, focus_region, focused_region, next_region, showing_regions,
};
pub(crate) use registry::rename_default;
pub use registry::{
    GENERAL, Shortcut, ShortcutError, bind, group_title, register, rename, reword, shortcut_for,
    shortcut_text, shortcuts, tooltip, tooltip_for,
};
pub use shortcuts_page::{
    SHORTCUTS_PAGE, ShortcutsPage, shortcut_groups, shortcuts_category, shortcuts_view,
};

use std::rc::Rc;

use crate::gpui::component::kbd::Kbd;
use crate::gpui::prelude::*;
use crate::gpui::{Action, AnyWindowHandle, App, Div, Global, SharedString, Window, actions, div};
use crate::l10n::kt;
use crate::space;

actions!(
    kit,
    [
        /// Move focus to the next region of the window (F6).
        NextRegion,
        /// Move focus to the region before (Shift+F6).
        PreviousRegion,
        /// Open the command palette (Ctrl+K).
        OpenPalette,
        /// Open the Keyboard shortcuts page (Ctrl+/).
        OpenShortcuts,
    ]
);

/// The group of the kit's own shortcuts. The shortcuts page shows it in the locale's
/// words ([`group_title`]).
// l10n: literal (a key; shown through the catalogue)
pub const NAVIGATION: &str = "Navigation";

/// The kit's shortcuts' names and descriptions in the current locale.
fn kit_shortcut_words(cx: &App) -> [(Box<dyn Action>, String, String); 4] {
    [
        (
            Box::new(OpenPalette),
            kt!(cx, "kit-shortcut-palette"),
            kt!(cx, "kit-shortcut-palette-description"),
        ),
        (
            Box::new(OpenShortcuts),
            kt!(cx, "kit-shortcut-shortcuts"),
            kt!(cx, "kit-shortcut-shortcuts-description"),
        ),
        (
            Box::new(NextRegion),
            kt!(cx, "kit-shortcut-next-region"),
            kt!(cx, "kit-shortcut-next-region-description"),
        ),
        (
            Box::new(PreviousRegion),
            kt!(cx, "kit-shortcut-previous-region"),
            kt!(cx, "kit-shortcut-previous-region-description"),
        ),
    ]
}

/// Register the kit's shortcuts. Run by [`crate::init`].
pub fn init(cx: &mut App) {
    let [palette, shortcuts, next, previous] = kit_shortcut_words(cx);
    bind(
        [
            Shortcut::new(OpenPalette, "ctrl-k", palette.1)
                .group(GENERAL)
                .description(palette.2),
            Shortcut::new(OpenShortcuts, "ctrl-/", shortcuts.1)
                .group(GENERAL)
                .description(shortcuts.2),
            Shortcut::new(NextRegion, "f6", next.1)
                .group(NAVIGATION)
                .description(next.2)
                .palette(false),
            Shortcut::new(PreviousRegion, "shift-f6", previous.1)
                .group(NAVIGATION)
                .description(previous.2)
                .palette(false),
        ],
        cx,
    );
    // Key caps follow the keyboard layout: redraw when it changes.
    cx.on_keyboard_layout_change(|cx| cx.refresh_windows())
        .detach();
    // Their names follow the locale.
    crate::l10n::observe_app(cx, |cx| {
        for (action, name, description) in kit_shortcut_words(cx) {
            rename(action.as_ref(), name, Some(description.into()), cx);
        }
    })
    .detach();
    // Window-wide actions run in the window the key was pressed in: an interceptor
    // notes which, before the key's dispatch.
    cx.intercept_keystrokes(|_, window, cx| {
        cx.set_global(KeyWindow(Some(window.window_handle())));
    })
    .detach();
    // Focus a key moved (Tab, an arrow in a list) came from the keyboard.
    cx.observe_keystrokes(|_, window, cx| {
        focus::sync_focus_origin(window, cx);
    })
    .detach();
    on_window_action::<NextRegion>(
        |window, cx| {
            cycle_region(false, window, cx);
        },
        cx,
    );
    on_window_action::<PreviousRegion>(
        |window, cx| {
            cycle_region(true, window, cx);
        },
        cx,
    );
    on_window_action::<OpenPalette>(open_palette, cx);
    on_window_action::<OpenShortcuts>(open_shortcuts, cx);
}

/// The window the last key went to, or an action was run in.
#[derive(Default)]
struct KeyWindow(Option<AnyWindowHandle>);

impl Global for KeyWindow {}

/// Run `f` in the window an `A` was dispatched in, when nothing on the focus path
/// handled it: the way the kit's window-wide shortcuts (F6, Ctrl+K) work wherever
/// focus is, or with nothing focused.
pub fn on_window_action<A: Action>(f: impl Fn(&mut Window, &mut App) + 'static, cx: &mut App) {
    let f = Rc::new(f);
    cx.on_action(move |_: &A, cx| {
        let handle = cx
            .try_global::<KeyWindow>()
            .and_then(|k| k.0)
            .or_else(|| cx.active_window());
        let Some(handle) = handle else { return };
        let f = f.clone();
        // The window is busy with the dispatch: act once it is over.
        cx.defer(move |cx| {
            handle.update(cx, |_, window, cx| f(window, cx)).ok();
        });
    });
}

/// Dispatch `action` in `window` where focus is, as its shortcut would (the palette
/// runs actions this way; so may a button that stands for a shortcut).
pub fn run_action(action: &dyn Action, window: &mut Window, cx: &mut App) {
    cx.set_global(KeyWindow(Some(window.window_handle())));
    window.dispatch_action(action.boxed_clone(), cx);
}

type Opener = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
struct ShortcutsOpener(Option<Opener>);

impl Global for ShortcutsOpener {}

/// What Ctrl+/ does: by default the shortcuts page opens in a side sheet; an app whose
/// settings list the page ([`shortcuts_category`]) goes there instead.
pub fn set_shortcuts_opener(f: impl Fn(&mut Window, &mut App) + 'static, cx: &mut App) {
    cx.set_global(ShortcutsOpener(Some(Rc::new(f))));
}

/// Open the Keyboard shortcuts page: where [`set_shortcuts_opener`] says, else in a
/// side sheet.
pub fn open_shortcuts(window: &mut Window, cx: &mut App) {
    if let Some(open) = cx.try_global::<ShortcutsOpener>().and_then(|o| o.0.clone()) {
        open(window, cx);
        return;
    }
    // The sheet carries the title: the page draws none of its own.
    let view: crate::gpui::AnyView = cx
        .new(|cx| ShortcutsPage::new(window, cx).without_title())
        .into();
    crate::overlay::Sheet::new(kt!(cx, "kit-shortcuts-title"))
        .width(crate::gpui::px(480.))
        .content(move |_, _| view.clone())
        .open(window, cx);
}

/// Keystrokes as key caps, one cap per key, strokes of a sequence side by side:
/// [`binding_keys`]'s output, drawn with gpui-component's `Kbd`.
pub fn key_caps(strokes: &[Vec<SharedString>]) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(space::S8)
        .children(strokes.iter().map(|keys| {
            div()
                .flex()
                .items_center()
                .gap(space::S2)
                .children(keys.iter().map(|key| Kbd::label(key.clone()).outline()))
        }))
}
