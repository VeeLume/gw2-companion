//! Text in the user's language: Fluent catalogues for the kit's words and the app's.
//!
//! Two layers under one locale, the way Flutter's `MaterialLocalizations` sit under an
//! app's own: the kit ships its catalogue ([`Kit`]: button words, state texts, month and
//! weekday names, "3 minutes ago"), an app adds its own with the same mechanism, and
//! both follow the locale the app sets ([`set_locale`]).
//!
//! # Catalogues
//!
//! A catalogue is one Fluent (`.ftl`) file per language, compiled into the binary. The
//! first language listed is the one every message must exist in; the kit's is English.
//!
//! ```ignore
//! // The app's catalogue: a type naming its files.
//! veelume_kit::catalogue! {
//!     /// The app's own text.
//!     pub Text {
//!         "en" => include_str!("../locales/en.ftl"),
//!         "de" => include_str!("../locales/de.ftl"),
//!     }
//! }
//!
//! fn main() {
//!     veelume_kit::application().run(|cx| {
//!         veelume_kit::init(cx);
//!         veelume_kit::l10n::register::<Text>(cx);
//!         veelume_kit::l10n::set_locale(settings.locale, cx);
//!         // …
//!     });
//! }
//!
//! // In a render: the message, by id, with its arguments by name.
//! let title = veelume_kit::t!(cx, Text, "wallet-title");
//! let count = veelume_kit::t!(cx, Text, "wallet-currencies", count = wallet.len());
//! ```
//!
//! with `locales/en.ftl`:
//!
//! ```ftl
//! wallet-title = Wallet
//! wallet-currencies = { $count ->
//!     [one] One currency
//!    *[other] { $count } currencies
//! }
//! ```
//!
//! [`t!`](crate::t) is checked while the program compiles: a message missing from the
//! first language, an argument the message does not take, or one it takes but is not
//! given, stops the build. Variable names use underscores (`$item_name`), since they
//! are Rust identifiers at the call. Plurals go through Fluent's CLDR selectors
//! (`[one]`, `[few]`, `*[other]`) in the plural rules of the message's language;
//! numbers passed as arguments are written in the locale's format (3,880 / 3.880).
//!
//! Every language of a catalogue has every message with the same arguments: a test
//! asserts it with [`Catalogue::problems`].
//!
//! ```ignore
//! #[test]
//! fn the_catalogue_is_complete() {
//!     let problems = veelume_kit::l10n::Catalogue::of::<Text>().problems();
//!     assert!(problems.is_empty(), "{problems:#?}");
//! }
//! ```
//!
//! # Resolution
//!
//! Messages are resolved when a view renders, so [`set_locale`] (which redraws every
//! window) changes the kit's text at once. A message is looked for along the locale's
//! [`Locale::chain`] (`de-AT`, `de`, `en`), in each locale first in the registered
//! catalogues (the latest registered first), then in the catalogue that owns it. So:
//!
//! - An app may offer a language the kit lacks: register a catalogue with `fr` and set
//!   `fr`; the app's messages are French, the kit's fall back to English, numbers and
//!   dates are written the English way.
//! - An app overrides a kit message by defining its id (every kit id starts with
//!   `kit-`) in its own catalogue, in each of its languages. It may also translate the
//!   kit into a language the kit lacks that way.
//!
//! # Text the app passes to the kit
//!
//! Parts that take the app's text (a label, a title, a column name) take it already
//! translated. A view that builds such text once, rather than in each render, rebuilds
//! it when the locale changes:
//!
//! ```ignore
//! let _locale = veelume_kit::l10n::observe(cx, |this: &mut Page, cx| {
//!     this.columns = columns(cx);
//!     cx.notify();
//! });
//! ```

pub mod check;
mod locale;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::fmt;
use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};

use crate::gpui::{App, Context, Global, SharedString, Subscription};

pub(crate) use locale::{AppLocale, Style};
pub use locale::{Locale, UnknownLocale};

#[doc(hidden)]
pub use fluent_bundle;

type Bundle = FluentBundle<FluentResource>;

