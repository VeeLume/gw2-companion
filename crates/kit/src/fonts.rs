//! Faces: the system's interface font, nothing bundled; figures are the same face with
//! tabular figures (see `parts::TypeScale::type_figure`); and an optional display face
//! an app may bundle for titles.
//!
//! On Windows the interface face is Segoe UI Variable (its Text optical size for the
//! interface, its Display size for titles) when installed, else GPUI's `.SystemUIFont`
//! (Segoe UI). Accepted cost: the face differs on macOS and Linux.

use std::borrow::Cow;

use crate::gpui::App;

// l10n: literal (a font's name, never shown)
const SEGOE_TEXT: &str = "Segoe UI Variable Text";
// l10n: literal (a font's name, never shown)
const SEGOE_DISPLAY: &str = "Segoe UI Variable Display";

/// GPUI's name for the platform's interface font.
pub const SYSTEM_UI: &str = ".SystemUIFont";

/// The faces the type roles draw with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fonts {
    /// The interface face: every role but the title.
    pub ui: &'static str,
    /// The system's face for titles (an optical size for large text, where the
    /// family has one; else `ui`).
    pub title: &'static str,
    /// An app's own face for titles, when it set one with [`set_display_face`].
    pub display: Option<&'static str>,
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            ui: SYSTEM_UI,
            title: SYSTEM_UI,
            display: None,
        }
    }
}

impl Fonts {
    /// The face titles use: the app's display face, else the system's title face.
    pub fn title_face(&self) -> &'static str {
        self.display.unwrap_or(self.title)
    }

    /// The system faces on this machine, chosen from those installed.
    pub(crate) fn system(cx: &App) -> Self {
        Self::choose(&cx.text_system().all_font_names())
    }

    fn choose(installed: &[String]) -> Self {
        let has = |name: &str| installed.iter().any(|n| n == name);
        if has(SEGOE_TEXT) {
            Self {
                ui: SEGOE_TEXT,
                title: if has(SEGOE_DISPLAY) {
                    SEGOE_DISPLAY
                } else {
                    SEGOE_TEXT
                },
                display: None,
            }
        } else {
            Self::default()
        }
    }
}

/// Give titles an app's own face: `family` as the font files in `data` name it. Pass
/// the files (bundled with `include_bytes!`, say) to load them into GPUI's text
/// system, or none for a face already installed. Call after [`crate::init`]; it holds
/// across later [`crate::theme::apply`] calls.
pub fn set_display_face(
    family: &'static str,
    data: Vec<Cow<'static, [u8]>>,
    cx: &mut App,
) -> anyhow::Result<()> {
    if !data.is_empty() {
        cx.text_system().add_fonts(data)?;
    }
    cx.global_mut::<crate::Tokens>().font.display = Some(family);
    cx.refresh_windows();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn segoe_ui_variable_when_installed() {
        let fonts = Fonts::choose(&names(&[
            "Segoe UI",
            "Segoe UI Variable Display",
            "Segoe UI Variable Text",
        ]));
        assert_eq!(fonts.ui, "Segoe UI Variable Text");
        assert_eq!(fonts.title_face(), "Segoe UI Variable Display");
    }

    #[test]
    fn the_system_font_otherwise() {
        assert_eq!(Fonts::choose(&names(&["Segoe UI"])), Fonts::default());
        assert_eq!(Fonts::default().title_face(), SYSTEM_UI);
    }

    #[test]
    fn a_display_face_wins_for_titles_only() {
        let fonts = Fonts {
            display: Some("Lekton"),
            ..Fonts::default()
        };
        assert_eq!(fonts.title_face(), "Lekton");
        assert_eq!(fonts.ui, SYSTEM_UI);
    }
}
