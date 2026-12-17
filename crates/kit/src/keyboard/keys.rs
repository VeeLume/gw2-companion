//! Keystrokes as the user reads them, the Windows way: `Ctrl+Shift+K`, `Shift+F6`,
//! `Page Down`. Bindings are written in GPUI's syntax (`ctrl-shift-k`); only the
//! shown text is Windows'.

use std::rc::Rc;

use crate::gpui::{App, Keystroke, PlatformKeyboardMapper, SharedString};
use crate::l10n::{Texts, kt};

/// How keys are named for the user: named keys in the locale's words (Strg, Umschalt,
/// Bild ab in German), and characters as the keyboard layout types them. A binding
/// to `/` is matched by the character GPUI reports, so on a German layout it is the
/// keystroke Shift+7, and is shown so: `Strg+Umschalt+7`.
#[derive(Clone)]
pub struct KeyNames {
    texts: Texts,
    layout: Option<Layout>,
}

/// A keystroke as the layout makes it: its modifiers and the key the character is on.
type Layout = Rc<dyn Fn(&Keystroke) -> (crate::gpui::Modifiers, String)>;

impl KeyNames {
    /// The app's locale and the current keyboard layout.
    pub fn of(cx: &App) -> KeyNames {
        let mapper: Rc<dyn PlatformKeyboardMapper> = cx.keyboard_mapper().clone();
        KeyNames {
            texts: Texts::of(cx),
            layout: Some(Rc::new(move |keystroke: &Keystroke| {
                let mapped = mapper.map_key_equivalent(keystroke.clone(), false);
                (*mapped.modifiers(), mapped.key().to_owned())
            })),
        }
    }

    /// The locale's words with the binding's own characters, whatever the layout: for
    /// tests and text without an `App`.
    pub fn plain(texts: Texts) -> KeyNames {
        KeyNames {
            texts,
            layout: None,
        }
    }

    /// The words they are named in.
    pub fn texts(&self) -> Texts {
        self.texts
    }

    /// The keystroke as the layout makes it: a character typed with Shift shows Shift
    /// and the key it is on (`/` is Shift+7 on a German layout).
    fn on_layout(&self, keystroke: &Keystroke) -> (crate::gpui::Modifiers, String) {
        match &self.layout {
            Some(layout) => layout(keystroke),
            None => (keystroke.modifiers, keystroke.key.clone()),
        }
    }
}

/// The keys of one keystroke as key caps show them, modifiers first in Windows'
/// order (Ctrl, Alt, Shift, Win): `["Ctrl", "Shift", "K"]`, in `names`' words and
/// layout.
pub fn keystroke_keys(keystroke: &Keystroke, names: &KeyNames) -> Vec<SharedString> {
    let (m, key) = names.on_layout(keystroke);
    let mut keys: Vec<SharedString> = Vec::new();
    for (held, name) in [
        (m.function, "fn"),
        (m.control, "ctrl"),
        (m.alt, "alt"),
        (m.shift, "shift"),
        (m.platform, "win"),
    ] {
        if held {
            keys.push(key_name(name, names.texts));
        }
    }
    keys.push(key_name(&key, names.texts));
    keys
}

/// The caps of a binding in GPUI's syntax, one list per keystroke (`ctrl-k ctrl-s` is
/// two). `None` when it does not parse.
pub fn binding_keys(binding: &str, names: &KeyNames) -> Option<Vec<Vec<SharedString>>> {
    binding
        .split_whitespace()
        .map(|stroke| parse(stroke).map(|k| keystroke_keys(&k, names)))
        .collect()
}

/// A binding in GPUI's syntax as Windows writes it: `ctrl-shift-k` is `Ctrl+Shift+K`,
/// a sequence is spaced (`Ctrl+K Ctrl+S`). A binding that does not parse is shown as
/// written.
pub fn keystroke_text(binding: &str, names: &KeyNames) -> SharedString {
    match binding_keys(binding, names) {
        Some(strokes) => strokes
            .iter()
            .map(|keys| {
                keys.iter()
                    .map(SharedString::as_ref)
                    .collect::<Vec<_>>()
                    .join("+")
            })
            .collect::<Vec<_>>()
            .join(" ")
            .into(),
        None => binding.to_string().into(),
    }
}

/// For a binding whose characters the current layout cannot type (a `` ` `` on a
/// layout without one): the same keys where a US layout has them, as this layout
/// reports them (`ctrl-ö` on German for `` ctrl-` ``). `None` when every character
/// can be typed, or off Windows.
pub(crate) fn layout_equivalent(binding: &str, cx: &App) -> Option<String> {
    let strokes: Vec<Keystroke> = binding
        .split_whitespace()
        .map(parse)
        .collect::<Option<_>>()?;
    if strokes.iter().all(|s| typeable(&s.key)) {
        return None;
    }
    let mapper = cx.keyboard_mapper();
    let mapped: Vec<String> = strokes
        .into_iter()
        .map(|stroke| {
            if typeable(&stroke.key) {
                stroke.unparse(crate::gpui::OperatingSystem::Windows)
            } else {
                mapper
                    .map_key_equivalent(stroke, true)
                    .inner()
                    .unparse(crate::gpui::OperatingSystem::Windows)
            }
        })
        .collect();
    let equivalent = mapped.join(" ");
    (equivalent != binding).then_some(equivalent)
}