crate::catalogue! {
    /// The kit's own text, in English and German. Every id starts with `kit-`; an app
    /// overrides one by defining it in its own catalogue.
    pub Kit {
        "en" => include_str!("../../locales/en.ftl"),
        "de" => include_str!("../../locales/de.ftl"),
    }
}

/// A catalogue type, declared with [`catalogue!`](crate::catalogue).
pub trait Messages: 'static {
    /// The source of the catalogue's first language, which [`t!`](crate::t) checks
    /// messages against while compiling.
    const FIRST: &'static str;

    /// The catalogue itself.
    fn catalogue() -> &'static Catalogue;
}

/// Declare a catalogue: a type naming one `.ftl` source per language, the first the
/// language every message must exist in. See [the module docs](crate::l10n).
#[macro_export]
macro_rules! catalogue {
    (
        $(#[$meta:meta])*
        $vis:vis $name:ident {
            $first:literal => $first_source:expr
            $(, $language:literal => $source:expr)* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug)]
        $vis struct $name;

        impl $crate::l10n::Messages for $name {
            const FIRST: &'static str = $first_source;

            fn catalogue() -> &'static $crate::l10n::Catalogue {
                static CATALOGUE: $crate::l10n::Catalogue = $crate::l10n::Catalogue::new(
                    stringify!($name),
                    &[($first, $first_source) $(, ($language, $source))*],
                );
                &CATALOGUE
            }
        }
    };
}

/// A message in the current locale, checked while compiling:
/// `t!(cx, Catalogue, "id", name = value, …)`.
///
/// The first argument says where the locale comes from: `cx` (any `App` or
/// `Context`), a [`Texts`] or a [`crate::format::Format`]. The id is a string literal;
/// the arguments are the message's variables by name, numbers or text ([`Arg`]).
/// Returns a `String`.
#[macro_export]
macro_rules! t {
    ($from:expr, $catalogue:ty, $id:literal $(, $arg:ident = $value:expr)* $(,)?) => {{
        const _: () = {
            let source = <$catalogue as $crate::l10n::Messages>::FIRST;
            assert!(
                $crate::l10n::check::has_message(source, $id),
                concat!("no message `", $id, "` in the catalogue's first language")
            );
            $(assert!(
                $crate::l10n::check::uses(source, $id, stringify!($arg)),
                concat!("message `", $id, "` takes no argument `", stringify!($arg), "`")
            );)*
            assert!(
                $crate::l10n::check::variable_count(source, $id)
                    == <[&str]>::len(&[$(stringify!($arg)),*]),
                concat!("message `", $id, "` takes an argument that is not given")
            );
        };
        $crate::l10n::Speak::texts(&$from).message::<$catalogue>(
            $id,
            &[$((stringify!($arg), $crate::l10n::Arg::from($value))),*],
        )
    }};
}

/// A kit message: `kt!(cx, "kit-…", …)` is `t!(cx, Kit, "kit-…", …)`.
macro_rules! kt {
    ($from:expr, $id:literal $(, $arg:ident = $value:expr)* $(,)?) => {
        $crate::t!($from, $crate::l10n::Kit, $id $(, $arg = $value)*)
    };
}
pub(crate) use kt;

/// One language's messages and the others', compiled in, parsed on first use.
pub struct Catalogue {
    name: &'static str,
    sources: &'static [(&'static str, &'static str)],
    bundles: OnceLock<Vec<(Locale, Bundle)>>,
}

impl Catalogue {
    /// A catalogue of `(language tag, FTL source)` pairs, the first the language every
    /// message must exist in. [`catalogue!`](crate::catalogue) declares one.
    pub const fn new(
        name: &'static str,
        sources: &'static [(&'static str, &'static str)],
    ) -> Catalogue {
        Catalogue {
            name,
            sources,
            bundles: OnceLock::new(),
        }
    }

