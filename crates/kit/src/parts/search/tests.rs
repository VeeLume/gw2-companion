use super::*;
use crate::format::{Format, Locale};
use crate::gpui::SharedString;
use crate::l10n::Texts;
use crate::parts::{SortKey, SortValue};

#[derive(Clone, Debug)]
struct Order {
    number: &'static str,
    customer: &'static str,
    status: &'static str,
    total: f64,
    rush: bool,
}

const fn order(
    number: &'static str,
    customer: &'static str,
    status: &'static str,
    total: f64,
    rush: bool,
) -> Order {
    Order {
        number,
        customer,
        status,
        total,
        rush,
    }
}

fn orders() -> Vec<Order> {
    vec![
        order("W-1001", "Zoë Müller", "Open", 120., false),
        order("W-1002", "José Álvarez", "Open", 900., true),
        order("W-1003", "Ann Baker", "Ready", 2400., false),
        order("W-1004", "Café Brontë", "Shipped", 450., true),
        order("W-1005", "Ann Muller", "Ready", 60., true),
        order("W-1006", "Olaf Strauß", "Open", 3100., false),
    ]
}

fn facets() -> Facets<Order> {
    Facets::new("Search orders by number or customer", "order", "orders")
        .text(|o: &Order| o.number.into())
        .text(|o: &Order| o.customer.into())
        .facet(
            Facet::any("status", "Status", |o: &Order| o.status.into()).values([
                "Open",
                "In progress",
                "Ready",
                "Shipped",
            ]),
        )
        .facet(
            Facet::range("total", "Total", |o: &Order| Some(o.total))
                .band("Under 500", None, Some(500.))
                .band("500 to 2,000", Some(500.), Some(2000.))
                .band("Over 2,000", Some(2000.), None),
        )
        .facet(Facet::yes_no("rush", "Rush", |o: &Order| o.rush))
        .sort_both("number", "Number", SortWords::Alphabet, |o: &Order| {
            SortValue::Text(o.number.into())
        })
        .sort(SortOption::new(
            SortKey::descending("total"),
            "Total",
            SortWords::Amount,
            |o: &Order| SortValue::Number(o.total),
        ))
}

fn numbers(rows: &[Order], indices: &[usize]) -> Vec<&'static str> {
    indices.iter().map(|&i| rows[i].number).collect()
}

fn with_words(words: &str) -> FacetState {
    FacetState {
        words: words.into(),
        ..FacetState::default()
    }
}

fn count_of(counts: &[FacetCounts], facet: usize, label: &str) -> usize {
    counts[facet]
        .choices
        .iter()
        .find(|c| c.label.as_ref() == label)
        .map(|c| c.count)
        .expect("choice listed")
}

#[test]
fn words_fold_case_and_accents() {
    assert_eq!(fold("Zoë MÜLLER Strauß Æsir"), "zoe muller strauss aesir");
    assert_eq!(words("W-1042, Café"), vec!["w", "1042", "cafe"]);
}

#[test]
fn words_match_without_case_or_accents() {
    let (f, rows) = (facets(), orders());
    let found = |w: &str| numbers(&rows, &f.apply(&rows, &with_words(w)));
    assert_eq!(found("muller"), vec!["W-1001", "W-1005"]);
    assert_eq!(found("MÜLLER"), vec!["W-1001", "W-1005"]);
    assert_eq!(found("alvarez"), vec!["W-1002"]);
    assert_eq!(found("cafe bronte"), vec!["W-1004"]);
    assert_eq!(found("strauss"), vec!["W-1006"]);
}

#[test]
fn every_word_is_needed_and_matches_a_word_start() {
    let (f, rows) = (facets(), orders());
    let found = |w: &str| numbers(&rows, &f.apply(&rows, &with_words(w)));
    assert_eq!(found("ann"), vec!["W-1003", "W-1005"]);
    assert_eq!(found("ann mul"), vec!["W-1005"], "both words, either field");
    assert_eq!(found("ann 1003"), vec!["W-1003"], "a word from each field");
    assert!(found("ann zoe").is_empty());
    assert!(
        found("uller").is_empty(),
        "the start of a word, not its middle"
    );
    assert_eq!(found("w-1002"), vec!["W-1002"]);
    assert_eq!(found("   ").len(), 6, "no words match everything");
}

