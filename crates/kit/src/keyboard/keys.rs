//! Keystrokes as the user reads them, the Windows way: `Ctrl+Shift+K`, `Shift+F6`,
//! `Page Down`. Bindings are written in GPUI's syntax (`ctrl-shift-k`); only the
//! shown text is Windows'.

use crate::gpui::{Keystroke, SharedString};

/// The keys of one keystroke as key caps show them, modifiers first in Windows'
/// order (Ctrl, Alt, Shift, Win): `["Ctrl", "Shift", "K"]`.
pub fn keystroke_keys(keystroke: &Keystroke) -> Vec<SharedString> {
    let m = keystroke.modifiers;
    let mut keys: Vec<SharedString> = Vec::new();
    if m.function {
        keys.push("Fn".into());
    }
    if m.control {
        keys.push("Ctrl".into());
    }
    if m.alt {
        keys.push("Alt".into());
    }
    if m.shift {
        keys.push("Shift".into());
    }
    if m.platform {
        keys.push("Win".into());
    }
    keys.push(key_name(&keystroke.key));
    keys
}

/// The caps of a binding in GPUI's syntax, one list per keystroke (`ctrl-k ctrl-s` is
/// two). `None` when it does not parse.
pub fn binding_keys(binding: &str) -> Option<Vec<Vec<SharedString>>> {
    binding
        .split_whitespace()
        .map(|stroke| parse(stroke).map(|k| keystroke_keys(&k)))
        .collect()
}

/// A binding in GPUI's syntax as Windows writes it: `ctrl-shift-k` is `Ctrl+Shift+K`,
/// a sequence is spaced (`Ctrl+K Ctrl+S`). A binding that does not parse is shown as
/// written.
pub fn keystroke_text(binding: &str) -> SharedString {
    match binding_keys(binding) {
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

/// One keystroke in GPUI's syntax, read the same on every platform (no `secondary-`
/// resolution: the kit's bindings name their modifiers).
pub(crate) fn parse(stroke: &str) -> Option<Keystroke> {
    Keystroke::parse_with_os(stroke, crate::gpui::OperatingSystem::Windows).ok()
}

/// A key's name on a Windows keyboard.
fn key_name(key: &str) -> SharedString {
    let named = match key {
        "enter" => "Enter",
        "escape" => "Esc",
        "space" => "Space",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "insert" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" => "Page Up",
        "pagedown" => "Page Down",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        "menu" => "Menu",
        "ctrl" | "control" => "Ctrl",
        "alt" => "Alt",
        "shift" => "Shift",
        "cmd" | "win" | "super" | "platform" => "Win",
        _ => "",
    };
    if !named.is_empty() {
        return named.into();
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
        assert_eq!(keystroke_text("ctrl-shift-k"), "Ctrl+Shift+K");
        assert_eq!(keystroke_text("shift-f6"), "Shift+F6");
        assert_eq!(keystroke_text("f6"), "F6");
        assert_eq!(keystroke_text("ctrl-/"), "Ctrl+/");
        assert_eq!(keystroke_text("alt-ctrl-t"), "Ctrl+Alt+T");
        assert_eq!(keystroke_text("pagedown"), "Page Down");
        assert_eq!(keystroke_text("escape"), "Esc");
        assert_eq!(keystroke_text("ctrl-k ctrl-s"), "Ctrl+K Ctrl+S");
        assert_eq!(keystroke_text("shift-f10"), "Shift+F10");
    }

    #[test]
    fn caps_are_one_per_key() {
        assert_eq!(
            binding_keys("ctrl-shift-k").unwrap(),
            vec![vec![SharedString::from("Ctrl"), "Shift".into(), "K".into()]]
        );
        assert_eq!(binding_keys("ctrl-k ctrl-s").unwrap().len(), 2);
    }
}
