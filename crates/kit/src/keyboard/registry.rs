//! The shortcut registry: every named action the kit and the app bind, with its
//! default keystroke, a group and a description. It binds them in GPUI's keymap,
//! refuses a clash, and is where menus, tooltips, the command palette and the
//! Keyboard shortcuts page read keystrokes from.

use std::fmt;
use std::rc::Rc;

use super::keys::{KeyNames, keystroke_text, layout_equivalent, parse};
use crate::gpui::{
    Action, App, Global, KeyBinding, KeyBindingContextPredicate, SharedString, Window,
};
use crate::l10n::{Texts, kt};

/// One named action and its default keystroke.
///
/// The name is what the user reads in menus, the palette and on the shortcuts page:
/// sentence case, a verb first ("Search everything", "Next region"). The keystroke is
/// in GPUI's syntax (`ctrl-shift-k`); the user sees it the Windows way
/// (`Ctrl+Shift+K`, [`Shortcut::keystroke_text`]).
pub struct Shortcut {
    action: Box<dyn Action>,
    keystrokes: SharedString,
    /// What the user presses instead where the layout cannot type the keystrokes'
    /// characters, bound beside them.
    typed: Option<SharedString>,
    name: SharedString,
    group: SharedString,
    description: Option<SharedString>,
    context: Option<SharedString>,
    in_palette: bool,
    /// The kit's own default: an app that registers the same action in the same
    /// context replaces it instead of clashing with it.
    kit_default: bool,
}

impl Clone for Shortcut {
    fn clone(&self) -> Self {
        Self {
            action: self.action.boxed_clone(),
            keystrokes: self.keystrokes.clone(),
            typed: self.typed.clone(),
            name: self.name.clone(),
            group: self.group.clone(),
            description: self.description.clone(),
            context: self.context.clone(),
            in_palette: self.in_palette,
            kit_default: self.kit_default,
        }
    }
}

impl fmt::Debug for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Shortcut")
            .field("action", &self.action.name())
            .field("keystrokes", &self.keystrokes)
            .field("context", &self.context)
            .finish()
    }
}

/// The group a shortcut lands in when none is given. The shortcuts page shows it in
/// the locale's words ([`group_title`]).
// l10n: literal (a key; shown through the catalogue)
pub const GENERAL: &str = "General";

/// A group's heading: the app's group as given (already translated), the kit's own
/// ([`GENERAL`], [`super::NAVIGATION`]) in the locale's words.
pub fn group_title(group: &str, t: Texts) -> SharedString {
    match group {
        GENERAL => kt!(t, "kit-shortcuts-group-general").into(),
        super::NAVIGATION => kt!(t, "kit-shortcuts-group-navigation").into(),
        other => SharedString::from(other.to_owned()),
    }
}

impl Shortcut {
    /// `action` on `keystrokes` (GPUI's syntax), shown as `name`. It applies
    /// everywhere until given a [`Self::context`], sits in [`GENERAL`] until given a
    /// [`Self::group`], and is offered in the command palette.
    pub fn new(
        action: impl Action,
        keystrokes: impl Into<SharedString>,
        name: impl Into<SharedString>,
    ) -> Self {
        Self {
            action: Box::new(action),
            keystrokes: keystrokes.into(),
            typed: None,
            name: name.into(),
            group: GENERAL.into(),
            description: None,
            context: None,
            in_palette: true,
            kit_default: false,
        }
    }

    /// The heading it is listed under on the shortcuts page ("Navigation", "Orders").
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = group.into();
        self
    }

    /// A sentence saying what it does, under its name on the shortcuts page.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The key context it applies in (GPUI's predicate syntax, `"Table"`); without
    /// one it applies wherever focus is.
    pub fn context(mut self, context: impl Into<SharedString>) -> Self {
        self.context = Some(context.into());
        self
    }

    /// The kit registers it as a default an app may replace: the app's registration
    /// of the same action in the same context takes its place, with the app's words.
    pub(crate) fn kit_default(mut self) -> Self {
        self.kit_default = true;
        self
    }

    /// Whether the command palette offers it (yes by default). Keys that only make
    /// sense where focus is (move in a list) say no.
    pub fn palette(mut self, offered: bool) -> Self {
        self.in_palette = offered;
        self
    }

    pub fn action(&self) -> &dyn Action {
        self.action.as_ref()
    }
    pub fn name(&self) -> &SharedString {
        &self.name
    }
    pub fn group_name(&self) -> &SharedString {
        &self.group
    }
    pub fn description_text(&self) -> Option<&SharedString> {
        self.description.as_ref()
    }
    pub fn context_name(&self) -> Option<&SharedString> {
        self.context.as_ref()
    }
    pub fn in_palette(&self) -> bool {
        self.in_palette
    }
    /// The keystrokes in GPUI's syntax.
    pub fn keystrokes(&self) -> &SharedString {
        &self.keystrokes
    }
    /// The keystrokes the user presses on the current layout, in GPUI's syntax: the
    /// registered ones, or their equivalent where the layout cannot type a character
    /// of them.
    pub fn typed_keystrokes(&self) -> &SharedString {
        self.typed.as_ref().unwrap_or(&self.keystrokes)
    }
    /// The keystrokes as Windows writes them, in the locale's key names and the
    /// layout's keys: `Ctrl+Shift+K`, `Strg+Umschalt+K`, `Strg+Umschalt+7` for `ctrl-/`
    /// on a German layout.
    pub fn keystroke_text(&self, names: &KeyNames) -> SharedString {
        keystroke_text(self.typed_keystrokes(), names)
    }
}

