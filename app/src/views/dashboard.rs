//! The dashboard: the account, its wallet and its material storage, as widgets the user
//! arranges (the kit's [`Dashboard`]). Every widget draws from one load of the
//! account's data; the arrangement is kept in the app's preferences.

use gw2_core::dashboard::{Dashboard as AccountData, MaterialsSummary, WalletLine};
use gw2_core::{Companion, Error};
use veelume_kit::format::{Format, Formatted, Unit};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, AsyncApp, ClickEvent, Context, Entity, Subscription, Task, WeakEntity, Window,
    div, px,
};
use veelume_kit::parts::{
    Arrangement, Button, ButtonVariant, Dashboard, DashboardEvent, EmptyState, Fact, FigureTile,
    Icon, IconSize, ListRow, LoadState, PageWidth, Placed, Problem, RowShelf, Tone, TypeScale as _,
    WidgetContent, WidgetSize, WidgetSpec, badge, facts, icon, page_of, scroll_area,
    skeleton_facts, skeleton_text, status_text,
};
use veelume_kit::{space, tokens};
use veelume_shell::Route;

use crate::views::ids;
use crate::{core, prefs, storage_problem};

/// gw2 coin, in copper: gold, silver and copper.
pub const COIN: [Unit<'static>; 3] = [
    Unit::new(10_000, "g"),
    Unit::new(100, "s"),
    Unit::new(1, "c"),
];

pub struct DashboardView {
    data: LoadState<AccountData>,
    /// No key is saved: the page asks for one instead of showing widgets.
    no_key: bool,
    widgets: Entity<Dashboard>,
    _load: Task<()>,
    /// Reloads when the saved key changes; dropped (and stopped) with the view.
    _key_changes: Task<()>,
    _arrangement: Subscription,
}

impl DashboardView {
    /// With the arrangement the user left (`None`: the default); changes to it are
    /// saved in the app's preferences.
    pub fn new(stored: Option<Arrangement>, cx: &mut Context<'_, Self>) -> Self {
        let mut changes = core(cx).key_changes();
        let watch = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            while changes.changed().await {
                let reloaded = this.update(cx, |this, cx| {
                    // Another key may be another account: nothing of the last one stays.
                    this.data = LoadState::new();
                    this.load(cx);
                });
                if reloaded.is_err() {
                    break;
                }
            }
        });
        let page = cx.entity().downgrade();
        let widgets = cx.new(|cx| {
            let dashboard = Dashboard::new("dashboard", catalog(page.clone()), default(), cx)
                .title("Dashboard")
                .actions(move |_, cx| refresh_button(&page, cx));
            match stored {
                Some(stored) => dashboard.with_arrangement(stored),
                None => dashboard,
            }
        });
        let arrangement = cx.subscribe(&widgets, |_, _, event: &DashboardEvent, cx| {
            let DashboardEvent::Changed(arrangement) = event;
            let arrangement = arrangement.clone();
            prefs::update(cx, |p| p.dashboard = Some(arrangement));
        });
        let mut view = Self {
            data: LoadState::new(),
            no_key: false,
            widgets,
            _load: Task::ready(()),
            _key_changes: watch,
            _arrangement: arrangement,
        };
        view.load(cx);
        view
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        let companion: Companion = core(cx);
        if !companion.has_key() {
            self.no_key = true;
            self._load = Task::ready(());
            cx.notify();
            return;
        }
        self.no_key = false;
        self.data.start(cx);
        let fetched = companion.dashboard();
        self._load = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = fetched.await;
            this.update(cx, |this, cx| match result {
                Err(Error::NoKey) => {
                    this.no_key = true;
                    this.data = LoadState::new();
                    cx.notify();
                }
                result => {
                    let result = result.map_err(|error| {
                        tracing::warn!(%error, "dashboard failed");
                        Problem::from_error(&error)
                    });
                    this.data.finish(result, cx);
                }
            })
            .ok();
        });
    }
}

/// Load the account's data again (Refresh, a widget's Try again).
fn reload(
    page: &WeakEntity<DashboardView>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let page = page.clone();
    move |_, _, cx| {
        page.update(cx, |page, cx| page.load(cx)).ok();
    }
}

fn refresh_button(page: &WeakEntity<DashboardView>, cx: &App) -> AnyElement {
    let waiting = page
        .upgrade()
        .is_some_and(|page| page.read(cx).data.load().is_waiting());
    Button::new("refresh", "Refresh")
        .icon(icon(Icon::Refresh))
        .variant(ButtonVariant::Ghost)
        .loading(waiting)
        .on_click(reload(page))
        .into_any_element()
}

/// What a new user sees: on four columns, the account and the gold, then the wallet,
/// material storage by category and its largest stacks. The stored items' figure waits
/// in Add widget.
fn default() -> Arrangement {
    Arrangement::new([
        Placed::new("account", WidgetSize::Wide),
        Placed::new("gold", WidgetSize::Wide),
        Placed::new("wallet", WidgetSize::Large),
        Placed::new("categories", WidgetSize::Tall),
        Placed::new("largest", WidgetSize::Tall),
    ])
}

