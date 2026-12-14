//! The kit gallery: every part in its states, under the current appearance.
//! What `apps/demo`'s `/gallery` is to the Svelte kit.
//!
//! ```text
//! cargo run -p veelume-kit --example gallery
//! cargo run -p veelume-kit --example gallery --features snapshot -- --snapshot gallery.png --scheme dark
//! ```
//! `--page parts|settings` picks the page.

use veelume_kit::gpui::assets::IconName;
use veelume_kit::gpui::component::input::InputState;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{self, App, Context, Entity, SharedString, Window, WindowOptions, div, px};
use veelume_kit::parts::{
    Button, ButtonSize, ButtonVariant, NavItem, NavRail, Segmented, SegmentedOption,
    SettingsCategory, SettingsList, Switch, TextField, Tone, TypeScale as _, card, icon, loading,
    page, page_heading, placeholder, scroll_area, settings_page, settings_row, settings_section,
    status_text, text_field_state,
};
use veelume_kit::theme::{self, Palette};
use veelume_kit::{Appearance, ColorScheme, Density, dev::DevFlags, tokens};

struct Gallery {
    appearance: Appearance,
    page: SharedString,
    category: SharedString,
    switch_on: bool,
    key: Entity<InputState>,
}

impl Gallery {
    fn new(
        appearance: Appearance,
        page: SharedString,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        Self {
            appearance,
            page,
            category: "appearance".into(),
            switch_on: true,
            key: text_field_state("Paste your API key…", true, window, cx),
        }
    }

    fn set_appearance(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.appearance = appearance;
        theme::apply(appearance, Some(window), cx);
        cx.notify();
    }

    fn scheme_control(&self, cx: &mut Context<'_, Self>) -> Segmented {
        let value = match self.appearance.scheme {
            ColorScheme::Light => "light",
            ColorScheme::Dark => "dark",
            ColorScheme::System => "system",
        };
        Segmented::new(
            "scheme",
            vec![
                SegmentedOption::new("light", "Light"),
                SegmentedOption::new("dark", "Dark"),
                SegmentedOption::new("system", "System"),
            ],
            value,
        )
        .on_change(cx.listener(|this, value: &SharedString, window, cx| {
            let scheme = match value.as_ref() {
                "light" => ColorScheme::Light,
                "dark" => ColorScheme::Dark,
                _ => ColorScheme::System,
            };
            this.set_appearance(
                Appearance {
                    scheme,
                    ..this.appearance
                },
                window,
                cx,
            );
        }))
    }

    fn density_control(&self, cx: &mut Context<'_, Self>) -> Segmented {
        let value = if self.appearance.density == Density::Compact {
            "compact"
        } else {
            "comfortable"
        };
        Segmented::new(
            "density",
            vec![
                SegmentedOption::new("comfortable", "Comfortable"),
                SegmentedOption::new("compact", "Compact"),
            ],
            value,
        )
        .on_change(cx.listener(|this, value: &SharedString, window, cx| {
            let density = if value.as_ref() == "compact" {
                Density::Compact
            } else {
                Density::Comfortable
            };
            this.set_appearance(
                Appearance {
                    density,
                    ..this.appearance
                },
                window,
                cx,
            );
        }))
    }