/// Why the registry refused a shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShortcutError {
    /// The keystroke is taken in that context by another shortcut.
    Clash {
        keystrokes: SharedString,
        context: Option<SharedString>,
        taken_by: SharedString,
        refused: SharedString,
    },
    /// The same action is registered in that context already.
    Duplicate {
        name: SharedString,
        context: Option<SharedString>,
    },
    /// The keystroke or the context does not parse.
    Invalid { name: SharedString, reason: String },
}

impl fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = |context: &Option<SharedString>| match context {
            Some(context) => format!("in the \"{context}\" context"),
            None => "everywhere".to_string(),
        };
        match self {
            ShortcutError::Clash {
                keystrokes,
                context,
                taken_by,
                refused,
            } => write!(
                f,
                "shortcut clash: {} ({keystrokes}) {} is taken by \"{taken_by}\", so \"{refused}\" \
                 cannot have it; give one of them another keystroke or a narrower context",
                keystroke_text(keystrokes, &KeyNames::plain(Texts::default())),
                place(context),
            ),
            ShortcutError::Duplicate { name, context } => write!(
                f,
                "shortcut \"{name}\" is registered {} already",
                place(context)
            ),
            ShortcutError::Invalid { name, reason } => {
                write!(f, "shortcut \"{name}\" does not parse: {reason}")
            }
        }
    }
}

impl std::error::Error for ShortcutError {}

/// Every registered shortcut, in registration order.
#[derive(Default)]
struct Registry {
    shortcuts: Vec<Shortcut>,
}

impl Global for Registry {}

/// Register `shortcut` and bind it in the keymap, unless its keystroke is taken in the
/// same context (a clash), its action is registered there already, or it does not
/// parse. A refused shortcut is not bound. Apps usually call [`bind`], which treats a
/// refusal as the bug it is.
pub fn register(shortcut: Shortcut, cx: &mut App) -> Result<(), ShortcutError> {
    let strokes: Option<Vec<_>> = shortcut.keystrokes.split_whitespace().map(parse).collect();
    let strokes = match strokes {
        Some(strokes) if !strokes.is_empty() => strokes,
        _ => {
            return Err(ShortcutError::Invalid {
                name: shortcut.name.clone(),
                reason: format!("\"{}\" is not a keystroke", shortcut.keystrokes),
            });
        }
    };
    let context = shortcut.context.clone().map(normalized_context);
    let predicate = match &context {
        Some(context) => match KeyBindingContextPredicate::parse(context) {
            Ok(predicate) => Some(Rc::new(predicate)),
            Err(error) => {
                return Err(ShortcutError::Invalid {
                    name: shortcut.name.clone(),
                    reason: format!("context \"{context}\": {error}"),
                });
            }
        },
        None => None,
    };
    let registry = cx.default_global::<Registry>();
    // The kit's own default for this action here gives way to the app's.
    let replaces = registry.shortcuts.iter().position(|other| {
        other.kit_default
            && !shortcut.kit_default
            && other.context.clone().map(normalized_context) == context
            && other.action.partial_eq(shortcut.action.as_ref())
    });
    for (ix, other) in registry.shortcuts.iter().enumerate() {
        if other.context.clone().map(normalized_context) != context || Some(ix) == replaces {
            continue;
        }
        if other.action.partial_eq(shortcut.action.as_ref()) {
            return Err(ShortcutError::Duplicate {
                name: shortcut.name.clone(),
                context,
            });
        }
        let other_strokes: Vec<_> = other
            .keystrokes
            .split_whitespace()
            .filter_map(parse)
            .collect();
        if same_strokes(&other_strokes, &strokes) {
            return Err(ShortcutError::Clash {
                keystrokes: shortcut.keystrokes.clone(),
                context,
                taken_by: other.name.clone(),
                refused: shortcut.name.clone(),
            });
        }
    }
    let binding = KeyBinding::load(
        &shortcut.keystrokes,
        shortcut.action.boxed_clone(),
        predicate,
        false,
        None,
        cx,
    )
    .map_err(|error| ShortcutError::Invalid {
        name: shortcut.name.clone(),
        reason: error.to_string(),
    })?;
    let mut shortcut = shortcut;
    let mut bindings = vec![binding];
    // A character the layout has no key for: bind the keys where a US layout has it.
    if let Some(typed) = layout_equivalent(&shortcut.keystrokes, cx) {
        let predicate = predicate_of(&context);
        if let Ok(binding) = KeyBinding::load(
            &typed,
            shortcut.action.boxed_clone(),
            predicate,
            false,
            None,
            cx,
        ) {
            shortcut.typed = Some(typed.into());
            bindings.push(binding);
        }
    }
    let shortcuts = &mut cx.default_global::<Registry>().shortcuts;
    match replaces {
        Some(ix) => shortcuts[ix] = shortcut,
        None => shortcuts.push(shortcut),
    }
    cx.bind_keys(bindings);
    Ok(())
}

