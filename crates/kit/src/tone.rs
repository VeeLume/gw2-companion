//! What a value or a line means, which its colour shows: one kit-wide [`Tone`].
//!
//! [`crate::format`] gives every formatted value a tone (muted for a missing value,
//! good or bad for a change); status text, table cells, list values, badges and inline
//! visuals take one. Re-exported as `format::Tone` and `parts::Tone`.

use crate::gpui::Hsla;
use crate::theme::Palette;

/// What a value or a line means: its colour is the message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    /// The text colour: a plain value, or a change that is neither good nor bad.
    #[default]
    Normal,
    /// Secondary, or a missing value said as a reason.
    Muted,
    /// Went well, or a change for the better.
    Good,
    /// Needs attention.
    Warn,
    /// Failed, or a change for the worse.
    Bad,
    /// Worth knowing, neither good nor bad.
    Info,
}

impl Tone {
    /// Text in this tone: the status roles' text colours (never their fills, which are
    /// unreadable as text in light).
    pub fn text(self, palette: &Palette) -> Hsla {
        let role = &palette.role;
        match self {
            Tone::Normal => role.text,
            Tone::Muted => role.muted,
            Tone::Good => role.good.text,
            Tone::Warn => role.warn.text,
            Tone::Bad => role.bad.text,
            Tone::Info => role.info.text,
        }
    }

    /// A fill in this tone, for marks (a bar, a segment, a dot): the accent for normal,
    /// the faint text colour for muted.
    pub fn solid(self, palette: &Palette) -> Hsla {
        let role = &palette.role;
        match self {
            Tone::Normal => role.accent,
            Tone::Muted => role.faint,
            Tone::Good => role.good.solid,
            Tone::Warn => role.warn.solid,
            Tone::Bad => role.bad.solid,
            Tone::Info => role.info.solid,
        }
    }

    /// A background in this tone, under text in [`Tone::text`]: a badge, a tinted row;
    /// muted is the hover fill, a step off every surface (a card's too), under which
    /// muted text keeps its contrast.
    pub fn tint(self, palette: &Palette) -> Hsla {
        let role = &palette.role;
        match self {
            Tone::Normal => role.accent_tint,
            Tone::Muted => role.hover,
            Tone::Good => role.good.tint,
            Tone::Warn => role.warn.tint,
            Tone::Bad => role.bad.tint,
            Tone::Info => role.info.tint,
        }
    }
}
