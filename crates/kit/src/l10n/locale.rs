//! The language the user reads: a language identifier (`en`, `de-AT`, `fr-CA`).

use std::fmt;
use std::str::FromStr;
use std::sync::OnceLock;

use chrono::Weekday;
use unic_langid::LanguageIdentifier;

use crate::gpui::{App, Global};

/// The longest tag a [`Locale`] keeps: language, script and region (`zh-Hant-TW` is 10).
const MAX: usize = 15;

/// A language and, where it matters, its script and region: what the kit's own text,
/// the app's catalogue and the formats ([`crate::format::Format`]) follow.
///
/// Any language the BCP 47 grammar allows, not only those the kit translates: an app may
/// offer French though the kit has no French. Its own messages then come from the app's
/// catalogue and the kit's fall back along [`Locale::chain`] (`fr-CA`, `fr`, `en`);
/// numbers and dates are written the English way unless the kit knows the language's.
///
/// Small and `Copy`: it is the tag itself, normalised (`de-AT`, never `de_at`).
/// Variants and extensions are dropped.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Locale {
    tag: [u8; MAX],
    len: u8,
}

impl Locale {
    /// English, the kit's fallback language.
    pub const EN: Locale = Locale::from_static("en");
    /// English as written in the United States (weeks start on Sunday).
    pub const EN_US: Locale = Locale::from_static("en-US");
    /// English as written in the United Kingdom.
    pub const EN_GB: Locale = Locale::from_static("en-GB");
    /// German.
    pub const DE: Locale = Locale::from_static("de");

    /// Kept for callers written against the old enum; use [`Locale::EN`].
    #[doc(hidden)]
    #[allow(non_upper_case_globals)]
    pub const En: Locale = Locale::EN;
    /// Kept for callers written against the old enum; use [`Locale::DE`].
    #[doc(hidden)]
    #[allow(non_upper_case_globals)]
    pub const De: Locale = Locale::DE;

    /// The languages the kit's own catalogue is written in, in the order a picker lists
    /// them. An app offers these and its own ([`super::languages`]).
    pub const ALL: [Locale; 2] = [Locale::EN, Locale::DE];

    /// A locale from a tag already in normal form (`en`, `de-AT`), for constants.
    /// Panics (at compile time in a `const`) on anything else.
    pub const fn from_static(tag: &str) -> Locale {
        let bytes = tag.as_bytes();
        assert!(
            !bytes.is_empty() && bytes.len() <= MAX,
            "a locale tag has 1 to 15 bytes"
        );
        let mut out = [0u8; MAX];
        let mut i = 0;
        while i < bytes.len() {
            assert!(
                bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-',
                "a locale tag is letters, digits and hyphens"
            );
            out[i] = bytes[i];
            i += 1;
        }
        Locale {
            tag: out,
            len: bytes.len() as u8,
        }
    }

    /// The locale of a language tag such as `de-DE`, `en_GB.UTF-8`, `DE` or `zh-Hant-TW`;
    /// `None` when it is not one.
    pub fn from_tag(tag: &str) -> Option<Locale> {
        // A POSIX locale (`en_GB.UTF-8@euro`) carries an encoding and a modifier.
        let tag = tag.split(['.', '@']).next().unwrap_or_default().trim();
        let id: LanguageIdentifier = tag.replace('_', "-").parse().ok()?;
        if id.language.is_empty() {
            return None;
        }
        Locale::from_id(&id)
    }

    fn from_id(id: &LanguageIdentifier) -> Option<Locale> {
        let mut tag = id.language.as_str().to_owned();
        if let Some(script) = id.script {
            tag.push('-');
            tag.push_str(script.as_str());
        }
        if let Some(region) = id.region {
            tag.push('-');
            tag.push_str(region.as_str());
        }
        (tag.len() <= MAX).then(|| Locale::from_static(&tag))
    }