/// The widgets the dashboard offers. Their ids are stored: never rename one.
fn catalog(page: WeakEntity<DashboardView>) -> Vec<WidgetSpec> {
    // Each widget reads the page's load state as it draws.
    let widget =
        |draw: fn(&LoadState<AccountData>, &WeakEntity<DashboardView>, &App) -> WidgetContent| {
            let page = page.clone();
            move |_: WidgetSize, _: &mut Window, cx: &mut App| {
                let cx: &App = cx;
                match page.upgrade() {
                    Some(entity) => draw(&entity.read(cx).data, &page, cx),
                    None => WidgetContent::new(div()),
                }
            }
        };
    vec![
        WidgetSpec::new("account", "Account", WidgetSize::Wide, widget(account))
            .sizes([WidgetSize::Large]),
        WidgetSpec::new("gold", "Gold", WidgetSize::Wide, widget(gold)).sizes([WidgetSize::Small]),
        WidgetSpec::new(
            "storage",
            "Stored items",
            WidgetSize::Small,
            widget(storage),
        )
        .sizes([WidgetSize::Wide]),
        WidgetSpec::new("wallet", "Wallet", WidgetSize::Large, widget(wallet))
            .sizes([WidgetSize::Tall]),
        // Short: a tall widget's title shares its column with the count of every item.
        WidgetSpec::new(
            "categories",
            "Storage",
            WidgetSize::Tall,
            widget(categories),
        )
        .sizes([WidgetSize::Large]),
        WidgetSpec::new(
            "largest",
            "Largest stacks",
            WidgetSize::Tall,
            widget(largest),
        )
        .sizes([WidgetSize::Large]),
    ]
}

/// A currency's amount: coin in gold, silver and copper, the rest counted.
fn amount(line: &WalletLine, f: &Format) -> Formatted {
    match line.coin {
        Some(coin) => f.compound(coin.0, &COIN),
        None => f.count(line.value),
    }
}

fn account(
    data: &LoadState<AccountData>,
    page: &WeakEntity<DashboardView>,
    cx: &App,
) -> WidgetContent {
    let gap = tokens(cx).metrics.gap;
    WidgetContent::load(data, "account")
        .skeleton(move || {
            div()
                .flex()
                .flex_col()
                .gap(gap)
                .child(skeleton_text(px(160.)))
                .child(skeleton_facts(4))
        })
        .on_retry(reload(page))
        .data(
            |d| {
                let f = Format::of(cx);
                let a = &d.account;
                let shown = [
                    a.achievement_points
                        .map(|v| Fact::new("Achievement points", f.count(v))),
                    a.wvw_rank.map(|v| Fact::new("WvW rank", f.count(v))),
                    a.fractal_level
                        .map(|v| Fact::new("Fractal level", f.count(v))),
                    Some(Fact::new("Played", f.amount(a.hours_played as f64, 0, "h"))),
                ];
                WidgetContent::new(
                    div()
                        .flex()
                        .flex_col()
                        .gap(gap)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(space::S8)
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .type_heading()
                                        .child(a.name.clone()),
                                )
                                .children(a.commander.then(|| badge("Commander", cx))),
                        )
                        .child(facts(shown.into_iter().flatten(), cx)),
                )
            },
            cx,
        )
}

fn gold(
    data: &LoadState<AccountData>,
    page: &WeakEntity<DashboardView>,
    cx: &App,
) -> WidgetContent {
    WidgetContent::load(data, "gold")
        .skeleton(|| FigureTile::skeleton().without_sparkline())
        .on_retry(reload(page))
        .data(
            |d| {
                let f = Format::of(cx);
                let copper = d
                    .wallet
                    .iter()
                    .find_map(|line| line.coin)
                    .map_or(0, |coin| coin.0);
                FigureTile::new(f.compound(copper, &COIN), "In the wallet").into()
            },
            cx,
        )
}

fn storage(
    data: &LoadState<AccountData>,
    page: &WeakEntity<DashboardView>,
    cx: &App,
) -> WidgetContent {
    WidgetContent::load(data, "storage")
        .skeleton(|| FigureTile::skeleton().without_sparkline())
        .on_retry(reload(page))
        .data(
            |d| {
                let f = Format::of(cx);
                let m: &MaterialsSummary = &d.materials;
                let kinds = f.plural(m.kinds, "kind", "kinds").text;
                FigureTile::new(f.count(m.total), format!("In {kinds}")).into()
            },
            cx,
        )
}

