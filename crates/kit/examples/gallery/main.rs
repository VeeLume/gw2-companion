//! The kit gallery: every part in its states, under the current appearance.
//! What `apps/demo`'s `/gallery` is to the Svelte kit.
//!
//! ```text
//! cargo run -p veelume-kit --example gallery
//! cargo run -p veelume-kit --example gallery --features snapshot -- --snapshot gallery.png --scheme dark
//! ```
//! `--page parts|settings|icons` picks the page.
//! `--page overlays`: every overlay; `--open <overlay>` opens one (see `overlays.rs`).
//! `--page chrome`: the app frame at each breakpoint. `--chrome` draws the gallery
//! itself in the frame (own title bar, sidebar); `--width <px>` sizes the window.
//! `--page data`: the data ladder (list, aligned rows, table, tiles, visuals, skeletons).
//! `--page states`: the states around data; `--state details` opens the failed page's Details.
//! `--page keyboard`: focus ring, list keys, shortcuts page; `--open palette` (see `keyboard.rs`).
//! `--page search`: search and filter on 80 orders; `--open panel` opens the Filters panel.
//! `--page dashboard`: a dashboard; `--open add-menu|widget-menu`, `--state loading|failed|empty|refreshing|refresh-failed`.
//! `--page forms`: forms saved together and as you go; `--form-state` (see `forms.rs`).
//! `--page notify`: the bell, activities and notifications; `--open center|progress|toasts`.
//! `--page panes`: a list page with its bar and the record's pane; a record's pane
//! header, actions and views; a list's foot with its data's status.
//! `--page values`: calculated values and a list of values; `--values-state editing|loaded`.
//! `--locale de`: the kit's words (and the gallery's own frame) in German; the Language
//! control on the Parts page switches while running.

mod chrome;
mod dashboard;
mod data;
mod forms;
mod keyboard;
mod notify;
mod overlays;
mod panes;
mod search;
mod states;
mod values;

use veelume_kit::gpui::assets::IconName;
use veelume_kit::gpui::component::checkbox::Checkbox;
use veelume_kit::gpui::component::input::InputState;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{self, App, Context, Entity, SharedString, Window, WindowOptions, div, px};
use veelume_kit::l10n::{self, Locale};
use veelume_kit::parts::{
    AnyIcon, Button, ButtonSize, ButtonVariant, DataRow, Fact, Icon, IconSize, IconWeight, NavItem,
    NavRail, PageWidth, Segmented, SegmentedOption, SettingsCategory, SettingsList, Switch,
    TextField, Tone, TypeScale as _, badge, bar, card, empty_state, facts, icon, loading, page,
    page_heading, page_of, scroll_area, section_header, settings_page, settings_row,
    settings_section, skeleton, skeleton_facts, skeleton_rows, status_text, text_field_state,
    toolbar,
};
use veelume_kit::t;
use veelume_kit::theme::{self, Palette};

veelume_kit::catalogue! {
    /// The gallery's own words, an app catalogue beside the kit's: its pages and its
    /// appearance controls. The sample content stays English.
    Words {
        "en" => include_str!("locales/en.ftl"),
        "de" => include_str!("locales/de.ftl"),
    }
}
use veelume_kit::{Appearance, ColorScheme, Density, Tokens, dev::DevFlags, space, tokens};

struct Gallery {
    appearance: Appearance,
    page: SharedString,
    category: SharedString,
    switch_on: bool,
    key: Entity<InputState>,
    search: Entity<InputState>,
    chrome: Option<Entity<chrome::ChromePage>>,
    framed: Option<veelume_kit::parts::Backdrop>,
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
            search: text_field_state("Search orders by number or customer", false, window, cx),
            chrome: None,
            framed: None,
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
                SegmentedOption::new(ColorScheme::Light, t!(cx, Words, "theme-light")),
                SegmentedOption::new(ColorScheme::Dark, t!(cx, Words, "theme-dark")),
                SegmentedOption::new(ColorScheme::System, t!(cx, Words, "theme-system")),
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
                SegmentedOption::new(Density::Compact, t!(cx, Words, "density-compact")),
                SegmentedOption::new(Density::Comfortable, t!(cx, Words, "density-comfortable")),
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