#[test]
fn counts_are_against_the_other_facets() {
    let (f, rows) = (facets(), orders());
    let mut state = FacetState::default();
    f.toggle(&mut state, 0, &Choice::Value("Open".into()));
    let counts = f.counts(&rows, &state, Texts::default());
    // The status facet counts as if it were off: picking Ready would add 2.
    assert_eq!(count_of(&counts, 0, "Open"), 3);
    assert_eq!(count_of(&counts, 0, "Ready"), 2);
    assert_eq!(count_of(&counts, 0, "Shipped"), 1);
    // Declared but absent: listed with 0.
    assert_eq!(count_of(&counts, 0, "In progress"), 0);
    // The others count within the open orders.
    assert_eq!(count_of(&counts, 2, "Yes"), 1);
    assert_eq!(count_of(&counts, 2, "No"), 2);
    assert_eq!(count_of(&counts, 1, "Over 2,000"), 1);
    assert!(counts[0].choices[0].on);

    // A second status adds to the first; rush narrows both.
    f.toggle(&mut state, 0, &Choice::Value("Ready".into()));
    f.toggle(&mut state, 2, &Choice::Flag(true));
    assert_eq!(
        numbers(&rows, &f.apply(&rows, &state)),
        vec!["W-1002", "W-1005"]
    );
    let counts = f.counts(&rows, &state, Texts::default());
    assert_eq!(count_of(&counts, 0, "Shipped"), 1, "rush and shipped");
    assert_eq!(count_of(&counts, 2, "No"), 3, "open or ready, not rush");
}

#[test]
fn counts_follow_the_words() {
    let (f, rows) = (facets(), orders());
    let counts = f.counts(&rows, &with_words("ann"), Texts::default());
    assert_eq!(count_of(&counts, 0, "Ready"), 2);
    assert_eq!(count_of(&counts, 0, "Open"), 0);
}

#[test]
fn range_facets_filter_by_band() {
    let (f, rows) = (facets(), orders());
    let mut state = FacetState::default();
    f.toggle(&mut state, 1, &Choice::Band(1));
    assert_eq!(
        state.pick("total"),
        Some(&Pick::Range {
            from: Some(500.),
            to: Some(2000.)
        })
    );
    assert_eq!(numbers(&rows, &f.apply(&rows, &state)), vec!["W-1002"]);
    // Bands share their edge: 2,000 is over, not in 500 to 2,000.
    f.toggle(&mut state, 1, &Choice::Band(2));
    assert_eq!(
        numbers(&rows, &f.apply(&rows, &state)),
        vec!["W-1003", "W-1006"]
    );
    let counts = f.counts(&rows, &state, Texts::default());
    assert_eq!(count_of(&counts, 1, "Under 500"), 3);
    assert!(counts[1].choices[2].on && !counts[1].choices[1].on);
    // Picking the band that is on turns the facet off.
    f.toggle(&mut state, 1, &Choice::Band(2));
    assert!(state.filters.is_empty());
}

#[test]
fn range_tokens_name_the_band_or_the_range() {
    let f = facets();
    let format = Format::new(Locale::EN);
    let mut state = FacetState::default();
    f.toggle(&mut state, 1, &Choice::Band(0));
    assert_eq!(f.tokens(&state, &format)[0].text(), "Total: Under 500");
    state.set(
        "total",
        Some(Pick::Range {
            from: Some(100.),
            to: Some(1500.),
        }),
    );
    assert_eq!(f.tokens(&state, &format)[0].text(), "Total: 100 to 1,500");
    state.set(
        "total",
        Some(Pick::Range {
            from: Some(1500.),
            to: None,
        }),
    );
    assert_eq!(f.tokens(&state, &format)[0].text(), "Total: From 1,500");
}

#[test]
fn tokens_say_what_is_on_in_the_order_it_was_turned_on() {
    let f = facets();
    let format = Format::new(Locale::EN);
    let mut state = FacetState::default();
    f.toggle(&mut state, 2, &Choice::Flag(true));
    f.toggle(&mut state, 0, &Choice::Value("Open".into()));
    f.toggle(&mut state, 0, &Choice::Value("Ready".into()));
    let texts: Vec<String> = f.tokens(&state, &format).iter().map(Token::text).collect();
    assert_eq!(texts, vec!["Rush: Yes", "Status: Open, Ready"]);
    for value in ["Shipped", "In progress"] {
        f.toggle(&mut state, 0, &Choice::Value(value.into()));
    }
    assert_eq!(
        f.tokens(&state, &format)[1].text(),
        "Status: Open, Ready and 2 more"
    );
}

