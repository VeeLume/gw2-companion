//! The dashboard's own words, from the kit's catalogue. The widgets' titles and
//! contents are the app's, already in its language.

use crate::l10n::{Texts, kt};

pub(crate) fn add_widget(t: Texts) -> String {
    kt!(t, "kit-dashboard-add-widget")
}

pub(crate) fn all_shown(t: Texts) -> String {
    kt!(t, "kit-dashboard-all-shown")
}

pub(crate) fn reset(t: Texts) -> String {
    kt!(t, "kit-dashboard-reset")
}

pub(crate) fn options(t: Texts) -> String {
    kt!(t, "kit-dashboard-options")
}

pub(crate) fn move_earlier(t: Texts) -> String {
    kt!(t, "kit-dashboard-move-earlier")
}

pub(crate) fn move_later(t: Texts) -> String {
    kt!(t, "kit-dashboard-move-later")
}

pub(crate) fn remove(t: Texts) -> String {
    kt!(t, "kit-dashboard-remove")
}

pub(crate) fn remove_title(title: &str, t: Texts) -> String {
    kt!(t, "kit-dashboard-remove-title", title = title)
}

pub(crate) fn removed(title: &str, t: Texts) -> String {
    kt!(t, "kit-dashboard-removed", title = title)
}

pub(crate) fn show_all(t: Texts) -> String {
    kt!(t, "kit-dashboard-show-all")
}

pub(crate) fn empty_title(t: Texts) -> String {
    kt!(t, "kit-dashboard-empty-title")
}

pub(crate) fn empty_body(t: Texts) -> String {
    kt!(t, "kit-dashboard-empty-body")
}

/// The shortcut shown beside Move earlier (Alt+Left) and Move later (Alt+Right).
pub(crate) fn alt_arrow(later: bool, t: Texts) -> String {
    let binding = if later { "alt-right" } else { "alt-left" };
    crate::keyboard::keystroke_text(binding, &crate::keyboard::KeyNames::plain(t)).to_string()
}