/// Whether the current keyboard layout has a key for `key`: always for named keys,
/// letters and digits; a sign is asked of Windows.
fn typeable(key: &str) -> bool {
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return true;
    };
    if c.is_ascii_alphanumeric() || !c.is_ascii() {
        return true;
    }
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::VkKeyScanW;
        // SAFETY: a plain query of the thread's keyboard layout.
        let scan = unsafe { VkKeyScanW(c as u16) };
        scan != -1
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// One keystroke in GPUI's syntax, read the same on every platform (no `secondary-`
/// resolution: the kit's bindings name their modifiers).
pub(crate) fn parse(stroke: &str) -> Option<Keystroke> {
    Keystroke::parse_with_os(stroke, crate::gpui::OperatingSystem::Windows).ok()
}

/// A key's name on a Windows keyboard, in the locale's words.
fn key_name(key: &str, t: Texts) -> SharedString {
    let key = match key {
        "control" => "ctrl",
        "cmd" | "super" | "platform" => "win",
        other => other,
    };
    let named = matches!(
        key,
        "enter"
            | "escape"
            | "space"
            | "tab"
            | "backspace"
            | "delete"
            | "insert"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "up"
            | "down"
            | "left"
            | "right"
            | "menu"
            | "ctrl"
            | "alt"
            | "shift"
            | "win"
            | "fn"
    );
    if named {
        return kt!(t, "kit-key", key = key).into();
    }
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        // One character: a letter is written in capitals, a sign as it is.
        (Some(c), None) => c.to_uppercase().collect::<String>().into(),
        // F1 to F24.
        (Some('f'), Some(d)) if d.is_ascii_digit() => key.to_uppercase().into(),
        _ => {
            let mut chars = key.chars();
            let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
            format!("{}{}", first.unwrap_or_default(), chars.as_str()).into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keystrokes_are_written_the_windows_way() {
        let t = &KeyNames::plain(Texts::default());
        assert_eq!(keystroke_text("ctrl-shift-k", t), "Ctrl+Shift+K");
        assert_eq!(keystroke_text("shift-f6", t), "Shift+F6");
        assert_eq!(keystroke_text("f6", t), "F6");
        assert_eq!(keystroke_text("ctrl-/", t), "Ctrl+/");
        assert_eq!(keystroke_text("alt-ctrl-t", t), "Ctrl+Alt+T");
        assert_eq!(keystroke_text("pagedown", t), "Page Down");
        assert_eq!(keystroke_text("escape", t), "Esc");
        assert_eq!(keystroke_text("ctrl-k ctrl-s", t), "Ctrl+K Ctrl+S");
        assert_eq!(keystroke_text("shift-f10", t), "Shift+F10");
    }

    /// A German layout as GPUI's Windows mapper reports it: `/` is Shift+7.
    fn german(keystroke: &Keystroke) -> (crate::gpui::Modifiers, String) {
        match keystroke.key.as_str() {
            "/" => (
                crate::gpui::Modifiers {
                    shift: true,
                    ..keystroke.modifiers
                },
                "7".into(),
            ),
            _ => (keystroke.modifiers, keystroke.key.clone()),
        }
    }

    #[test]
    fn a_character_shows_the_keys_the_layout_types_it_with() {
        let names = KeyNames {
            texts: Texts::new(crate::l10n::Locale::DE),
            layout: Some(Rc::new(german)),
        };
        assert_eq!(keystroke_text("ctrl-/", &names), "Strg+Umschalt+7");
        assert_eq!(keystroke_text("ctrl-k", &names), "Strg+K");
    }

    #[test]
    fn german_keys_carry_their_german_names() {
        let t = &KeyNames::plain(Texts::new(crate::l10n::Locale::DE));
        assert_eq!(keystroke_text("ctrl-shift-k", t), "Strg+Umschalt+K");
        assert_eq!(keystroke_text("pagedown", t), "Bild ab");
        assert_eq!(keystroke_text("alt-left", t), "Alt+←");
    }

    /// Arrow keys are drawn as arrows in every language, as their caps are.
    #[test]
    fn arrows_are_arrows() {
        let en = &KeyNames::plain(Texts::default());
        assert_eq!(keystroke_text("alt-up", en), "Alt+↑");
        assert_eq!(keystroke_text("down", en), "↓");
        assert_eq!(keystroke_text("alt-right", en), "Alt+→");
    }

    #[test]
    fn caps_are_one_per_key() {
        assert_eq!(
            binding_keys("ctrl-shift-k", &KeyNames::plain(Texts::default())).unwrap(),
            vec![vec![SharedString::from("Ctrl"), "Shift".into(), "K".into()]]
        );
        assert_eq!(
            binding_keys("ctrl-k ctrl-s", &KeyNames::plain(Texts::default()))
                .unwrap()
                .len(),
            2
        );
    }
}