    fn parts_page(&mut self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let section = |title: &'static str| {
            div()
                .pt(px(8.))
                .type_xs()
                .medium()
                .text_color(t.color.muted_foreground)
                .child(title.to_uppercase())
        };
        let swatches = palette_swatches(&t.color);
        page(cx)
            .child(page_heading("Gallery"))
            .child(section("Appearance"))
            .child(
                card(cx).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(settings_row(
                            "Theme",
                            Some("'System' follows the device's setting.".into()),
                            self.scheme_control(cx),
                            cx,
                        ))
                        .child(settings_row(
                            "Density",
                            Some("Every control's height follows it.".into()),
                            self.density_control(cx),
                            cx,
                        )),
                ),
            )
            .child(section("Palette"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(swatches.into_iter().map(|(name, color)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .w(px(112.))
                            .child(
                                div()
                                    .h(px(40.))
                                    .rounded(t.radius_md)
                                    .border_1()
                                    .border_color(t.color.border)
                                    .bg(color),
                            )
                            .child(
                                div()
                                    .type_xs()
                                    .text_color(t.color.muted_foreground)
                                    .child(name),
                            )
                    })),
            )
            .child(section("Type"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().type_2xl().semibold().child("Page heading 2xl"))
                    .child(div().type_lg().medium().child("Value lg"))
                    .child(div().type_base().semibold().child("Bar title base"))
                    .child(div().type_sm().child("Body sm: most of the interface."))
                    .child(
                        div()
                            .type_xs()
                            .text_color(t.color.muted_foreground)
                            .child("Hint xs: what a setting does."),
                    ),
            )
            .child(section("Buttons"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(Button::new("b-primary", "Primary").on_click(|_, _, _| {}))
                    .child(
                        Button::new("b-outline", "Outline")
                            .variant(ButtonVariant::Outline)
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        Button::new("b-ghost", "Ghost")
                            .variant(ButtonVariant::Ghost)
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        Button::new("b-destructive", "Delete")
                            .variant(ButtonVariant::Destructive)
                            .on_click(|_, _, _| {}),
                    )
                    .child(Button::new("b-disabled", "Disabled").disabled(true))
                    .child(
                        Button::new("b-icon", "Refresh")
                            .icon(icon(IconName::RefreshCw))
                            .variant(ButtonVariant::Outline)
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        Button::icon_only("b-only", icon(IconName::Settings))
                            .on_click(|_, _, _| {}),
                    ),
            )
            .child(section("Field"))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .w(px(384.))
                    .child(TextField::new(&self.key))
                    .child(
                        Button::new("b-save", "Save")
                            .size(ButtonSize::Field)
                            .on_click(|_, _, _| {}),
                    ),
            )
            .child(section("Switch"))
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .items_center()
                    .child(Switch::new("s-live", self.switch_on).on_change(cx.listener(
                        |this, on: &bool, _, cx| {
                            this.switch_on = *on;
                            cx.notify();
                        },
                    )))
                    .child(Switch::new("s-off", false).on_change(|_, _, _| {}))
                    .child(Switch::new("s-disabled", true).disabled(true)),
            )
            .child(section("Status"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(status_text(Tone::Muted, "A key is saved.", cx))
                    .child(status_text(
                        Tone::Success,
                        "API key validated and saved.",
                        cx,
                    ))
                    .child(status_text(
                        Tone::Warning,
                        "The key lacks the wallet permission.",
                        cx,
                    ))
                    .child(status_text(Tone::Destructive, "Invalid access token.", cx)),
            )
            .child(section("States"))
            .child(card(cx).child(loading("Loading account…", cx)))
            .child(card(cx).child(placeholder(
                "Nothing here yet",
                "This screen arrives with a later milestone.",
                cx,
            )))
    }

    fn settings_demo(&mut self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let c = tokens(cx).color;
        let categories = vec![
            SettingsCategory::new("api-key", "API key", IconName::KeyRound)
                .description("The account this app reads"),
            SettingsCategory::new("appearance", "Appearance", IconName::Palette)
                .description("Theme and density"),
            SettingsCategory::new("desktop", "Desktop", IconName::Monitor)
                .description("Tray and startup"),
        ];
        let content = settings_section(None, None, true, cx)
            .child(settings_row(
                "Theme",
                Some("'System' follows the device's setting.".into()),
                self.scheme_control(cx),
                cx,
            ))
            .child(settings_row(
                "Density",
                Some(
                    "'Comfortable' is larger and finger-friendly; 'Compact' shows more at once."
                        .into(),
                ),
                self.density_control(cx),
                cx,
            ));
        let desktop = settings_section(Some("Window".into()), None, false, cx).child(settings_row(
            "Close to tray",
            Some("Closing the window hides it instead of quitting.".into()),
            Switch::new("close-to-tray", self.switch_on).on_change(cx.listener(
                |this, on: &bool, _, cx| {
                    this.switch_on = *on;
                    cx.notify();
                },
            )),
            cx,
        ));
        div()
            .flex()
            .size_full()
            .child(
                div()
                    .w(px(320.))
                    .flex_none()
                    .h_full()
                    .border_r_1()
                    .border_color(c.border)
                    .child(
                        SettingsList::new("Settings", categories)
                            .active(self.category.clone())
                            .on_select(cx.listener(|this, id: &SharedString, _, cx| {
                                this.category = id.clone();
                                cx.notify();
                            })),
                    ),
            )
            .child(div().flex_1().min_w_0().h_full().child(settings_page(
                "Appearance",
                None,
                div().flex().flex_col().child(content).child(desktop),
                cx,
            )))
    }
}

fn palette_swatches(p: &Palette) -> Vec<(&'static str, gpui::Hsla)> {
    vec![
        ("background", p.background),
        ("card", p.card),
        ("muted", p.muted),
        ("accent", p.accent),
        ("primary", p.primary),
        ("secondary", p.secondary),
        ("border", p.border),
        ("ring", p.ring),
        ("destructive", p.destructive),
        ("warning", p.warning),
        ("success", p.success),
        ("muted fg", p.muted_foreground),
    ]
}

impl Render for Gallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let c = tokens(cx).color;
        let nav = vec![
            NavItem::new("parts", "Parts", IconName::LayoutGrid),
            NavItem::new("settings", "Settings", IconName::Settings2),
        ];
        let body = if self.page.as_ref() == "settings" {
            self.settings_demo(cx).into_any_element()
        } else {
            scroll_area("gallery-scroll")
                .child(self.parts_page(cx))
                .into_any_element()
        };
        div()
            .flex()
            .size_full()
            .bg(c.background)
            .text_color(c.foreground)
            .child(
                NavRail::new(nav)
                    .footer(vec![NavItem::new(
                        "settings-footer",
                        "Settings",
                        IconName::Settings,
                    )])
                    .active(self.page.clone())
                    .on_select(cx.listener(|this, id: &SharedString, _, cx| {
                        this.page = if id.as_ref() == "parts" {
                            "parts".into()
                        } else {
                            "settings".into()
                        };
                        cx.notify();
                    })),
            )
            .child(div().flex_1().min_w_0().h_full().child(body))
    }
}

fn main() {
    let flags = DevFlags::from_args(std::env::args().skip(1));
    veelume_kit::application().run(move |cx: &mut App| {
        veelume_kit::init(cx);
        let appearance = Appearance {
            scheme: flags.scheme.unwrap_or(ColorScheme::System),
            density: flags.density.unwrap_or(Density::Comfortable),
            ..Appearance::default()
        };
        theme::apply(appearance, None, cx);
        let page: SharedString = flags
            .value_of("--page")
            .unwrap_or("parts")
            .to_string()
            .into();
        let options = WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
                None,
                gpui::size(px(1100.), px(800.)),
                cx,
            ))),
            ..Default::default()
        };
        veelume_kit::dev::open_window(&flags, options, cx, move |window, cx| {
            cx.new(|cx| Gallery::new(appearance, page, window, cx))
        })
        .detach();
        if !flags.test_window {
            cx.activate(true);
        }
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
    });
}
