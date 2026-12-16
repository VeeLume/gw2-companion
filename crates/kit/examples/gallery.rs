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
    Button, ButtonSize, ButtonVariant, DataRow, Fact, NavItem, NavRail, Segmented, SegmentedOption,
    SettingsCategory, SettingsList, Switch, TextField, Tone, TypeScale as _, badge, card,
    empty_state, facts, icon, loading, page, page_heading, scroll_area, section_header,
    settings_page, settings_row, settings_section, skeleton, skeleton_facts, skeleton_rows,
    status_text, text_field_state,
};
use veelume_kit::theme::{self, Palette};
use veelume_kit::{Appearance, ColorScheme, Density, Tokens, dev::DevFlags, space, tokens};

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
            key: text_field_state("Paste your API key", true, window, cx),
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

    fn scheme_control(&self, cx: &mut Context<'_, Self>) -> Segmented<ColorScheme> {
        Segmented::new(
            "scheme",
            vec![
                SegmentedOption::new(ColorScheme::Light, "Light"),
                SegmentedOption::new(ColorScheme::Dark, "Dark"),
                SegmentedOption::new(ColorScheme::System, "System"),
            ],
            self.appearance.scheme,
        )
        .on_change(cx.listener(|this, scheme: &ColorScheme, window, cx| {
            this.set_appearance(
                Appearance {
                    scheme: *scheme,
                    ..this.appearance
                },
                window,
                cx,
            );
        }))
    }

    fn density_control(&self, cx: &mut Context<'_, Self>) -> Segmented<Density> {
        Segmented::new(
            "density",
            vec![
                SegmentedOption::new(Density::Compact, "Compact"),
                SegmentedOption::new(Density::Comfortable, "Comfortable"),
            ],
            self.appearance.density,
        )
        .on_change(cx.listener(|this, density: &Density, window, cx| {
            this.set_appearance(
                Appearance {
                    density: *density,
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
                    .gap(space::S4)
                    .child(div().type_title(cx).child("Title: a page's name"))
                    .child(div().type_heading().child("Heading: bars and sections"))
                    .child(div().type_label().child("Label: controls and row labels"))
                    .child(div().type_body().child("Body: most of the interface."))
                    .child(
                        div()
                            .flex()
                            .gap(space::S16)
                            .child(div().type_figure().child("1,111,111"))
                            .child(div().type_figure().child("8,808,080"))
                            .child(div().type_body().child("1,111,111 proportional")),
                    )
                    .child(
                        div()
                            .type_caption()
                            .text_color(t.color.muted_foreground)
                            .child("Caption: what a setting does."),
                    ),
            )
            .child(section("Metrics"))
            .child(metrics_table(&t))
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
            .child(section("Data"))
            .child(
                card(cx)
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().type_lg().medium().child("Account.1234"))
                            .child(badge("Commander", cx)),
                    )
                    .child(facts(
                        [
                            Fact::new("Achievement points", "2,542"),
                            Fact::new("WvW rank", "63"),
                            Fact::new("Played", "2,445 h"),
                        ],
                        cx,
                    ))
                    .child(section_header("Wallet", Some("59".into()), cx))
                    .child(DataRow::new("Karma", "1,674,050"))
                    .child(DataRow::new("Basic materials", "21,880").detail("84 kinds")),
            )
            .child(section("States"))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        Button::new("g-saving", "Save")
                            .size(ButtonSize::Field)
                            .loading(true),
                    )
                    .child(
                        Button::new("g-refreshing", "Refresh")
                            .icon(icon(IconName::RefreshCw))
                            .variant(ButtonVariant::Outline)
                            .loading(true),
                    ),
            )
            .child(card(cx).child(loading(cx)))
            .child(
                card(cx)
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(skeleton(px(160.), px(20.)))
                    .child(skeleton_facts(3))
                    .child(skeleton_rows(3)),
            )
            .child(card(cx).child(empty_state(
                "Nothing here yet",
                "This screen arrives with a later milestone.",
                cx,
            )))
            .children(dev_placeholder(cx))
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
                    "'Compact' shows more at once; 'Comfortable' gives text and controls more room."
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

/// The density's set, each as a bar of its size beside its name.
fn metrics_table(t: &Tokens) -> gpui::Div {
    let m = t.metrics;
    let rows = [
        ("Text unit", m.unit),
        ("Control", m.control),
        ("Two-line row", m.list_row),
        ("Table row", m.table_row),
        ("Nav item", m.nav_item),
        ("Title bar", m.title_bar),
        ("Padding", m.padding),
        ("Gap", m.gap),
    ];
    div()
        .flex()
        .flex_wrap()
        .items_end()
        .gap(space::S16)
        .children(rows.into_iter().map(|(name, size)| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(space::S4)
                .child(
                    div()
                        .w(px(48.))
                        .h(size)
                        .rounded(t.radius_control)
                        .bg(t.color.accent),
                )
                .child(div().type_caption().child(name))
                .child(
                    div()
                        .type_figure()
                        .text_color(t.color.muted_foreground)
                        .child(format!("{} px", f32::from(size))),
                )
        }))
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
            .type_root(cx)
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
            density: flags.density.unwrap_or_default(),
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

/// The development placeholder exists in debug builds only (a release with one left in
/// does not compile), so the gallery shows it only there.
#[cfg(debug_assertions)]
fn dev_placeholder(cx: &App) -> Option<gpui::Div> {
    Some(veelume_kit::parts::placeholder("Wallet history chart, 240 px tall", cx).h(px(240.)))
}

#[cfg(not(debug_assertions))]
fn dev_placeholder(_cx: &App) -> Option<gpui::Div> {
    None
}