    /// The catalogue of a catalogue type.
    pub fn of<M: Messages>() -> &'static Catalogue {
        M::catalogue()
    }

    /// The catalogue's name (its type's).
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The languages it is written in, the first first.
    pub fn languages(&self) -> impl Iterator<Item = Locale> + '_ {
        self.sources
            .iter()
            .filter_map(|(tag, _)| Locale::from_tag(tag))
    }

    fn first_language(&self) -> Locale {
        self.languages().next().unwrap_or(Locale::EN)
    }

    fn bundles(&self) -> &[(Locale, Bundle)] {
        self.bundles.get_or_init(|| {
            self.sources
                .iter()
                .filter_map(|(tag, source)| {
                    let Some(locale) = Locale::from_tag(tag) else {
                        tracing::error!(catalogue = self.name, tag, "not a language tag");
                        return None;
                    };
                    Some((locale, bundle(locale, source, self.name)))
                })
                .collect()
        })
    }

    fn bundle(&self, locale: Locale) -> Option<&Bundle> {
        self.bundles()
            .iter()
            .find(|(l, _)| *l == locale)
            .map(|(_, b)| b)
    }

    /// What is wrong with the catalogue: syntax errors, a message one language has and
    /// another lacks, a message whose variables differ between languages, and (in the
    /// first language) a message whose variables [`t!`](crate::t)'s compile-time
    /// reading gets wrong. Empty when it is sound; a test asserts that.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut languages = Vec::new();
        for (tag, source) in self.sources {
            let resource = match FluentResource::try_new((*source).to_owned()) {
                Ok(resource) => resource,
                Err((resource, errors)) => {
                    for error in errors {
                        problems.push(format!("{tag}: syntax: {error:?}"));
                    }
                    resource
                }
            };
            let mut messages = std::collections::BTreeMap::new();
            for entry in resource.entries() {
                if let fluent_syntax::ast::Entry::Message(message) = entry {
                    let mut variables = BTreeSet::new();
                    if let Some(value) = &message.value {
                        pattern_variables(value, &mut variables);
                    }
                    for attribute in &message.attributes {
                        pattern_variables(&attribute.value, &mut variables);
                    }
                    let id = message.id.name.to_owned();
                    if messages.insert(id.clone(), variables).is_some() {
                        problems.push(format!("{tag}: `{id}` is defined twice"));
                    }
                }
            }
            languages.push((*tag, *source, messages));
        }
        let Some((first_tag, first_source, first)) = languages.first() else {
            return problems;
        };
        for (id, variables) in first {
            let counted = check::variable_count(first_source, id);
            let read_all = variables.iter().all(|v| check::uses(first_source, id, v));
            if !check::has_message(first_source, id) || counted != variables.len() || !read_all {
                problems.push(format!(
                    "{first_tag}: `{id}`: the compile-time check reads it wrongly; \
                     keep its entry line unindented and its variables in placeables"
                ));
            }
        }
        for (tag, _, messages) in &languages[1..] {
            for (id, variables) in first {
                match messages.get(id) {
                    None => problems.push(format!("{tag}: `{id}` is missing")),
                    Some(theirs) if theirs != variables => problems.push(format!(
                        "{tag}: `{id}` takes {theirs:?}, {first_tag} takes {variables:?}"
                    )),
                    Some(_) => {}
                }
            }
            for id in messages.keys().filter(|id| !first.contains_key(*id)) {
                problems.push(format!("{tag}: `{id}` is not in {first_tag}"));
            }
        }
        problems
    }

    /// Every message id of the first language.
    pub fn ids(&self) -> Vec<String> {
        let source = self.sources.first().map_or("", |(_, s)| *s);
        FluentResource::try_new(source.to_owned())
            .unwrap_or_else(|(resource, _)| resource)
            .entries()
            .filter_map(|entry| match entry {
                fluent_syntax::ast::Entry::Message(m) => Some(m.id.name.to_owned()),
                _ => None,
            })
            .collect()
    }

    /// The FTL source of `locale`, exactly that language, if the catalogue has it.
    pub fn source(&self, locale: Locale) -> Option<&'static str> {
        self.sources
            .iter()
            .find(|(tag, _)| Locale::from_tag(tag) == Some(locale))
            .map(|(_, source)| *source)
    }
}

impl fmt::Debug for Catalogue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Catalogue")
            .field("name", &self.name)
            .field("languages", &self.languages().collect::<Vec<_>>())
            .finish()
    }
}