    /// The language the kit (and the gallery's frame) speaks: switching redraws every
    /// window in it.
    fn language_control(&self, cx: &mut Context<'_, Self>) -> Segmented<Locale> {
        let options = l10n::languages(cx)
            .into_iter()
            .map(|locale| SegmentedOption::new(locale, l10n::language_name(locale, cx)))
            .collect();
        let current = Locale::current(cx);
        let shown = if current.is("de") {
            Locale::DE
        } else {
            Locale::EN
        };
        Segmented::new("language", options, shown)
            .on_change(cx.listener(|_, locale: &Locale, _, cx| l10n::set_locale(*locale, cx)))
    }

    fn parts_page(&mut self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let section = |title: &str| {
            div()
                .pt(px(8.))
                .type_xs()
                .medium()
                .text_color(t.color.muted_foreground)
                .child(title.to_uppercase())
        };
        let swatches = palette_swatches(&t.color);
        page(cx)
            .child(page_heading(t!(cx, Words, "gallery-title")))
            .child(section(&t!(cx, Words, "section-appearance")))
            .child(
                card(cx).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(settings_row(
                            t!(cx, Words, "theme"),
                            Some(t!(cx, Words, "theme-hint").into()),
                            self.scheme_control(cx),
                            cx,
                        ))
                        .child(settings_row(
                            t!(cx, Words, "density"),
                            Some(t!(cx, Words, "density-hint").into()),
                            self.density_control(cx),
                            cx,
                        ))
                        .child(settings_row(
                            t!(cx, Words, "language"),
                            Some(t!(cx, Words, "language-hint").into()),
                            self.language_control(cx),
                            cx,
                        )),
                ),
            )
            .child(section(&t!(cx, Words, "section-palette")))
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
            .child(section("Bars"))
            .child(self.bars_sample(cx))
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
                    .child(status_text(Tone::Good, "API key validated and saved.", cx))
                    .child(status_text(
                        Tone::Warn,
                        "The key lacks the wallet permission.",
                        cx,
                    ))
                    .child(status_text(Tone::Bad, "Invalid access token.", cx)),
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

    /// The bars at the top of a page and the sections under them, in a small frame:
    /// a page header with its actions, a toolbar, then sections on the ground. Every
    /// bar is one height with the control centred, its content at the page padding.
    fn bars_sample(&mut self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let role = t.color.role;
        let row = |name: &'static str, value: &'static str| {
            div()
                .flex()
                .items_center()
                .h(t.metrics.table_row)
                .border_b_1()
                .border_color(role.divider)
                .child(div().flex_1().type_body().child(name))
                .child(div().type_figure().child(value))
        };
        div()
            .flex()
            .flex_col()
            .rounded(t.radius_panel)
            .border_1()
            .border_color(role.divider)
            .bg(role.layer)
            .overflow_hidden()
            .child(
                bar(cx)
                    .child(div().type_heading().child("All orders"))
                    .child(div().flex_1())
                    .child(
                        Button::new("bars-new", "New order")
                            .icon(icon(Icon::Add))
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        Button::new("bars-view", "View")
                            .variant(ButtonVariant::Outline)
                            .dropdown_caret(true)
                            .on_click(|_, _, _| {}),
                    ),
            )
            .child(
                toolbar(cx)
                    .child(div().flex_1().child(TextField::new(&self.search)))
                    .child(
                        Button::new("bars-filters", "Filters")
                            .icon(icon(Icon::Filter))
                            .variant(ButtonVariant::Outline)
                            .on_click(|_, _, _| {}),
                    )
                    .child(self.density_control(cx)),
            )
            .child(
                div()
                    .px(t.metrics.padding)
                    .pb(t.metrics.padding)
                    .flex()
                    .flex_col()
                    .gap(t.metrics.gap)
                    .child(
                        veelume_kit::parts::section(
                            section_header("Open", Some("2".into()), cx),
                            cx,
                        )
                        .child(row("1120 for Jonas Thorne", "€10,790.00"))
                        .child(row("1119 for Emil Yates", "€5,270.00")),
                    )
                    .child(
                        veelume_kit::parts::section(
                            section_header("Delivered", Some("1".into()), cx),
                            cx,
                        )
                        .child(row("1101 for Rafael Brennan", "€220.00")),
                    ),
            )
    }

