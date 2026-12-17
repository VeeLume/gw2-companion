//! Appearance: colour scheme, density and language, applied at once.

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{Context, Window};
use veelume_kit::l10n::{self, Locale};
use veelume_kit::parts::{
    Segmented, SegmentedOption, settings_page, settings_row, settings_section,
};
use veelume_kit::{Appearance, ColorScheme, Density};

use crate::app::{Language, appearance, language, set_appearance, set_language};

pub struct AppearancePage;

impl Render for AppearancePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let current = appearance(cx);
        let scheme = Segmented::new(
            "appearance-scheme",
            vec![
                SegmentedOption::new(ColorScheme::Light, tr!(cx, "appearance-light")),
                SegmentedOption::new(ColorScheme::Dark, tr!(cx, "appearance-dark")),
                SegmentedOption::new(ColorScheme::System, tr!(cx, "appearance-system")),
            ],
            current.scheme,
        )
        .on_change(move |scheme: &ColorScheme, window, cx| {
            set_appearance(
                Appearance {
                    scheme: *scheme,
                    ..current
                },
                window,
                cx,
            )
        });
        let density = Segmented::new(
            "appearance-density",
            vec![
                SegmentedOption::new(Density::Compact, tr!(cx, "appearance-compact")),
                SegmentedOption::new(Density::Comfortable, tr!(cx, "appearance-comfortable")),
            ],
            current.density,
        )
        .on_change(move |density: &Density, window, cx| {
            set_appearance(
                Appearance {
                    density: *density,
                    ..current
                },
                window,
                cx,
            )
        });
        // System, then each language in its own name (English, Deutsch).
        let mut languages = vec![SegmentedOption::new(
            Language::System,
            tr!(cx, "appearance-system"),
        )];
        languages.extend([Locale::EN, Locale::DE].map(|locale| {
            SegmentedOption::new(Language::Fixed(locale), l10n::language_name(locale, cx))
        }));
        let language = Segmented::new("appearance-language", languages, language(cx))
            .on_change(|language: &Language, _, cx| set_language(*language, cx));
        settings_page(
            tr!(cx, "settings-appearance"),
            None,
            settings_section(None, None, true, cx)
                .child(settings_row(
                    tr!(cx, "appearance-theme"),
                    Some(tr!(cx, "appearance-theme-hint").into()),
                    scheme,
                    cx,
                ))
                .child(settings_row(
                    tr!(cx, "appearance-density"),
                    Some(tr!(cx, "appearance-density-hint").into()),
                    density,
                    cx,
                ))
                .child(settings_row(
                    tr!(cx, "appearance-language"),
                    Some(tr!(cx, "appearance-language-hint").into()),
                    language,
                    cx,
                )),
            cx,
        )
    }
}