fn bundle(locale: Locale, source: &'static str, name: &str) -> Bundle {
    let resource =
        FluentResource::try_new(source.to_owned()).unwrap_or_else(|(resource, errors)| {
            tracing::error!(catalogue = name, %locale, ?errors, "syntax errors in a catalogue");
            resource
        });
    let mut bundle = Bundle::new_concurrent(vec![locale.id()]);
    // The kit lays text out itself; isolation marks would show as boxes in some fonts.
    bundle.set_use_isolating(false);
    bundle.set_formatter(Some(match locale.style() {
        Style::En => number_en,
        Style::De => number_de,
    }));
    if let Err(errors) = bundle.add_resource(resource) {
        tracing::error!(catalogue = name, %locale, ?errors, "a catalogue repeats a message");
    }
    bundle
}

fn number_en<M>(value: &FluentValue<'_>, _: &M) -> Option<String> {
    number(value, Style::En)
}

fn number_de<M>(value: &FluentValue<'_>, _: &M) -> Option<String> {
    number(value, Style::De)
}

/// A number argument in the locale's format: grouped, its decimal separator, a true
/// minus. As many places as the value has (at most three) or as the message asks.
fn number(value: &FluentValue<'_>, style: Style) -> Option<String> {
    let FluentValue::Number(n) = value else {
        return None;
    };
    let shortest = if n.value.fract() == 0.0 {
        0
    } else {
        let written = n.value.abs().to_string();
        written.split_once('.').map_or(0, |(_, frac)| frac.len())
    };
    let max = n.options.maximum_fraction_digits.unwrap_or(3);
    let min = n.options.minimum_fraction_digits.unwrap_or(0);
    let places = shortest.min(max).max(min);
    let number = crate::format::number_text(n.value, u8::try_from(places).unwrap_or(3), style)?;
    let digits = n.options.minimum_integer_digits.unwrap_or(1);
    Some(if number.len() < digits && n.value >= 0.0 && places == 0 {
        format!("{number:0>digits$}")
    } else {
        number
    })
}

fn pattern_variables(pattern: &fluent_syntax::ast::Pattern<&str>, out: &mut BTreeSet<String>) {
    use fluent_syntax::ast::PatternElement;
    for element in &pattern.elements {
        if let PatternElement::Placeable { expression } = element {
            expression_variables(expression, out);
        }
    }
}

fn expression_variables(
    expression: &fluent_syntax::ast::Expression<&str>,
    out: &mut BTreeSet<String>,
) {
    use fluent_syntax::ast::Expression;
    match expression {
        Expression::Inline(inline) => inline_variables(inline, out),
        Expression::Select { selector, variants } => {
            inline_variables(selector, out);
            for variant in variants {
                pattern_variables(&variant.value, out);
            }
        }
    }
}

fn inline_variables(
    inline: &fluent_syntax::ast::InlineExpression<&str>,
    out: &mut BTreeSet<String>,
) {
    use fluent_syntax::ast::InlineExpression;
    match inline {
        InlineExpression::VariableReference { id } => {
            out.insert(id.name.to_owned());
        }
        InlineExpression::FunctionReference { arguments, .. }
        | InlineExpression::TermReference {
            arguments: Some(arguments),
            ..
        } => {
            for argument in &arguments.positional {
                inline_variables(argument, out);
            }
            for argument in &arguments.named {
                inline_variables(&argument.value, out);
            }
        }
        InlineExpression::Placeable { expression } => expression_variables(expression, out),
        _ => {}
    }
}

/// A message argument: a number (plural selection, written in the locale's format) or
/// text.
pub struct Arg(FluentValue<'static>);

macro_rules! number_args {
    ($($t:ty),*) => {
        $(impl From<$t> for Arg {
            fn from(n: $t) -> Arg {
                Arg(FluentValue::from(n))
            }
        })*
    };
}

number_args!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, f32, f64);

impl From<&str> for Arg {
    fn from(text: &str) -> Arg {
        Arg(FluentValue::from(text.to_owned()))
    }
}

impl From<char> for Arg {
    fn from(c: char) -> Arg {
        Arg(FluentValue::from(c.to_string()))
    }
}

impl From<String> for Arg {
    fn from(text: String) -> Arg {
        Arg(FluentValue::from(text))
    }
}

impl From<&String> for Arg {
    fn from(text: &String) -> Arg {
        Arg::from(text.as_str())
    }
}