    /// Every kit icon in both weights, the two sizes, and the Lucide icons
    /// gpui-component draws as the kit serves them (Phosphor, or Lucide where unmapped).
    fn icons_page(&mut self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = tokens(cx);
        let section = |title: &str| {
            div()
                .pt(px(8.))
                .type_xs()
                .medium()
                .text_color(t.color.muted_foreground)
                .child(title.to_uppercase())
        };
        let tile = |glyphs: gpui::AnyElement, name: SharedString, note: Option<&'static str>| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .w(px(112.))
                .py(px(8.))
                .rounded(t.radius_md)
                .border_1()
                .border_color(t.color.border)
                .child(glyphs)
                .child(div().type_xs().child(name))
                .children(note.map(|note| div().type_xs().text_color(t.color.warning).child(note)))
        };
        let kit_icons = Icon::ALL.iter().map(|&kit| {
            tile(
                div()
                    .flex()
                    .gap(px(12.))
                    .child(icon(kit).size(IconSize::Control))
                    .child(icon(kit).size(IconSize::Control).fill())
                    .into_any_element(),
                format!("{kit:?}").into(),
                None,
            )
        });
        let component_icons = COMPONENT_ICONS.iter().map(|&name| {
            let phosphor = AnyIcon::from(name)
                .path(IconWeight::Regular)
                .starts_with("phosphor/");
            tile(
                icon(name).size(IconSize::Control).into_any_element(),
                format!("{name:?}").into(),
                (!phosphor).then_some("Lucide"),
            )
        });
        page_of(PageWidth::Fill, cx)
            .child(page_heading("Icons"))
            .child(section("Sizes"))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(16.))
                    .child(icon(Icon::Settings).size(IconSize::Text))
                    .child(icon(Icon::Settings).size(IconSize::Control))
                    .child(icon(Icon::Settings).size(IconSize::Control).fill())
                    .child(icon(Icon::Success).fill().color(t.color.success))
                    .child(icon(Icon::Warning).fill().color(t.color.warning))
                    .child(icon(Icon::Failed).fill().color(t.color.destructive)),
            )
            .child(section("Kit icons"))
            .child(div().flex().flex_wrap().gap(px(8.)).children(kit_icons))
            .child(section("gpui-component"))
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(Checkbox::new("g-check-on").label("Checked").checked(true))
                    .child(Checkbox::new("g-check-off").label("Unchecked")),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(component_icons),
            )
    }

    fn settings_demo(&mut self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let c = tokens(cx).color;
        let categories = vec![
            SettingsCategory::new(
                "api-key",
                t!(cx, Words, "settings-api-key"),
                IconName::KeyRound,
            )
            .description(t!(cx, Words, "settings-api-key-description")),
            SettingsCategory::new(
                "appearance",
                t!(cx, Words, "section-appearance"),
                IconName::Palette,
            )
            .description(t!(cx, Words, "settings-appearance-description")),
            SettingsCategory::new(
                "desktop",
                t!(cx, Words, "settings-desktop"),
                IconName::Monitor,
            )
            .description(t!(cx, Words, "settings-desktop-description")),
        ];
        let content = settings_section(None, None, true, cx)
            .child(settings_row(
                t!(cx, Words, "theme"),
                Some(t!(cx, Words, "theme-hint").into()),
                self.scheme_control(cx),
                cx,
            ))
            .child(settings_row(
                t!(cx, Words, "density"),
                Some(t!(cx, Words, "density-hint-long").into()),
                self.density_control(cx),
                cx,
            ))
            .child(settings_row(
                t!(cx, Words, "language"),
                Some(t!(cx, Words, "language-hint").into()),
                self.language_control(cx),
                cx,
            ));
        let window_title = t!(cx, Words, "settings-window");
        let desktop =
            settings_section(Some(window_title.into()), None, false, cx).child(settings_row(
                t!(cx, Words, "settings-close-to-tray"),
                Some(t!(cx, Words, "settings-close-to-tray-hint").into()),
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
                        SettingsList::new(t!(cx, Words, "nav-settings"), categories)
                            .active(self.category.clone())
                            .on_select(cx.listener(|this, id: &SharedString, _, cx| {
                                this.category = id.clone();
                                cx.notify();
                            })),
                    ),
            )
            .child(div().flex_1().min_w_0().h_full().child(settings_page(
                t!(cx, Words, "section-appearance"),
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let c = tokens(cx).color;
        let nav = vec![
            NavItem::new("parts", t!(cx, Words, "nav-parts"), Icon::Dashboard),
            NavItem::new("icons", t!(cx, Words, "nav-icons"), Icon::Star),
            NavItem::new("data", t!(cx, Words, "nav-data"), Icon::Columns),
            NavItem::new("overlays", t!(cx, Words, "nav-overlays"), Icon::More),
            NavItem::new("forms", t!(cx, Words, "nav-forms"), Icon::Edit),
            NavItem::new(
                "settings",
                t!(cx, Words, "nav-settings"),
                IconName::Settings2,
            ),
            NavItem::new("chrome", t!(cx, Words, "nav-chrome"), Icon::Desktop),
            NavItem::new("states", t!(cx, Words, "nav-states"), Icon::Refresh),
            NavItem::new(
                "keyboard",
                t!(cx, Words, "nav-keyboard"),
                IconName::Keyboard,
            ),
            NavItem::new("search", t!(cx, Words, "nav-search"), Icon::Search),
            NavItem::new("dashboard", t!(cx, Words, "nav-dashboard"), Icon::Dashboard),
            NavItem::new("notify", t!(cx, Words, "nav-notify"), Icon::Notifications),
            NavItem::new("panes", t!(cx, Words, "nav-panes"), Icon::Sidebar),
            NavItem::new("values", t!(cx, Words, "nav-values"), Icon::Calculated),
        ];
        let body = if self.page.as_ref() == "data" {
            data::page_view(window, cx)
        } else if self.page.as_ref() == "states" {
            states::page_view(window, cx)
        } else if self.page.as_ref() == "search" {
            search::page_view(window, cx)
        } else if self.page.as_ref() == "dashboard" {
            dashboard::page_view(window, cx).into_any_element()
        } else if self.page.as_ref() == "forms" {
            scroll_area("forms-scroll")
                .child(forms::page_view(window, cx))
                .into_any_element()
        } else if self.page.as_ref() == "panes" {
            panes::page_view(window, cx).into_any_element()
        } else if self.page.as_ref() == "values" {
            values::page_view(window, cx).into_any_element()
        } else if self.page.as_ref() == "chrome" {
            let page = self
                .chrome
                .get_or_insert_with(|| cx.new(chrome::ChromePage::new));
            page.clone().into_any_element()
        } else if self.page.as_ref() == "settings" {
            self.settings_demo(cx).into_any_element()
        } else if self.page.as_ref() == "overlays" {
            scroll_area("overlays-scroll")
                .child(overlays::page_view(window, cx))
                .into_any_element()
        } else if self.page.as_ref() == "notify" {
            scroll_area("notify-scroll")
                .child(notify::page_view(window, cx))
                .into_any_element()
        } else if self.page.as_ref() == "keyboard" {
            scroll_area("keyboard-scroll")
                .child(keyboard::page_view(window, cx))
                .into_any_element()
        } else if self.page.as_ref() == "icons" {
            scroll_area("icons-scroll")
                .child(self.icons_page(cx))
                .into_any_element()
        } else {
            scroll_area("gallery-scroll")
                .child(self.parts_page(cx))
                .into_any_element()
        };
        if let Some(backdrop) = self.framed {
            let select = cx.listener(|this, id: &SharedString, _, cx| {
                this.page = id.clone();
                cx.notify();
            });
            let title = t!(cx, Words, "gallery-title");
            return chrome::framed(title, nav, self.page.clone(), backdrop, body, select)
                .into_any_element();
        }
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
                        t!(cx, Words, "nav-settings"),
                        IconName::Settings,
                    )])
                    .active(self.page.clone())
                    .on_select(cx.listener(|this, id: &SharedString, _, cx| {
                        this.page = match id.as_ref() {
                            "parts" | "icons" | "data" | "overlays" | "chrome" | "states"
                            | "keyboard" | "search" | "dashboard" | "forms" | "notify"
                            | "panes" | "values" => id.clone(),
                            _ => "settings".into(),
                        };
                        cx.notify();
                    })),
            )
            .child(div().flex_1().min_w_0().h_full().child(body))
            .into_any_element()
    }
}

