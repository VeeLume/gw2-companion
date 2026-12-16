use std::rc::Rc;

use super::{Button, ButtonVariant, Handler, TypeScale as _, icon};
use crate::gpui::prelude::*;
use crate::gpui::{AnyElement, App, ClickEvent, Div, ElementId, SharedString, Window, div, px};
use crate::icons::{Icon, IconSize};
use crate::l10n::kt;
use crate::{Tone, space, tokens};

/// One line of status text (body, toned).
pub fn status_text(tone: Tone, text: impl Into<SharedString>, cx: &App) -> Div {
    // Status text, not the fills: a bright warning fill is unreadable as text in light.
    let color = tone.text(&tokens(cx).color);
    div().type_body().text_color(color).child(text.into())
}

/// Nothing here yet, said to the user: an invitation, not an error. (The Svelte
/// `Placeholder`.) The plain form of [`EmptyState::nothing_yet`], without an icon or
/// action. For a spot in a screen that is not built yet, see [`placeholder`].
pub fn empty_state(title: impl Into<SharedString>, body: impl Into<SharedString>, cx: &App) -> Div {
    empty_layout(None, title.into(), Some(body.into()), cx)
}

fn empty_layout(
    leading: Option<AnyElement>,
    title: SharedString,
    body: Option<SharedString>,
    cx: &App,
) -> Div {
    let c = tokens(cx).color;
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(space::S4)
        .p(space::S48)
        .children(leading.map(|leading| div().pb(space::S4).child(leading)))
        .child(div().type_heading().text_color(c.foreground).child(title))
        .children(body.map(|body| div().type_body().text_color(c.muted_foreground).child(body)))
}

/// Which of the three things an empty list or section says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyVoice {
    /// There is nothing yet ("No orders yet"): the body says how things come about,
    /// and the action makes the first ("New order").
    NothingYet,
    /// There is, but a filter hides all of it ("No orders match these filters"),
    /// with "Clear filters".
    NoMatches,
    /// Everything is done ("All caught up"): good news, no action needed.
    AllDone,
}

/// An empty list or section, in one of three voices ([`EmptyVoice`]), each with its
/// own icon and action: never an error, and never a bare "No data".
#[derive(IntoElement)]
pub struct EmptyState {
    id: ElementId,
    voice: EmptyVoice,
    title: SharedString,
    body: Option<SharedString>,
    icon: Option<Icon>,
    action: Option<(Option<SharedString>, Handler<ClickEvent>)>,
    compact: bool,
}

impl EmptyState {
    fn new(id: impl Into<ElementId>, voice: EmptyVoice, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            voice,
            title: title.into(),
            body: None,
            icon: None,
            action: None,
            compact: false,
        }
    }

    /// Nothing yet ("No orders yet"); give the body that says how things come about
    /// and the action that makes the first.
    pub fn nothing_yet(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self::new(id, EmptyVoice::NothingYet, title)
    }

    /// A filter hides everything ("No orders match these filters"); give
    /// [`EmptyState::on_clear`].
    pub fn no_matches(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self::new(id, EmptyVoice::NoMatches, title)
    }

    /// All done ("All caught up"): no action.
    pub fn all_done(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self::new(id, EmptyVoice::AllDone, title)
    }

    pub fn voice(&self) -> EmptyVoice {
        self.voice
    }

    /// A sentence under the title.
    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// The icon of the things that are missing (an order's [`Icon::Document`]); the
    /// other voices have their own (a filter, a tick).
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The action that makes the first thing ("New order"), a primary button.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((Some(label.into()), Rc::new(f)));
        self
    }

    /// For a small place (a dashboard widget): less room around it, so a narrow card
    /// keeps its words on few lines.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// "Clear filters", for [`EmptyState::no_matches`].
    pub fn on_clear(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.action = Some((None, Rc::new(f)));
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = tokens(cx).color;
        let glyph = match self.voice {
            EmptyVoice::NothingYet => self.icon.map(|i| icon(i).color(c.role.muted)),
            EmptyVoice::NoMatches => {
                Some(icon(self.icon.unwrap_or(Icon::Filter)).color(c.role.muted))
            }
            EmptyVoice::AllDone => Some(
                icon(self.icon.unwrap_or(Icon::Success))
                    .fill()
                    .color(c.role.good.text),
            ),
        };
        let variant = match self.voice {
            EmptyVoice::NothingYet => ButtonVariant::Primary,
            EmptyVoice::NoMatches | EmptyVoice::AllDone => ButtonVariant::Outline,
        };
        let action = self.action.map(|(label, f)| {
            let label = label.unwrap_or_else(|| kt!(cx, "kit-empty-clear-filters").into());
            div().pt(space::S8).child(
                Button::new("action", label)
                    .variant(variant)
                    .on_click(move |event, window, cx| f(event, window, cx)),
            )
        });
        let leading = glyph.map(|glyph| glyph.size(IconSize::Control).into_any_element());
        // Tests find an empty state by its id, as they find a list row.
        let selector = format!("empty-state-{}", self.id);
        div().id(self.id).debug_selector(move || selector).child(
            empty_layout(leading, self.title, self.body, cx)
                .map(|el| {
                    if self.compact {
                        el.px(space::S8).py(space::S12).text_center()
                    } else {
                        el.py(space::S32)
                    }
                })
                .children(action),
        )
    }
}

/// Development only: marks where a part of a screen will go, and what it will be.
/// Dashed and tinted, so it is never mistaken for finished UI; size it like the part it
/// stands in for. It does not exist in release builds, so a release with one left in
/// does not compile.
#[cfg(debug_assertions)]
pub fn placeholder(what: impl Into<SharedString>, cx: &App) -> Div {
    let t = tokens(cx);
    let c = t.color;
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(space::S2)
        .min_h(px(64.))
        .p(space::S12)
        .rounded(t.radius_surface)
        .border_1()
        .border_dashed()
        .border_color(c.role.warn.text)
        .bg(c.role.warn.tint)
        .child(
            div()
                .type_caption()
                .medium()
                .text_color(c.role.warn.text)
                .child("PLACEHOLDER"),
        )
        .child(
            div()
                .type_body()
                .text_color(c.muted_foreground)
                .child(what.into()),
        )
}
