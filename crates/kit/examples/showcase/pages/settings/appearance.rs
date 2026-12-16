//! Appearance: colour scheme and density, applied at once.

use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{Context, Window};
use veelume_kit::parts::{
    Segmented, SegmentedOption, settings_page, settings_row, settings_section,
};
use veelume_kit::{Appearance, ColorScheme, Density};

use crate::app::{appearance, set_appearance};

pub struct AppearancePage;

impl Render for AppearancePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let current = appearance(cx);
        let scheme = Segmented::new(
            "appearance-scheme",
            vec![
                SegmentedOption::new(ColorScheme::Light, "Light"),
                SegmentedOption::new(ColorScheme::Dark, "Dark"),
                SegmentedOption::new(ColorScheme::System, "System"),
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
                SegmentedOption::new(Density::Compact, "Compact"),
                SegmentedOption::new(Density::Comfortable, "Comfortable"),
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
        settings_page(
            "Appearance",
            None,
            settings_section(None, None, true, cx)
                .child(settings_row(
                    "Theme",
                    Some("'System' follows the device's setting.".into()),
                    scheme,
                    cx,
                ))
                .child(settings_row(
                    "Density",
                    Some(
                        "'Compact' shows more at once; 'Comfortable' gives text and controls \
                         more room."
                            .into(),
                    ),
                    density,
                    cx,
                )),
            cx,
        )
    }
}
