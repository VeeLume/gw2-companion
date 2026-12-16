//! The dashboard's own words, by locale. The widgets' titles and contents are the
//! app's, already in its language.

use crate::format::Locale;

pub(crate) fn add_widget(locale: Locale) -> &'static str {
    locale.pick("Add widget", "Widget hinzufügen")
}

pub(crate) fn all_shown(locale: Locale) -> &'static str {
    locale.pick("Every widget is shown", "Alle Widgets sind zu sehen")
}

pub(crate) fn reset(locale: Locale) -> &'static str {
    locale.pick("Reset to default", "Standard wiederherstellen")
}

pub(crate) fn options(locale: Locale) -> &'static str {
    locale.pick("Widget options", "Widget-Optionen")
}

pub(crate) fn move_earlier(locale: Locale) -> &'static str {
    locale.pick("Move earlier", "Nach vorn")
}

pub(crate) fn move_later(locale: Locale) -> &'static str {
    locale.pick("Move later", "Nach hinten")
}

pub(crate) fn remove(locale: Locale) -> &'static str {
    locale.pick("Remove", "Entfernen")
}

pub(crate) fn remove_title(title: &str, locale: Locale) -> String {
    match locale {
        Locale::En => format!("Remove {title}"),
        Locale::De => format!("{title} entfernen"),
    }
}

pub(crate) fn removed(title: &str, locale: Locale) -> String {
    match locale {
        Locale::En => format!("{title} removed"),
        Locale::De => format!("{title} entfernt"),
    }
}

pub(crate) fn show_all(locale: Locale) -> &'static str {
    locale.pick("Show all", "Alle zeigen")
}

pub(crate) fn empty_title(locale: Locale) -> &'static str {
    locale.pick("No widgets on this page", "Keine Widgets auf dieser Seite")
}

pub(crate) fn empty_body(locale: Locale) -> &'static str {
    locale.pick(
        "Add the ones you want with Add widget, or bring back the default set.",
        "Füge mit Widget hinzufügen die gewünschten hinzu, oder hol die Standardauswahl zurück.",
    )
}

/// The shortcut shown beside Move earlier (Alt+Left) and Move later (Alt+Right).
pub(crate) fn alt_arrow(later: bool, locale: Locale) -> &'static str {
    match later {
        false => locale.pick("Alt+Left", "Alt+Links"),
        true => locale.pick("Alt+Right", "Alt+Rechts"),
    }
}