/// Register each shortcut. A refusal is a bug in the app: debug builds panic with the
/// reason (the clash names both shortcuts), release builds log it and go on without
/// the refused one.
pub fn bind(shortcuts: impl IntoIterator<Item = Shortcut>, cx: &mut App) {
    for shortcut in shortcuts {
        if let Err(error) = register(shortcut, cx) {
            if cfg!(debug_assertions) {
                panic!("{error}");
            }
            tracing::error!("{error}");
        }
    }
}

/// Every registered shortcut, in registration order.
pub fn shortcuts(cx: &App) -> Vec<Shortcut> {
    cx.try_global::<Registry>()
        .map(|r| r.shortcuts.clone())
        .unwrap_or_default()
}

/// The registered shortcut for `action` (the first, if it is registered in several
/// contexts).
pub fn shortcut_for(action: &dyn Action, cx: &App) -> Option<Shortcut> {
    cx.try_global::<Registry>()?
        .shortcuts
        .iter()
        .find(|s| s.action.partial_eq(action))
        .cloned()
}

/// The keystroke text for `action` as Windows writes it (`Ctrl+K`), for a menu item
/// or a tooltip; `None` when it is not registered.
pub fn shortcut_text(action: &dyn Action, cx: &App) -> Option<SharedString> {
    shortcut_for(action, cx).map(|s| s.keystroke_text(&KeyNames::of(cx)))
}

/// Give the registered shortcut for `action` a new name and description, for an app
/// whose shortcut names follow the locale: call it from [`crate::l10n::observe_app`].
/// Its keystroke, group and context stay.
pub fn rename(
    action: &dyn Action,
    name: impl Into<SharedString>,
    description: Option<SharedString>,
    cx: &mut App,
) {
    let name = name.into();
    if let Some(shortcut) = cx
        .default_global::<Registry>()
        .shortcuts
        .iter_mut()
        .find(|s| s.action.partial_eq(action))
    {
        shortcut.name = name;
        shortcut.description = description;
    }
}

/// Give every registered shortcut for the action of `words` the words `words` has: its
/// name, description and group, built again in the language the app now speaks (call
/// it from [`crate::l10n::observe_app`]). Keystrokes, contexts and the palette flag
/// stay as registered.
pub fn reword(words: Shortcut, cx: &mut App) {
    let registry = cx.default_global::<Registry>();
    for shortcut in registry
        .shortcuts
        .iter_mut()
        .filter(|s| s.action.partial_eq(words.action.as_ref()))
    {
        shortcut.name = words.name.clone();
        shortcut.description = words.description.clone();
        shortcut.group = words.group.clone();
    }
}

/// [`rename`] a shortcut the kit registered as its default, unless an app replaced it
/// with its own: the kit's words follow the locale, the app's are the app's.
pub(crate) fn rename_default(
    action: &dyn Action,
    name: impl Into<SharedString>,
    description: Option<SharedString>,
    cx: &mut App,
) {
    if shortcut_for(action, cx).is_some_and(|s| s.kit_default) {
        rename(action, name, description, cx);
    }
}

/// A tooltip naming what a control does with its shortcut in key caps, the keystroke
/// read from the registry: `tooltip("Search", &OpenPalette, ...)`.
pub fn tooltip(
    label: impl Into<SharedString>,
    action: &dyn Action,
    window: &mut Window,
    cx: &mut App,
) -> crate::gpui::AnyView {
    tooltip_for(label, Some(action), window, cx)
}

/// The kit's tooltip: what a control does, with the shortcut of `action` in key caps
/// when it has one in the registry.
pub fn tooltip_for(
    label: impl Into<SharedString>,
    action: Option<&dyn Action>,
    window: &mut Window,
    cx: &mut App,
) -> crate::gpui::AnyView {
    use crate::gpui::component::kbd::Kbd;
    use crate::gpui::component::tooltip::Tooltip;
    Tooltip::new(label.into())
        .key_binding(action.and_then(|a| shortcut_text(a, cx)).map(Kbd::label))
        .build(window, cx)
}