    /// The tag, `de-AT`.
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.tag[..usize::from(self.len)]).unwrap_or("en")
    }

    /// The language subtag, `de`.
    pub fn language(&self) -> &str {
        self.as_str().split('-').next().unwrap_or("en")
    }

    /// The region subtag (`AT`, `419`), if the tag has one.
    pub fn region(&self) -> Option<&str> {
        self.as_str()
            .split('-')
            .skip(1)
            .find(|s| s.len() != 4 && !s.is_empty())
    }

    /// The tag as a `unic_langid` identifier, for Fluent.
    pub fn id(&self) -> LanguageIdentifier {
        self.as_str()
            .parse()
            .unwrap_or_else(|_| LanguageIdentifier::default())
    }

    /// The same locale without its last subtag (`de-AT` to `de`); `None` for a bare
    /// language.
    pub fn parent(&self) -> Option<Locale> {
        let tag = self.as_str();
        tag.rfind('-').map(|at| Locale::from_static(&tag[..at]))
    }

    /// Where text is looked for, in order: the locale, its parents, then English.
    /// `de-AT`, `de`, `en`.
    pub fn chain(&self) -> impl Iterator<Item = Locale> + use<> {
        let mut out = vec![*self];
        while let Some(parent) = out.last().and_then(Locale::parent) {
            out.push(parent);
        }
        if self.language() != "en" {
            out.push(Locale::EN);
        }
        out.into_iter()
    }

    /// Whether the language is written from right to left (Arabic, Hebrew, Persian,
    /// Urdu and others): what reads first sits on the right, so "left" means later.
    pub fn right_to_left(&self) -> bool {
        const RTL: &[&str] = &[
            "ar", "arc", "ckb", "dv", "fa", "he", "iw", "ku", "ps", "sd", "ug", "ur", "yi",
        ];
        RTL.iter().any(|language| self.is(language))
    }

    /// Whether this is `language` or one of its regions: `de-AT` is `de`.
    pub fn is(&self, language: &str) -> bool {
        self.language().eq_ignore_ascii_case(language)
    }

    /// The day a week starts on, by region (CLDR's first day of the week): Sunday in
    /// the United States, Canada, Japan and others, Saturday in much of the Middle
    /// East, Monday elsewhere. A bare language has no region: plain English starts on
    /// Monday, like the kit's English dates (16 Dec 2026) and ISO 8601 weeks; an app
    /// that wants American weeks uses `en-US`.
    pub fn first_weekday(&self) -> Weekday {
        const SUNDAY: &[&str] = &[
            "AG", "AS", "BD", "BR", "BS", "BT", "BW", "BZ", "CA", "CN", "CO", "DM", "DO", "ET",
            "GT", "GU", "HK", "HN", "ID", "IL", "IN", "JM", "JP", "KE", "KH", "KR", "LA", "MH",
            "MM", "MO", "MT", "MX", "MZ", "NI", "NP", "PA", "PE", "PH", "PK", "PR", "PT", "PY",
            "SA", "SG", "SV", "TH", "TT", "TW", "UM", "US", "VE", "VI", "WS", "YE", "ZA", "ZW",
        ];
        const SATURDAY: &[&str] = &[
            "AE", "AF", "BH", "DJ", "DZ", "EG", "IQ", "IR", "JO", "KW", "LY", "OM", "QA", "SD",
            "SY",
        ];
        match self.region() {
            Some(region) if SUNDAY.contains(&region) => Weekday::Sun,
            Some(region) if SATURDAY.contains(&region) => Weekday::Sat,
            _ => Weekday::Mon,
        }
    }

    /// The system's language: on Windows the user's display language (their regional
    /// format's locale if that cannot be read), elsewhere
    /// `LC_ALL` or `LANG`; English when it cannot be read. Read once. The full tag
    /// (`de-DE`, `en-US`), whether or not the kit translates it: [`Locale::chain`]
    /// falls back.
    pub fn system() -> Locale {
        static SYSTEM: OnceLock<Locale> = OnceLock::new();
        *SYSTEM.get_or_init(|| {
            system_tag()
                .and_then(|tag| Locale::from_tag(&tag))
                .unwrap_or(Locale::EN)
        })
    }

    /// The starting locale for an app: the system's ([`Locale::system`]). The shell
    /// uses it until the user picks a language.
    pub fn from_system() -> Locale {
        Locale::system()
    }

    /// The app's locale ([`super::set_locale`]), or the system's until the app sets one.
    pub fn current(cx: &App) -> Locale {
        cx.try_global::<AppLocale>()
            .map_or_else(Locale::system, |locale| locale.0)
    }

    /// How the kit writes numbers and dates in this locale: German for German, English
    /// for every other language.
    pub(crate) fn style(&self) -> Style {
        if self.is("de") { Style::De } else { Style::En }
    }
}

/// The number and date conventions the kit knows. Words come from the catalogue;
/// these are the separators and the order of a date's parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    En,
    De,
}

impl Style {
    pub(crate) fn group_separator(self) -> char {
        match self {
            Style::En => ',',
            Style::De => '.',
        }
    }

    pub(crate) fn decimal_separator(self) -> char {
        match self {
            Style::En => '.',
            Style::De => ',',
        }
    }
}

impl Default for Locale {
    fn default() -> Locale {
        Locale::EN
    }
}

impl fmt::Debug for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Locale").field(&self.as_str()).finish()
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Locale {
    type Err = UnknownLocale;

    fn from_str(tag: &str) -> Result<Locale, UnknownLocale> {
        Locale::from_tag(tag).ok_or(UnknownLocale)
    }
}

/// A tag that is not a language identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownLocale;

impl fmt::Display for UnknownLocale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a language tag")
    }
}

impl std::error::Error for UnknownLocale {}

#[cfg(feature = "serde")]
impl serde::Serialize for Locale {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Locale {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Locale, D::Error> {
        let tag = String::deserialize(deserializer)?;
        Locale::from_tag(&tag).ok_or_else(|| serde::de::Error::custom("not a language tag"))
    }
}

/// The user's display language (the first of their preferred UI languages), else
/// their regional format's locale.
#[cfg(windows)]
fn system_tag() -> Option<String> {
    ui_language().or_else(format_locale)
}

#[cfg(windows)]
fn ui_language() -> Option<String> {
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    use windows::core::PWSTR;
    let mut count = 0u32;
    let mut len = 0u32;
    // SAFETY: the first call only writes the two counts, through valid pointers.
    unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut len) }.ok()?;
    let mut buffer = vec![0u16; usize::try_from(len).ok()?];
    // SAFETY: the buffer holds the `len` characters the first call asked for.
    unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut len,
        )
    }
    .ok()?;
    // A double-null-terminated list; the first entry is the display language.
    let first = buffer.split(|&c| c == 0).next()?;
    (!first.is_empty()).then(|| String::from_utf16_lossy(first))
}

#[cfg(windows)]
fn format_locale() -> Option<String> {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    // LOCALE_NAME_MAX_LENGTH, terminating null included.
    let mut name = [0u16; 85];
    // SAFETY: the buffer is valid for its whole length, which the binding passes.
    let len = unsafe { GetUserDefaultLocaleName(&mut name) };
    // The length counts the terminating null; 0 is a failure.
    let len = usize::try_from(len).ok()?.checked_sub(1)?;
    (len > 0).then(|| String::from_utf16_lossy(&name[..len]))
}

#[cfg(not(windows))]
fn system_tag() -> Option<String> {
    std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .ok()
}

pub(crate) struct AppLocale(pub(crate) Locale);

impl Global for AppLocale {}