impl From<SharedString> for Arg {
    fn from(text: SharedString) -> Arg {
        Arg::from(text.as_ref())
    }
}

impl From<&SharedString> for Arg {
    fn from(text: &SharedString) -> Arg {
        Arg::from(text.as_ref())
    }
}

impl From<crate::format::Formatted> for Arg {
    /// Formatted text, as it reads (a number formatted this way selects no plural).
    fn from(text: crate::format::Formatted) -> Arg {
        Arg::from(text.text)
    }
}

impl From<&crate::format::Formatted> for Arg {
    fn from(text: &crate::format::Formatted) -> Arg {
        Arg::from(text.text.as_str())
    }
}

/// The catalogues an app registered, the latest first.
#[derive(Clone, Copy)]
struct Layers(&'static [&'static Catalogue]);

impl Global for Layers {}

/// Add a catalogue to the app: its messages resolve in the current locale and override
/// the kit's (and earlier catalogues') by id. Call at startup; registering a catalogue
/// twice is a no-op.
pub fn register<M: Messages>(cx: &mut App) {
    let catalogue = M::catalogue();
    let current = cx.try_global::<Layers>().map_or(&[][..], |l| l.0);
    if current.iter().any(|c| std::ptr::eq(*c, catalogue)) {
        return;
    }
    let mut layers = Vec::with_capacity(current.len() + 1);
    layers.push(catalogue);
    layers.extend_from_slice(current);
    // A handful of registrations per run: leaking keeps `Texts` (and so `Format`) `Copy`.
    cx.set_global(Layers(Vec::leak(layers)));
    cx.refresh_windows();
}

/// Set the app's locale (from its settings) and redraw every window in it, so the
/// kit's text and formats follow at once. Views that keep translated text observe it
/// ([`observe`]).
pub fn set_locale(locale: Locale, cx: &mut App) {
    cx.set_global(AppLocale(locale));
    cx.refresh_windows();
}

/// Call `f` whenever the app's locale is set, for a view that keeps text it built
/// (column names, a menu): rebuild it there. Keep the subscription.
pub fn observe<V: 'static>(
    cx: &mut Context<'_, V>,
    f: impl FnMut(&mut V, &mut Context<'_, V>) + 'static,
) -> Subscription {
    cx.observe_global::<AppLocale>(f)
}

/// Call `f` whenever the app's locale is set, outside any view.
pub fn observe_app(cx: &mut App, f: impl FnMut(&mut App) + 'static) -> Subscription {
    cx.observe_global::<AppLocale>(f)
}

/// Give a text input `placeholder` unless it has it already: call it in the render of
/// a view that owns an input, so its hint follows the locale.
pub fn sync_placeholder<V: 'static>(
    input: &crate::gpui::Entity<crate::gpui::component::input::InputState>,
    placeholder: impl Into<SharedString>,
    window: &mut crate::gpui::Window,
    cx: &mut Context<'_, V>,
) {
    let placeholder = placeholder.into();
    // The input keeps its placeholder private: remember what was set last.
    let id = input.entity_id();
    let set = cx.default_global::<Placeholders>();
    if set.0.get(&id) == Some(&placeholder) {
        return;
    }
    set.0.insert(id, placeholder.clone());
    input.update(cx, |input, cx| {
        input.set_placeholder(placeholder, window, cx)
    });
}

/// The placeholder [`sync_placeholder`] last gave each input.
#[derive(Default)]
struct Placeholders(std::collections::HashMap<crate::gpui::EntityId, SharedString>);

impl Global for Placeholders {}

/// The languages the app can be shown in: the kit's and every registered catalogue's,
/// the kit's first.
pub fn languages(cx: &App) -> Vec<Locale> {
    let mut out: Vec<Locale> = Kit::catalogue().languages().collect();
    for catalogue in Texts::of(cx).layers.iter().rev() {
        for locale in catalogue.languages() {
            if !out.contains(&locale) {
                out.push(locale);
            }
        }
    }
    out
}