/// A context's predicate again, for a second binding (it parsed for the first).
fn predicate_of(context: &Option<SharedString>) -> Option<Rc<KeyBindingContextPredicate>> {
    context
        .as_ref()
        .and_then(|c| KeyBindingContextPredicate::parse(c).ok())
        .map(Rc::new)
}

/// Whitespace inside a context predicate does not make it another context.
fn normalized_context(context: SharedString) -> SharedString {
    let trimmed: String = context.split_whitespace().collect::<Vec<_>>().join(" ");
    trimmed.into()
}

fn same_strokes(a: &[crate::gpui::Keystroke], b: &[crate::gpui::Keystroke]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a.modifiers == b.modifiers && a.key == b.key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{self, TestAppContext, actions};

    actions!(registry_test, [Search, Rename, Remove, Copy]);

    #[gpui::test]
    fn a_clash_is_refused_with_both_names(cx: &mut TestAppContext) {
        cx.update(|cx| {
            register(Shortcut::new(Search, "ctrl-k", "Search everything"), cx).unwrap();
            let error =
                register(Shortcut::new(Rename, "ctrl-k", "Rename the order"), cx).unwrap_err();
            assert!(matches!(error, ShortcutError::Clash { .. }));
            let message = error.to_string();
            assert!(message.contains("Ctrl+K"), "{message}");
            assert!(message.contains("Search everything"), "{message}");
            assert!(message.contains("Rename the order"), "{message}");
            // The refused one is neither listed nor bound.
            assert_eq!(shortcuts(cx).len(), 1);
            assert!(shortcut_text(&Rename, cx).is_none());
            let bound = cx
                .key_bindings()
                .borrow()
                .bindings_for_action(&Rename)
                .count();
            assert_eq!(bound, 0);
        });
    }

    #[gpui::test]
    fn the_same_keystroke_in_another_context_is_no_clash(cx: &mut TestAppContext) {
        cx.update(|cx| {
            register(Shortcut::new(Search, "ctrl-k", "Search everything"), cx).unwrap();
            register(
                Shortcut::new(Rename, "ctrl-k", "Rename the order").context("Table"),
                cx,
            )
            .unwrap();
            // Written differently, the same keystroke: still a clash.
            register(Shortcut::new(Remove, "alt-ctrl-d", "Delete the order"), cx).unwrap();
            let error =
                register(Shortcut::new(Copy, "ctrl-alt-d", "Copy the order"), cx).unwrap_err();
            assert!(matches!(error, ShortcutError::Clash { .. }), "{error}");
            let error = register(
                Shortcut::new(Copy, "ctrl-k", "Copy the order").context(" Table "),
                cx,
            )
            .unwrap_err();
            assert!(matches!(error, ShortcutError::Clash { .. }), "{error}");
        });
    }

    #[gpui::test]
    fn an_action_registers_once_per_context(cx: &mut TestAppContext) {
        cx.update(|cx| {
            register(Shortcut::new(Search, "ctrl-k", "Search everything"), cx).unwrap();
            let error =
                register(Shortcut::new(Search, "ctrl-f", "Search everything"), cx).unwrap_err();
            assert!(matches!(error, ShortcutError::Duplicate { .. }));
        });
    }

    #[gpui::test]
    #[should_panic(expected = "shortcut clash")]
    fn bind_panics_on_a_clash_in_debug_builds(cx: &mut TestAppContext) {
        cx.update(|cx| {
            bind(
                [
                    Shortcut::new(Search, "ctrl-k", "Search everything"),
                    Shortcut::new(Rename, "ctrl-k", "Rename the order"),
                ],
                cx,
            );
        });
    }

    #[gpui::test]
    fn menus_and_tooltips_read_the_text(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::l10n::set_locale(crate::l10n::Locale::EN, cx);
            register(
                Shortcut::new(Rename, "ctrl-shift-r", "Rename the order").group("Orders"),
                cx,
            )
            .unwrap();
            assert_eq!(shortcut_text(&Rename, cx).unwrap(), "Ctrl+Shift+R");
            let item = crate::overlay::MenuItem::new("Rename").shortcut_for(&Rename, cx);
            assert_eq!(item.shortcut_label().unwrap(), "Ctrl+Shift+R");
        });
    }

    #[gpui::test]
    fn an_unparsable_keystroke_is_refused(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let error =
                register(Shortcut::new(Search, "ctrl-k-x", "Search everything"), cx).unwrap_err();
            assert!(matches!(error, ShortcutError::Invalid { .. }), "{error}");
        });
    }
}
