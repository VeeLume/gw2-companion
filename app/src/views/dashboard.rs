//! The dashboard: account, wallet and material storage on live data.

use gw2_core::dashboard::{Dashboard, MaterialsSummary, WalletLine, group_thousands};
use gw2_core::{Companion, Error};
use veelume_kit::gpui::assets::IconName;
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{AnyElement, App, AsyncApp, Context, Task, WeakEntity, Window, div, px};
use veelume_kit::parts::{
    Button, ButtonVariant, DataRow, Fact, Tone, TypeScale as _, badge, card, facts, icon, page,
    scroll_area, section_header, skeleton, skeleton_facts, skeleton_rows, status_text,
};
use veelume_kit::tokens;
use veelume_shell::Route;

use crate::views::ids;
use crate::{core, storage_problem};

enum State {
    Loading,
    NoKey,
    Failed(String),
    Ready(Box<Dashboard>),
}

pub struct DashboardView {
    state: State,
    refreshing: bool,
    /// Reloads when the saved key changes; dropped (and stopped) with the view.
    _key_changes: Task<()>,
}

impl DashboardView {
    pub fn new(cx: &mut Context<'_, Self>) -> Self {
        let mut changes = core(cx).key_changes();
        let watch = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            while changes.changed().await {
                if this.update(cx, |this, cx| this.load(cx)).is_err() {
                    break;
                }
            }
        });
        let mut view = Self {
            state: State::Loading,
            refreshing: false,
            _key_changes: watch,
        };
        view.load(cx);
        view
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        let companion: Companion = core(cx);
        if !companion.has_key() {
            self.state = State::NoKey;
            cx.notify();
            return;
        }
        self.refreshing = true;
        let fetched = companion.dashboard();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = fetched.await;
            this.update(cx, |this, cx| {
                this.refreshing = false;
                this.state = match result {
                    Ok(dashboard) => State::Ready(Box::new(dashboard)),
                    Err(Error::NoKey) => State::NoKey,
                    Err(error) => {
                        tracing::warn!(%error, "dashboard failed");
                        State::Failed(error.to_string())
                    }
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

fn account_card(d: &Dashboard, cx: &App) -> AnyElement {
    let a = &d.account;
    let facts_shown = [
        a.achievement_points
            .map(|v| Fact::new("Achievement points", group_thousands(v.into()))),
        a.wvw_rank.map(|v| Fact::new("WvW rank", v.to_string())),
        a.fractal_level
            .map(|v| Fact::new("Fractal level", v.to_string())),
        Some(Fact::new(
            "Played",
            format!("{} h", group_thousands(a.hours_played as i64)),
        )),
    ];
    card(cx)
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().type_lg().medium().child(a.name.clone()))
                .children(a.commander.then(|| badge("Commander", cx))),
        )
        .child(facts(facts_shown.into_iter().flatten(), cx))
        .into_any_element()
}

fn wallet_card(wallet: &[WalletLine], cx: &App) -> AnyElement {
    let half = wallet.len().div_ceil(2);
    let column = |lines: &[WalletLine]| {
        div().flex_1().min_w_0().flex().flex_col().children(
            lines
                .iter()
                .map(|l| DataRow::new(l.name.clone(), l.display())),
        )
    };
    card(cx)
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(section_header(
            "Wallet",
            Some(wallet.len().to_string().into()),
            cx,
        ))
        .child(
            div()
                .flex()
                .gap(px(32.))
                .child(column(&wallet[..half]))
                .child(column(&wallet[half..])),
        )
        .into_any_element()
}

fn materials_card(m: &MaterialsSummary, cx: &App) -> AnyElement {
    let c = tokens(cx).color;
    card(cx)
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(section_header("Material storage", None, cx))
        .child(
            div()
                .type_sm()
                .text_color(c.muted_foreground)
                .child(format!(
                    "{} items in {} kinds",
                    group_thousands(m.total as i64),
                    m.kinds
                )),
        )
        .child(
            div()
                .flex()
                .gap(px(32.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().pb(px(4.)).type_sm().semibold().child("By category"))
                        .children(m.categories.iter().map(|k| {
                            DataRow::new(k.name.clone(), group_thousands(k.total as i64))
                                .detail(format!("{} kinds", k.kinds))
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .pb(px(4.))
                                .type_sm()
                                .semibold()
                                .child("Largest stacks"),
                        )
                        .children(m.largest.iter().map(|s| {
                            DataRow::new(s.name.clone(), group_thousands(s.count.into()))
                        })),
                ),
        )
        .into_any_element()
}

impl Render for DashboardView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let refresh = Button::new("refresh", "Refresh")
            .icon(icon(IconName::RefreshCw))
            .variant(ButtonVariant::Outline)
            .loading(self.refreshing)
            .on_click(cx.listener(|this, _, _, cx| this.load(cx)));
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().type_2xl().semibold().child("Dashboard"))
            .child(refresh);
        let warning = storage_problem(cx).map(|problem| {
            card(cx).child(status_text(
                Tone::Warning,
                format!(
                    "Nothing is saved this session: the database could not be opened ({problem})."
                ),
                cx,
            ))
        });
        let body: Vec<AnyElement> = match &self.state {
            // The shape of what is coming: the account card, then the wallet.
            State::Loading => vec![
                card(cx)
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(skeleton(px(160.), px(20.)))
                    .child(skeleton_facts(4))
                    .into_any_element(),
                card(cx)
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(section_header("Wallet", None, cx))
                    .child(skeleton_rows(8))
                    .into_any_element(),
            ],
            State::NoKey => vec![
                card(cx)
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .items_start()
                    .child(
                        div()
                            .type_sm()
                            .child("Welcome to GW2 Companion! Add an API key to get started."),
                    )
                    .child(
                        Button::new("setup-key", "Set up API key").on_click(|_, _, cx| {
                            veelume_shell::navigate(Route::settings(ids::API_KEY), cx);
                        }),
                    )
                    .into_any_element(),
            ],
            State::Failed(message) => vec![
                card(cx)
                    .child(status_text(Tone::Destructive, message.clone(), cx))
                    .into_any_element(),
            ],
            State::Ready(d) => vec![
                account_card(d, cx),
                wallet_card(&d.wallet, cx),
                materials_card(&d.materials, cx),
            ],
        };
        scroll_area("dashboard").child(page(cx).child(header).children(warning).children(body))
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
        let view = cx.new(DashboardView::new);
        view.read_with(cx, |view, _| {
            assert!(matches!(view.state, State::NoKey));
            assert!(!view.refreshing, "nothing is fetched without a key");
        });
    }
}