/// The Lucide icons gpui-component's own parts draw (`IconName::…` in its sources).
const COMPONENT_ICONS: &[IconName] = &[
    IconName::ArrowDown,
    IconName::ArrowUp,
    IconName::Asterisk,
    IconName::Ban,
    IconName::BookOpen,
    IconName::Calendar,
    IconName::CaseSensitive,
    IconName::Check,
    IconName::ChevronDown,
    IconName::ChevronLeft,
    IconName::ChevronRight,
    IconName::ChevronUp,
    IconName::ChevronsUpDown,
    IconName::CircleCheck,
    IconName::CircleX,
    IconName::Close,
    IconName::Copy,
    IconName::Delete,
    IconName::Ellipsis,
    IconName::ExternalLink,
    IconName::Eye,
    IconName::EyeOff,
    IconName::File,
    IconName::Github,
    IconName::Inbox,
    IconName::Info,
    IconName::Inspector,
    IconName::Loader,
    IconName::Maximize,
    IconName::Mic,
    IconName::Minimize,
    IconName::Minus,
    IconName::PanelBottom,
    IconName::PanelBottomOpen,
    IconName::PanelLeft,
    IconName::PanelLeftClose,
    IconName::PanelLeftOpen,
    IconName::PanelRight,
    IconName::PanelRightClose,
    IconName::PanelRightOpen,
    IconName::Plus,
    IconName::RefreshCw,
    IconName::Replace,
    IconName::Search,
    IconName::SortAscending,
    IconName::SortDescending,
    IconName::Square,
    IconName::Star,
    IconName::StarFill,
    IconName::TriangleAlert,
    IconName::Undo2,
    IconName::User,
    IconName::WholeWord,
    IconName::WindowClose,
    IconName::WindowMaximize,
    IconName::WindowMinimize,
    IconName::WindowRestore,
];