#[test]
fn removing_tokens() {
    let f = facets();
    let mut state = FacetState::default();
    f.toggle(&mut state, 0, &Choice::Value("Open".into()));
    f.toggle(&mut state, 2, &Choice::Flag(false));
    f.toggle(&mut state, 1, &Choice::Band(0));
    // The token's remove button.
    state.remove("rush");
    assert_eq!(
        state
            .filters
            .iter()
            .map(|f| f.facet.as_str())
            .collect::<Vec<_>>(),
        vec!["status", "total"]
    );
    // Backspace in an empty field: the last one turned on.
    assert!(state.remove_last());
    assert_eq!(state.filter_count(), 1);
    assert_eq!(state.filters[0].facet, "status");
    // A value turned off keeps the filter while values remain.
    f.toggle(&mut state, 0, &Choice::Value("Ready".into()));
    f.toggle(&mut state, 0, &Choice::Value("Open".into()));
    assert_eq!(
        state.pick("status"),
        Some(&Pick::Values(vec!["Ready".into()]))
    );
    f.toggle(&mut state, 0, &Choice::Value("Ready".into()));
    assert!(!state.remove_last(), "nothing left to remove");
}

#[test]
fn one_of_facets_replace_their_pick() {
    let f: Facets<Order> = Facets::new("Search", "order", "orders").facet(Facet::one(
        "status",
        "Status",
        |o: &Order| SharedString::from(o.status),
    ));
    let mut state = FacetState::default();
    f.toggle(&mut state, 0, &Choice::Value("Open".into()));
    f.toggle(&mut state, 0, &Choice::Value("Ready".into()));
    assert_eq!(
        state.pick("status"),
        Some(&Pick::Values(vec!["Ready".into()]))
    );
}

#[test]
fn sorts_are_worded_with_their_direction() {
    let f = facets();
    assert_eq!(
        f.sort_labels(Texts::default()),
        vec!["Number, A to Z", "Number, Z to A", "Total, highest first"]
    );
    assert_eq!(
        SortOption::<Order>::new(
            SortKey::ascending("due"),
            "Due date",
            SortWords::Upcoming,
            |_| SortValue::Missing
        )
        .label(Texts::default()),
        "Due date, soonest first"
    );
    assert_eq!(
        SortWords::Past.direction(true, Texts::default()),
        "newest first"
    );
    assert_eq!(
        SortWords::Amount.direction(true, Texts::new(Locale::DE)),
        "h\u{f6}chste zuerst"
    );
}

#[test]
fn the_sort_orders_the_matches() {
    let (f, rows) = (facets(), orders());
    let mut state = FacetState::default();
    // The first sort by default.
    assert_eq!(
        numbers(&rows, &f.apply(&rows, &state))[..2],
        ["W-1001", "W-1002"]
    );
    state.sort = Some(SortKey::descending("total"));
    assert_eq!(
        numbers(&rows, &f.apply(&rows, &state))[..2],
        ["W-1006", "W-1003"]
    );
}

#[test]
fn result_count_is_in_the_noun() {
    let f = facets();
    let format = Format::new(Locale::EN);
    assert_eq!(f.result_count(38, &format).text, "38 orders");
    assert_eq!(f.result_count(1, &format).text, "1 order");
    assert_eq!(f.result_count(0, &format).text, "No orders");
}

#[test]
fn clean_drops_what_the_scope_cannot_hold() {
    let f = facets();
    let state = FacetState {
        words: "ann".into(),
        filters: vec![
            Filter {
                facet: "status".into(),
                pick: Pick::Values(vec!["Open".into()]),
            },
            Filter {
                facet: "gone".into(),
                pick: Pick::Flag(true),
            },
            Filter {
                facet: "rush".into(),
                pick: Pick::Values(vec!["Yes".into()]),
            },
            Filter {
                facet: "status".into(),
                pick: Pick::Values(vec!["Ready".into()]),
            },
        ],
        sort: Some(SortKey::ascending("nothing")),
    };
    let clean = f.clean(state);
    assert_eq!(clean.words, "ann");
    assert_eq!(clean.filters.len(), 1);
    assert_eq!(clean.filters[0].facet, "status");
    assert_eq!(clean.sort, None);
}