/// A language's own name for a picker (English, Deutsch): the message
/// `kit-language-name` in exactly that language, from the kit or the app's catalogue;
/// the tag when neither has it.
pub fn language_name(locale: Locale, cx: &App) -> String {
    let texts = Texts::of(cx);
    texts
        .layers
        .iter()
        .chain([&Kit::catalogue()])
        .find_map(|catalogue| {
            let bundle = catalogue.bundle(locale)?;
            let message = bundle.get_message("kit-language-name")?;
            let mut errors = Vec::new();
            Some(
                bundle
                    .format_pattern(message.value()?, None, &mut errors)
                    .into_owned(),
            )
        })
        .unwrap_or_else(|| locale.to_string())
}

/// Text in one locale through the app's catalogues: what [`t!`](crate::t) resolves
/// with. Cheap to copy; take one per render ([`Texts::of`]).
#[derive(Clone, Copy)]
pub struct Texts {
    locale: Locale,
    layers: &'static [&'static Catalogue],
}

impl Texts {
    /// Text in `locale` from the kit's catalogue (and a message's own) only, no app
    /// overrides: for tests and code without an `App`.
    pub fn new(locale: Locale) -> Texts {
        Texts {
            locale,
            layers: &[],
        }
    }

    /// Text in the app's current locale, through its registered catalogues.
    pub fn of(cx: &App) -> Texts {
        Texts {
            locale: Locale::current(cx),
            layers: cx.try_global::<Layers>().map_or(&[][..], |l| l.0),
        }
    }

    /// The same catalogues in another locale.
    pub fn in_locale(self, locale: Locale) -> Texts {
        Texts { locale, ..self }
    }

    pub fn locale(&self) -> Locale {
        self.locale
    }

    /// Message `id` of catalogue `M` with `args`. [`t!`](crate::t) calls this after
    /// checking the id and arguments; call it directly only with an id that is known
    /// to exist.
    #[doc(hidden)]
    pub fn message<M: Messages>(&self, id: &str, args: &[(&str, Arg)]) -> String {
        let owner = M::catalogue();
        let mut fluent_args = FluentArgs::with_capacity(args.len());
        for (name, Arg(value)) in args {
            fluent_args.set(*name, value.clone());
        }
        let chain = self.locale.chain().chain([owner.first_language()]);
        for locale in chain {
            let catalogues = self.layers.iter().copied().chain([owner]);
            for catalogue in catalogues {
                let Some(bundle) = catalogue.bundle(locale) else {
                    continue;
                };
                let Some(pattern) = bundle.get_message(id).and_then(|m| m.value()) else {
                    continue;
                };
                let mut errors = Vec::new();
                let text = bundle.format_pattern(pattern, Some(&fluent_args), &mut errors);
                if !errors.is_empty() {
                    tracing::warn!(catalogue = catalogue.name, id, %locale, ?errors, "message errors");
                }
                return text.into_owned();
            }
        }
        tracing::error!(
            catalogue = owner.name,
            id,
            "no such message in any language"
        );
        id.to_owned()
    }
}

impl Default for Texts {
    fn default() -> Texts {
        Texts::new(Locale::EN)
    }
}

impl fmt::Debug for Texts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Texts")
            .field("locale", &self.locale)
            .field("layers", &self.layers.len())
            .finish()
    }
}

impl PartialEq for Texts {
    fn eq(&self, other: &Texts) -> bool {
        self.locale == other.locale && std::ptr::eq(self.layers, other.layers)
    }
}

impl Eq for Texts {}

/// What [`t!`](crate::t) takes the locale from: an `App` or `Context`, a [`Texts`], a
/// [`crate::format::Format`], or a reference to one.
pub trait Speak {
    fn texts(&self) -> Texts;
}

impl Speak for App {
    fn texts(&self) -> Texts {
        Texts::of(self)
    }
}

impl<V> Speak for Context<'_, V> {
    fn texts(&self) -> Texts {
        Texts::of(self)
    }
}

impl Speak for Texts {
    fn texts(&self) -> Texts {
        *self
    }
}

impl<T: Speak + ?Sized> Speak for &T {
    fn texts(&self) -> Texts {
        (**self).texts()
    }
}

impl<T: Speak + ?Sized> Speak for &mut T {
    fn texts(&self) -> Texts {
        (**self).texts()
    }
}