fn wallet(
    data: &LoadState<AccountData>,
    page: &WeakEntity<DashboardView>,
    cx: &App,
) -> WidgetContent {
    WidgetContent::load(data, "wallet")
        .skeleton(|| RowShelf::skeleton(6))
        .on_retry(reload(page))
        .data(
            |d| {
                let f = Format::of(cx);
                let shelf = RowShelf::new("wallet-rows").max(12);
                let shelf = if d.wallet.is_empty() {
                    shelf
                } else {
                    shelf.count(f.count(d.wallet.len()).text)
                };
                shelf
                    .rows(d.wallet.iter().enumerate().map(|(i, line)| {
                        ListRow::new(("wallet", i), line.name.clone()).value(amount(line, &f))
                    }))
                    .empty(
                        EmptyState::nothing_yet("wallet-empty", "No currencies yet")
                            .icon(Icon::Money)
                            .body("Currencies the account earns show here."),
                    )
                    .into()
            },
            cx,
        )
}

fn categories(
    data: &LoadState<AccountData>,
    page: &WeakEntity<DashboardView>,
    cx: &App,
) -> WidgetContent {
    WidgetContent::load(data, "categories")
        .skeleton(|| RowShelf::skeleton(6))
        .on_retry(reload(page))
        .data(
            |d| {
                let f = Format::of(cx);
                let m = &d.materials;
                // The count is every item stored; the rows split it by category.
                let shelf = RowShelf::new("category-rows").max(12);
                let shelf = if m.categories.is_empty() {
                    shelf
                } else {
                    shelf.count(f.count(m.total).text)
                };
                shelf
                    .rows(m.categories.iter().enumerate().map(|(i, k)| {
                        ListRow::new(("category", i), k.name.clone())
                            .detail(f.plural(k.kinds, "kind", "kinds").text)
                            .value(f.count(k.total))
                    }))
                    .empty(empty_storage("categories-empty"))
                    .into()
            },
            cx,
        )
}

fn largest(
    data: &LoadState<AccountData>,
    page: &WeakEntity<DashboardView>,
    cx: &App,
) -> WidgetContent {
    WidgetContent::load(data, "largest")
        .skeleton(|| RowShelf::skeleton(6))
        .on_retry(reload(page))
        .data(
            |d| {
                let f = Format::of(cx);
                RowShelf::new("largest-rows")
                    .max(12)
                    .rows(d.materials.largest.iter().enumerate().map(|(i, s)| {
                        ListRow::new(("stack", i), s.name.clone()).value(f.count(s.count))
                    }))
                    .empty(empty_storage("largest-empty"))
                    .into()
            },
            cx,
        )
}

fn empty_storage(id: &'static str) -> EmptyState {
    EmptyState::nothing_yet(id, "Material storage is empty")
        .icon(Icon::Stock)
        .body("Materials deposited from the inventory show here.")
}

/// Nothing is saved this run: the database could not be opened.
fn storage_warning(problem: &str, cx: &App) -> AnyElement {
    let c = tokens(cx).color;
    div()
        .flex()
        .items_start()
        .gap(space::S8)
        .child(
            div()
                .flex()
                .items_center()
                .type_body()
                // Level with the sentence's first line.
                .child("\u{200b}")
                .child(
                    icon(Icon::Warning)
                        .fill()
                        .size(IconSize::Text)
                        .color(c.role.warn.text),
                ),
        )
        .child(div().flex_1().min_w_0().child(status_text(
            Tone::Warn,
            format!("Nothing is saved this session: the database could not be opened ({problem})."),
            cx,
        )))
        .into_any_element()
}

impl Render for DashboardView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let warning = storage_problem(cx).map(|problem| storage_warning(&problem, cx));
        let content = if self.no_key {
            page_of(PageWidth::Centred, cx).children(warning).child(
                EmptyState::nothing_yet("no-key", "Add your API key")
                    .icon(Icon::Key)
                    .body(
                        "The dashboard shows your account, wallet and material storage once \
                         the app can read them.",
                    )
                    .action("Set up API key", |_, _, cx| {
                        veelume_shell::navigate(Route::settings(ids::API_KEY), cx);
                    }),
            )
        } else {
            // A data page: the widgets fill the width, the grid taking more columns on
            // a wide window.
            page_of(PageWidth::Fill, cx)
                .children(warning)
                .child(self.widgets.clone())
        };
        scroll_area("dashboard-scroll").child(content)
    }
}

#[cfg(test)]
mod tests {
    use veelume_kit::gpui::{self, TestAppContext};

    use super::*;
    use crate::Core;

    #[gpui::test]
    fn without_a_key_the_dashboard_asks_for_one(cx: &mut TestAppContext) {
        cx.update(|cx| {
            veelume_kit::init(cx);
            cx.set_global(Core {
                companion: Companion::in_memory().unwrap(),
                problem: None,
            });
        });
        let view = cx.new(|cx| DashboardView::new(None, cx));
        view.read_with(cx, |view, _| assert!(view.no_key));
    }

    #[test]
    fn coin_reads_in_gold_silver_and_copper() {
        let f = Format::new(veelume_kit::format::Locale::EN);
        assert_eq!(
            f.compound(1_234_567, &COIN).text,
            "123\u{a0}g 45\u{a0}s 67\u{a0}c"
        );
    }
}