#[cfg(feature = "serde")]
#[test]
fn state_serde_round_trip() {
    let f = facets();
    let mut state = with_words("muller");
    f.toggle(&mut state, 0, &Choice::Value("Open".into()));
    f.toggle(&mut state, 1, &Choice::Band(2));
    f.toggle(&mut state, 2, &Choice::Flag(true));
    state.sort = Some(SortKey::descending("total"));
    let json = serde_json::to_string(&state).unwrap();
    assert_eq!(serde_json::from_str::<FacetState>(&json).unwrap(), state);
    // Older or partial states fill in the rest.
    let old: FacetState = serde_json::from_str(r#"{"words":"ann"}"#).unwrap();
    assert_eq!(old, with_words("ann"));
}

mod bar {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::gpui::Focusable as _;
    use crate::gpui::component::Root;
    use crate::gpui::prelude::*;
    use crate::gpui::{
        self, Context, Entity, IntoElement, Render, TestAppContext, VisualTestContext, Window, div,
        px, size,
    };

    struct Host {
        bar: Entity<SearchBar<Order>>,
        events: Rc<RefCell<Vec<FacetState>>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
            div().size_full().p(px(16.)).child(self.bar.clone())
        }
    }

    fn window(cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
        cx.update(|cx| {
            crate::init(cx);
            crate::motion::set_enabled(false, cx);
            crate::format::set_locale(Locale::EN, cx);
        });
        let host = Rc::new(RefCell::new(None));
        let slot = host.clone();
        let (_, vcx) = cx.add_window_view(move |window, cx| {
            let view = cx.new(|cx| {
                let bar = cx.new(|cx| SearchBar::new("orders", facets(), orders(), window, cx));
                let events = Rc::new(RefCell::new(Vec::new()));
                let sink = events.clone();
                cx.subscribe(&bar, move |_, _, SearchEvent::Changed(state), _| {
                    sink.borrow_mut().push(state.clone());
                })
                .detach();
                Host { bar, events }
            });
            *slot.borrow_mut() = Some(view.clone());
            Root::new(view, window, cx)
        });
        vcx.simulate_resize(size(px(900.), px(600.)));
        let host = host.borrow().clone().expect("host built");
        settle(vcx);
        (host, vcx)
    }

    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
    }

    fn bar(host: &Entity<Host>, cx: &mut VisualTestContext) -> Entity<SearchBar<Order>> {
        host.read_with(cx, |h, _| h.bar.clone())
    }

    #[gpui::test]
    fn typing_filters_and_backspace_removes_the_last_token(cx: &mut TestAppContext) {
        let (host, cx) = window(cx);
        let bar = bar(&host, cx);
        bar.update(cx, |bar, cx| {
            bar.toggle(0, &Choice::Value("Open".into()), cx);
            bar.toggle(2, &Choice::Flag(true), cx);
        });
        cx.update(|window, cx| bar.focus_handle(cx).focus(window, cx));
        settle(cx);
        cx.simulate_input("jose");
        settle(cx);
        bar.read_with(cx, |bar, _| {
            assert_eq!(bar.state().words, "jose");
            assert_eq!(bar.matches().len(), 1);
        });
        // Backspace edits the words while there are any.
        cx.simulate_keystrokes("backspace backspace backspace backspace");
        settle(cx);
        bar.read_with(cx, |bar, _| {
            assert_eq!(bar.state().words, "");
            assert_eq!(bar.state().filter_count(), 2);
        });
        // In the empty field it removes the last token.
        cx.simulate_keystrokes("backspace");
        settle(cx);
        bar.read_with(cx, |bar, _| {
            assert_eq!(bar.state().filter_count(), 1);
            assert_eq!(bar.state().filters[0].facet, "status");
        });
        let events = host.read_with(cx, |h, _| h.events.borrow().len());
        assert!(events >= 4, "every change is told");
    }

    #[gpui::test]
    fn the_panel_opens_from_the_field_and_switches_choices(cx: &mut TestAppContext) {
        let (host, cx) = window(cx);
        let bar = bar(&host, cx);
        cx.update(|window, cx| bar.focus_handle(cx).focus(window, cx));
        settle(cx);
        cx.simulate_keystrokes("down");
        settle(cx);
        assert!(bar.read_with(cx, |bar, _| bar.is_panel_open()));
        // The first line is Open; Space switches it on.
        cx.simulate_keystrokes("space");
        settle(cx);
        bar.read_with(cx, |bar, _| {
            assert_eq!(
                bar.state().pick("status"),
                Some(&Pick::Values(vec!["Open".into()]))
            );
            assert_eq!(bar.matches().len(), 3);
        });
        cx.simulate_keystrokes("escape");
        settle(cx);
        let focused =
            cx.update(|window, cx| bar.read(cx).input.focus_handle(cx).is_focused(window));
        assert!(!bar.read_with(cx, |bar, _| bar.is_panel_open()));
        assert!(focused, "focus goes back to the field");
    }

    #[gpui::test]
    fn ctrl_f_lands_in_the_field(cx: &mut TestAppContext) {
        let (host, cx) = window(cx);
        let bar = bar(&host, cx);
        let filters = bar.read_with(cx, |bar, _| bar.filters_focus.clone());
        cx.update(|window, cx| filters.focus(window, cx));
        settle(cx);
        cx.simulate_keystrokes("ctrl-f");
        settle(cx);
        let focused =
            cx.update(|window, cx| bar.read(cx).input.focus_handle(cx).is_focused(window));
        assert!(focused);
    }

    #[gpui::test]
    fn the_sort_keeps_its_width_whichever_is_picked(cx: &mut TestAppContext) {
        let (host, cx) = window(cx);
        let bar = bar(&host, cx);
        let width = |cx: &mut VisualTestContext| cx.debug_bounds("search-sort").unwrap().size.width;
        let first = width(cx);
        for key in [
            SortKey::descending("number"),
            SortKey::descending("total"),
            SortKey::ascending("number"),
        ] {
            bar.update(cx, |bar, cx| bar.set_sort(key, cx));
            settle(cx);
            assert_eq!(width(cx), first, "the toolbar does not reflow");
        }
    }

    #[gpui::test]
    fn ctrl_f_is_listed_in_the_registry(cx: &mut TestAppContext) {
        let (_host, cx) = window(cx);
        let shortcut = cx.update(|_, cx| crate::keyboard::shortcut_for(&FocusSearch, cx));
        let shortcut = shortcut.expect("Ctrl+F is registered, so the shortcuts page lists it");
        assert_eq!(shortcut.keystrokes().as_ref(), "ctrl-f");
        // An app's own registration replaces the kit's, keystroke and all.
        cx.update(|_, cx| {
            crate::keyboard::bind(
                [crate::keyboard::Shortcut::new(
                    FocusSearch,
                    "ctrl-f",
                    "Search this page",
                )],
                cx,
            );
        });
        let names: Vec<_> = cx.update(|_, cx| {
            crate::keyboard::shortcuts(cx)
                .into_iter()
                .filter(|s| s.action().partial_eq(&FocusSearch))
                .map(|s| s.name().clone())
                .collect()
        });
        assert_eq!(names, ["Search this page"]);
    }

    #[gpui::test]
    fn tokens_that_do_not_fit_collapse_and_the_input_keeps_its_room(cx: &mut TestAppContext) {
        let (host, cx) = window(cx);
        cx.simulate_resize(size(px(560.), px(600.)));
        settle(cx);
        let bar = bar(&host, cx);
        bar.update(cx, |bar, cx| {
            for status in ["Open", "In progress", "Ready", "Shipped"] {
                bar.toggle(0, &Choice::Value(status.into()), cx);
            }
            bar.toggle(1, &Choice::Band(2), cx);
            bar.toggle(2, &Choice::Flag(true), cx);
        });
        settle(cx);
        let input = cx.debug_bounds("search-input").unwrap();
        assert!(
            input.size.width >= px(INPUT_MIN_WIDTH),
            "the input keeps room to type: {:?}",
            input.size.width
        );
        assert!(
            cx.debug_bounds("search-more-tokens").is_some(),
            "the rest as a count"
        );
    }

    /// A click on Filters opens the panel by the placement rule: on the field's start
    /// edge, one gap under it, as tall as its content (so not scrollable) and scrolled
    /// to the top.
    #[gpui::test]
    fn the_panel_opens_on_a_click_under_the_field_and_hugs_its_content(cx: &mut TestAppContext) {
        let (host, cx) = window(cx);
        let bar = bar(&host, cx);
        let filters = cx
            .debug_bounds("search-filters")
            .expect("the Filters button");
        cx.simulate_click(filters.center(), Default::default());
        settle(cx);
        assert!(
            bar.read_with(cx, |bar, _| bar.is_panel_open()),
            "a click opens it"
        );
        let field = cx.debug_bounds("search-field").expect("the field");
        let panel = cx.debug_bounds("search-panel").expect("the panel");
        let content = cx
            .debug_bounds("search-panel-content")
            .expect("its content");
        assert_eq!(panel.left(), field.left(), "border on border");
        assert_eq!(panel.top() - field.bottom(), crate::overlay::POPOVER_GAP);
        // Its border around the content, nothing more.
        assert_eq!(panel.size.height, content.size.height + px(2.));
        let (offset, max) = bar.read_with(cx, |bar, _| {
            (bar.panel_scroll.offset(), bar.panel_scroll.max_offset())
        });
        assert_eq!(max.y, px(0.), "nothing to scroll to");
        assert_eq!(offset.y, px(0.), "at the top");
        assert_eq!(
            content.top(),
            panel.top() + px(1.),
            "its first heading shows whole"
        );
    }
}