fn main() {
    let flags = DevFlags::from_args(std::env::args().skip(1));
    veelume_kit::application().run(move |cx: &mut App| {
        veelume_kit::init(cx);
        // The gallery speaks English unless `--locale` says otherwise, whatever the
        // system's language: its sample content is English.
        l10n::register::<Words>(cx);
        l10n::set_locale(flags.locale.unwrap_or(Locale::EN), cx);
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
        let framed = flags.rest.iter().any(|a| a == "--chrome").then(|| {
            if flags.test_window {
                veelume_kit::parts::Backdrop::Ground
            } else {
                veelume_kit::parts::Backdrop::system()
            }
        });
        let options = WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
                None,
                gpui::size(px(1100.), px(800.)),
                cx,
            ))),
            ..framed.map_or_else(WindowOptions::default, veelume_kit::parts::window_options)
        };
        let width = flags
            .value_of("--width")
            .and_then(|w| w.parse::<f32>().ok());
        let opened = veelume_kit::dev::open_window(&flags, options, cx, move |window, cx| {
            cx.new(|cx| Gallery {
                framed,
                ..Gallery::new(appearance, page, window, cx)
            })
        });
        cx.spawn(async move |cx: &mut gpui::AsyncApp| {
            let handle = opened.await?;
            if let Some(width) = width {
                set_width(handle, width, cx)?;
            }
            anyhow::Ok(())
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

/// Size the window `width` logical pixels wide (`--width`), outside any window update.
fn set_width(
    handle: gpui::AnyWindowHandle,
    width: f32,
    cx: &mut gpui::AsyncApp,
) -> anyhow::Result<()> {
    use veelume_kit::native;
    let (hwnd, scale, client) = cx.update_window(handle, |_, window, _| {
        let hwnd = native::native_handle(window);
        (
            hwnd,
            window.scale_factor(),
            f32::from(window.viewport_size().width),
        )
    })?;
    let hwnd = hwnd?;
    let [left, top, right, bottom] = native::window_rect(hwnd)?;
    // The outer rectangle has the frame around the client area: keep it.
    let frame = (right - left) as f32 - client * scale;
    let right = left + (width * scale + frame).round() as i32;
    native::set_window_rect(hwnd, [left, top, right, bottom])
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
