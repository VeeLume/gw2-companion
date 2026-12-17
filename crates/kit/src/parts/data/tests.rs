use super::*;
use crate::format::{Format, Locale, Missing};
use crate::gpui::{SharedString, px};

#[derive(Clone, Debug, PartialEq)]
struct Item {
    name: &'static str,
    kind: &'static str,
    count: Option<f64>,
    price: f64,
}

fn item(name: &'static str, kind: &'static str, count: Option<f64>, price: f64) -> Item {
    Item {
        name,
        kind,
        count,
        price,
    }
}

fn items() -> Vec<Item> {
    vec![
        item("bolt", "metal", Some(3.), 2.),
        item("Axle", "metal", None, 9.),
        item("cork", "wood", Some(3.), 1.),
        item("dowel", "wood", Some(10.), 1.),
        item("clamp", "metal", Some(3.), 5.),
    ]
}

fn columns() -> Vec<Column<Item>> {
    vec![
        Column::text("name", "Name", |r: &Item| Some(r.name.into())),
        Column::text("kind", "Kind", |r: &Item| Some(r.kind.into())),
        Column::number(
            "count",
            "Count",
            |r: &Item| r.count,
            |v, f| f.count(v as i64),
        )
        .missing(Missing::NoneYet)
        .total(Total::Count)
        .editable(
            |r: &Item, f| r.count.map(|v| f.count(v as i64).text).unwrap_or_default(),
            |text, f| match parse_number(text, f) {
                Some(v) if v >= 0. && v.fract() == 0. => Ok(v),
                _ => Err(SharedString::from("Enter a whole number, 0 or more.")),
            },
            |r: &mut Item, v| r.count = Some(v),
        ),
        Column::number(
            "price",
            "Price",
            |r: &Item| Some(r.price),
            |v, f| f.decimal(v, 2),
        )
        .total(Total::Sum),
        Column::number(
            "average",
            "Average count",
            |r: &Item| r.count,
            |v, f| f.decimal(v, 1),
        )
        .total(Total::Average)
        .hidden(),
    ]
}

fn names(rows: &[Item], order: &[usize]) -> Vec<&'static str> {
    order.iter().map(|&i| rows[i].name).collect()
}

#[test]
fn no_keys_keep_the_rows_order() {
    let rows = items();
    assert_eq!(sort_order(&rows, &columns(), &[]), [0, 1, 2, 3, 4]);
}

#[test]
fn text_sorts_without_case() {
    let rows = items();
    let order = sort_order(&rows, &columns(), &[SortKey::ascending("name")]);
    assert_eq!(
        names(&rows, &order),
        ["Axle", "bolt", "clamp", "cork", "dowel"]
    );
}

#[test]
fn several_keys_sort_in_turn_and_ties_keep_their_order() {
    let rows = items();
    let keys = [SortKey::ascending("kind"), SortKey::descending("count")];
    let order = sort_order(&rows, &columns(), &keys);
    // Metal first; within it count descending, the two 3s in their own order, the
    // missing count last.
    assert_eq!(
        names(&rows, &order),
        ["bolt", "clamp", "Axle", "dowel", "cork"]
    );
    // Equal on every key: the rows' order, also descending.
    let order = sort_order(&rows, &columns(), &[SortKey::descending("count")]);
    assert_eq!(
        names(&rows, &order),
        ["dowel", "bolt", "cork", "clamp", "Axle"]
    );
}

#[test]
fn missing_values_sort_last_both_ways() {
    let rows = items();
    for key in [SortKey::ascending("count"), SortKey::descending("count")] {
        let order = sort_order(&rows, &columns(), &[key]);
        assert_eq!(names(&rows, &order).last(), Some(&"Axle"));
    }
}

#[test]
fn unknown_and_unsortable_keys_are_skipped() {
    let rows = items();
    let mut cols = columns();
    cols[0] = Column::text("name", "Name", |r: &Item| Some(r.name.into())).unsortable();
    let order = sort_order(
        &rows,
        &cols,
        &[SortKey::ascending("name"), SortKey::ascending("nope")],
    );
    assert_eq!(order, [0, 1, 2, 3, 4]);
}

#[test]
fn header_clicks_sort_reverse_and_add() {
    let mut view = ViewState::default();
    view.click_sort("kind", false);
    assert_eq!(view.sort, [SortKey::ascending("kind")]);
    view.click_sort("kind", false);
    assert_eq!(view.sort, [SortKey::descending("kind")]);
    view.click_sort("kind", false);
    assert_eq!(view.sort, [SortKey::ascending("kind")]);
    view.click_sort("count", true);
    assert_eq!(
        view.sort,
        [SortKey::ascending("kind"), SortKey::ascending("count")]
    );
    assert_eq!(view.sort_of("count"), Some((1, false)));
    view.click_sort("count", true);
    assert_eq!(view.sort_of("count"), Some((1, true)));
    // A plain click on another column sorts by it alone.
    view.click_sort("price", false);
    assert_eq!(view.sort, [SortKey::ascending("price")]);
    // A plain click on a secondary key makes it the only one, ascending.
    view.click_sort("name", true);
    view.click_sort("name", false);
    assert_eq!(view.sort, [SortKey::ascending("name")]);
}

#[test]
fn totals_are_written_by_their_column() {
    let rows = items();
    let cols = columns();
    let en = Format::new(Locale::EN);
    let total = |key: &str| {
        let column = cols.iter().find(|c| c.key().as_ref() == key).unwrap();
        column.total_of(&rows, &en).map(|f| f.text)
    };
    assert_eq!(total("count").as_deref(), Some("4"), "rows with a count");
    assert_eq!(total("price").as_deref(), Some("18.00"));
    assert_eq!(
        total("average").as_deref(),
        Some("4.8"),
        "(3 + 3 + 10 + 3) / 4"
    );
    assert_eq!(total("name"), None, "no total asked for");
    let de = Format::new(Locale::DE);
    assert_eq!(cols[3].total_of(&rows, &de).unwrap().text, "18,00");
    // An average of nothing is the column's missing reason, muted.
    let empty: Vec<Item> = vec![item("x", "y", None, 0.)];
    let average = cols[4].total_of(&empty, &en).unwrap();
    assert_eq!(average.text, "Unknown");
    assert_eq!(average.tone, crate::Tone::Muted);
}

#[test]
fn a_missing_value_shows_its_reason() {
    let cols = columns();
    let en = Format::new(Locale::EN);
    let text = cols[2].text_of(&items()[1], &en).unwrap();
    assert_eq!(text.text, "None yet");
    assert_eq!(text.tone, crate::Tone::Muted);
}

fn need(min: f32, share: f32, priority: u8) -> ColumnNeed {
    ColumnNeed {
        min: px(min),
        share,
        priority,
        keep: false,
    }
}

#[test]
fn columns_drop_by_priority_when_narrow() {
    let mut needs = vec![
        need(100., 1., 10),
        need(80., 0., 50),
        need(60., 0., 20),
        need(60., 0., 20),
    ];
    needs[0].keep = true;
    // Everything fits: the share takes what is left.
    let all = fit_columns(&needs, Some(px(400.)));
    assert_eq!(
        all,
        [Some(px(200.)), Some(px(80.)), Some(px(60.)), Some(px(60.))]
    );
    // 40 px short: the rightmost of the lowest priority drops.
    let one = fit_columns(&needs, Some(px(260.)));
    assert_eq!(one, [Some(px(120.)), Some(px(80.)), Some(px(60.)), None]);
    // Shorter: both priority-20 columns go, then the 50; the kept first column stays
    // even when it alone does not fit.
    let two = fit_columns(&needs, Some(px(185.)));
    assert_eq!(two, [Some(px(105.)), Some(px(80.)), None, None]);
    let first = fit_columns(&needs, Some(px(50.)));
    assert_eq!(first, [Some(px(100.)), None, None, None]);
    // Before the room is known, every column at its minimum.
    let unknown = fit_columns(&needs, None);
    assert_eq!(
        unknown,
        [Some(px(100.)), Some(px(80.)), Some(px(60.)), Some(px(60.))]
    );
}

#[test]
fn shares_split_what_is_left() {
    let needs = [need(100., 2., 50), need(100., 1., 50), need(50., 0., 50)];
    let widths = fit_columns(&needs, Some(px(550.)));
    assert_eq!(widths, [Some(px(300.)), Some(px(200.)), Some(px(50.))]);
}

#[test]
fn edits_are_validated_by_their_column() {
    let cols = columns();
    let count = &cols[2];
    let en = Format::new(Locale::EN);
    let mut row = items()[0].clone();
    assert_eq!(count.edit_text(&row, &en).as_deref(), Some("3"));
    let before = row.clone();
    assert_eq!(
        count.commit_edit(&mut row, "three", &en),
        Err("Enter a whole number, 0 or more.".into())
    );
    assert!(count.commit_edit(&mut row, "-2", &en).is_err());
    assert!(count.commit_edit(&mut row, "2.5", &en).is_err());
    assert_eq!(row, before, "a refused edit changes nothing");
    assert_eq!(count.commit_edit(&mut row, " 1,200 ", &en), Ok(()));
    assert_eq!(row.count, Some(1200.));
    let de = Format::new(Locale::DE);
    assert_eq!(count.commit_edit(&mut row, "1.300", &de), Ok(()));
    assert_eq!(row.count, Some(1300.));
    assert!(
        cols[0].commit_edit(&mut row, "x", &en).is_err(),
        "not editable"
    );
    assert_eq!(cols[0].edit_text(&row, &en), None);
}

#[test]
fn numbers_parse_in_the_locale() {
    let en = Format::new(Locale::EN);
    let de = Format::new(Locale::DE);
    assert_eq!(parse_number("1,234.5", &en), Some(1234.5));
    assert_eq!(parse_number("1.234,5", &de), Some(1234.5));
    assert_eq!(parse_number("\u{2212}4", &en), Some(-4.));
    assert_eq!(parse_number("12\u{a0}000", &de), Some(12000.));
    assert_eq!(parse_number("", &en), None);
    assert_eq!(parse_number("12 kg", &en), None);
}

#[test]
fn columns_show_and_hide_against_their_defaults() {
    let cols = columns();
    let mut view = ViewState::default();
    assert!(view.is_visible(&cols[0]));
    assert!(!view.is_visible(&cols[4]), "hidden by default");
    view.set_visible(&cols[0], false);
    view.set_visible(&cols[4], true);
    assert!(!view.is_visible(&cols[0]) && view.is_visible(&cols[4]));
    assert_eq!(view.hidden, ["name"]);
    assert_eq!(view.shown, ["average"]);
    // Back to its default leaves no trace.
    view.set_visible(&cols[0], true);
    assert!(view.hidden.is_empty());
    view.reset_columns();
    assert!(view.columns_are_default() && !view.is_visible(&cols[4]));
}

#[cfg(feature = "serde")]
#[test]
fn the_view_state_round_trips() {
    let view = ViewState {
        sort: vec![SortKey::ascending("kind"), SortKey::descending("count")],
        hidden: vec!["price".into()],
        shown: vec!["average".into()],
    };
    let json = serde_json::to_string(&view).unwrap();
    assert_eq!(serde_json::from_str::<ViewState>(&json).unwrap(), view);
    // A stored view from before a field existed still reads.
    let old: ViewState = serde_json::from_str(r#"{"sort":[]}"#).unwrap();
    assert_eq!(old, ViewState::default());
}

mod rendered {
    use super::super::table::Entry;
    use super::*;
    use crate::gpui::{self, Entity, TestAppContext, VisualTestContext};

    fn table(cx: &mut TestAppContext) -> (Entity<Table<Item>>, &mut VisualTestContext) {
        cx.update(crate::init);
        let (table, cx) = cx.add_window_view(|_, cx| {
            Table::new("items", columns(), items(), cx)
                .group_by(|r: &Item| r.kind.into())
                .totals(true)
        });
        cx.run_until_parked();
        (table, cx)
    }

    #[gpui::test]
    fn a_table_renders_sorts_and_groups(cx: &mut TestAppContext) {
        let (table, cx) = table(cx);
        table.update(cx, |t, _| {
            assert_eq!(
                t.visible_columns(),
                [0, 1, 2, 3],
                "the hidden column is not shown"
            );
        });
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = events.clone();
        cx.update(|_, cx| {
            cx.subscribe(&table, move |_, event: &TableEvent, _| {
                seen.borrow_mut().push(event.clone());
            })
            .detach();
        });
        table.update(cx, |t, cx| t.sort_click(0, false, cx));
        cx.run_until_parked();
        table.update(cx, |t, _| {
            let order: Vec<&str> = t
                .entries
                .iter()
                .map(|e| match e {
                    Entry::Group(g) => t.groups[*g].0.as_ref(),
                    Entry::Row(r) => t.rows[*r].name,
                })
                .collect();
            // Groups in the order they first appear; rows sorted within them.
            assert_eq!(
                order,
                ["metal", "Axle", "bolt", "clamp", "wood", "cork", "dowel"]
            );
        });
        assert!(
            matches!(&events.borrow()[..], [TableEvent::ViewChanged(v)] if v.sort == [SortKey::ascending("name")])
        );
    }

    /// A sideways gesture over a table that scrolls sideways moves its columns, never
    /// its rows; the rows' own wheel stays with the table only while they scroll.
    #[gpui::test]
    fn the_tilt_wheel_scrolls_sideways_only(cx: &mut TestAppContext) {
        use gpui_kit::{Modifiers, ScrollDelta, ScrollEvent, TouchPhase, point, size};

        cx.update(crate::init);
        let (table, cx) = cx.add_window_view(|_, cx| {
            // Fixed widths: wider together than the window.
            let wide = columns()
                .into_iter()
                .map(|c| c.width(Width::Fixed(px(120.))))
                .collect();
            Table::new("items", wide, items(), cx).scroll_x(true)
        });
        cx.simulate_resize(size(px(220.), px(90.)));
        // The width is measured while drawing; the next frame lays out with it.
        for _ in 0..2 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
        table.update(cx, |t, _| {
            assert!(
                t.max_x > px(0.),
                "too narrow for its columns: {:?} {:?}",
                t.width,
                t.max_x
            )
        });
        let wheel = |x: f32, y: f32, shift: bool| ScrollEvent {
            position: point(px(150.), px(60.)),
            delta: ScrollDelta::Pixels(point(px(x), px(y))),
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            touch_phase: TouchPhase::Moved,
            ..ScrollEvent::default()
        };
        cx.simulate_event(wheel(-40., 0., false));
        cx.run_until_parked();
        table.update(cx, |t, _| {
            assert_eq!(t.x_offset, px(40.), "the tilt scrolls sideways");
            assert_eq!(
                t.scroll.0.borrow().base_handle.offset().y,
                px(0.),
                "not down"
            );
        });
        cx.simulate_event(wheel(0., -20., true));
        cx.run_until_parked();
        table.update(cx, |t, _| {
            assert_eq!(t.x_offset, px(60.), "shift and the wheel scroll sideways");
            assert_eq!(
                t.scroll.0.borrow().base_handle.offset().y,
                px(0.),
                "not down"
            );
        });
        cx.simulate_event(wheel(0., -20., false));
        cx.run_until_parked();
        table.update(cx, |t, _| {
            assert_eq!(t.x_offset, px(60.), "the plain wheel leaves the columns");
            assert!(
                t.scroll.0.borrow().base_handle.offset().y < px(0.),
                "it scrolls down"
            );
        });
    }

    #[gpui::test]
    fn cells_edit_from_the_keyboard(cx: &mut TestAppContext) {
        let (table, cx) = table(cx);
        cx.update(|window, cx| {
            let focus = table.read(cx).focus.clone();
            window.focus(&focus, cx);
        });
        // Down selects the first row; Enter edits its first editable cell.
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        table.update(cx, |t, _| {
            assert_eq!(t.selected(), Some(0));
            let editing = t.editing.as_ref().expect("editing");
            assert_eq!((editing.row, editing.column), (0, 2));
        });
        // A refused value keeps the editor open with its message.
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("lots");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        table.update(cx, |t, _| {
            let editing = t.editing.as_ref().expect("still editing");
            assert_eq!(
                editing.error.as_deref(),
                Some("Enter a whole number, 0 or more.")
            );
            assert_eq!(t.rows()[0].count, Some(3.));
        });
        // Escape cancels.
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        table.update(cx, |t, _| assert!(t.editing.is_none()));
        // Enter again, a good value, Enter commits.
        cx.simulate_keystrokes("enter ctrl-a");
        cx.simulate_input("7");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        table.update(cx, |t, _| {
            assert!(t.editing.is_none());
            assert_eq!(t.rows()[0].count, Some(7.));
        });
    }

    /// Many rows, one of them noted; the note column is wide and drops first in a
    /// narrow window, so the rows' height changes once the width is known.
    fn many(noted: Option<usize>) -> (Vec<Column<Item>>, Vec<Item>) {
        let columns = vec![
            Column::text("name", "Name", |r: &Item| Some(r.name.into()))
                .width(Width::Fixed(px(120.)))
                .priority(100),
            Column::text("kind", "Kind", |r: &Item| Some(r.kind.into()))
                .detail(move |r: &Item, f| (r.kind == "noted").then(|| f.count(1)))
                .width(Width::Fixed(px(400.)))
                .priority(10),
        ];
        let rows = (0..100)
            .map(|i| {
                item(
                    "row",
                    if Some(i) == noted { "noted" } else { "plain" },
                    None,
                    1.,
                )
            })
            .collect();
        (columns, rows)
    }

    /// Whether row `row` (an entry, no groups) lies wholly in the rows' viewport.
    fn in_view(t: &Table<Item>, row: usize, row_height: crate::gpui::Pixels) -> bool {
        let handle = t.scroll.0.borrow().base_handle.clone();
        let top = -handle.offset().y;
        let height = handle.bounds().size.height;
        let at = row_height * row as f32;
        height > px(0.) && at >= top - px(0.5) && at + row_height <= top + height + px(0.5)
    }

    /// A selection made before the table has its size scrolls into view once it has
    /// it: here the first frames lay the table out tall enough to show the row
    /// without scrolling (as a pane that is not constrained yet would), then the
    /// table gets its real, short height and narrower rows.
    #[gpui::test]
    fn a_selection_made_before_the_table_has_its_size_lands_in_view(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (table, cx) = cx.add_window_view(|_, cx| {
            let (columns, rows) = many(Some(3));
            let mut table = Table::new("many", columns, rows, cx);
            table.select(Some(80), cx);
            table
        });
        let frames = |cx: &mut VisualTestContext| {
            for _ in 0..4 {
                cx.update(|window, cx| window.draw(cx).clear(cx));
                cx.run_until_parked();
            }
        };
        cx.simulate_resize(gpui_kit::size(px(900.), px(5000.)));
        frames(cx);
        table.read_with(cx, |t, _| {
            assert_eq!(
                t.scroll.0.borrow().base_handle.offset().y,
                px(0.),
                "all rows fit: nothing to scroll yet"
            )
        });
        cx.simulate_resize(gpui_kit::size(px(320.), px(240.)));
        frames(cx);
        cx.update(|window, cx| {
            table.update(cx, |t, cx| {
                let layout = t.layout(window, cx);
                assert_eq!(layout.len(), 1, "the note column dropped");
                let height = t.row_height(&layout, cx);
                assert_eq!(height, tokens(cx).metrics.table_row);
                assert!(
                    in_view(t, 80, height),
                    "row 80 is in view: offset {:?}, viewport {:?}",
                    t.scroll.0.borrow().base_handle.offset(),
                    t.scroll.0.borrow().base_handle.bounds()
                );
            })
        });
    }

    /// Two lines only when a shown column's detail has text in some row.
    #[gpui::test]
    fn rows_are_two_lines_only_for_a_detail_with_text(cx: &mut TestAppContext) {
        cx.update(crate::init);
        for (noted, two) in [(None, false), (Some(99), true)] {
            let (table, cx) = cx.add_window_view(move |_, cx| {
                let (columns, rows) = many(noted);
                Table::new("many", columns, rows, cx)
            });
            cx.simulate_resize(gpui_kit::size(px(900.), px(400.)));
            cx.run_until_parked();
            cx.update(|window, cx| {
                table.update(cx, |t, cx| {
                    let layout = t.layout(window, cx);
                    assert_eq!(layout.len(), 2, "both columns shown");
                    let m = tokens(cx).metrics;
                    let expected = if two { m.list_row } else { m.table_row };
                    assert_eq!(t.row_height(&layout, cx), expected, "noted {noted:?}");
                })
            });
        }
    }

    /// A fitted column is as wide as its total, wider than any row's value. (The
    /// total is drawn semibold and measured so; the test text system draws every
    /// weight alike, so that half shows in the showcase's Orders total only.)
    #[gpui::test]
    fn a_fitted_column_fits_its_total(cx: &mut TestAppContext) {
        use super::super::measure::{CELL_PAD, Face, text_width};
        cx.update(crate::init);
        let (table, cx) = cx.add_window_view(|_, cx| {
            let columns = vec![
                Column::text("name", "Name", |r: &Item| Some(r.name.into())),
                Column::number(
                    "price",
                    "Price",
                    |r: &Item| Some(r.price),
                    |v, f| f.decimal(v, 2),
                )
                .total(Total::Sum)
                .width(Width::Fit),
            ];
            let rows = (0..40)
                .map(|_| item("row", "plain", None, 99_999.99))
                .collect();
            Table::new("fit", columns, rows, cx).totals(true)
        });
        cx.simulate_resize(gpui_kit::size(px(900.), px(400.)));
        cx.run_until_parked();
        cx.update(|window, cx| {
            table.update(cx, |t, cx| {
                let format = Format::of(cx);
                let total = t.columns()[1].total_of(t.rows(), &format).expect("a total");
                let needed =
                    text_width(&total.text, Face::BodySemibold, window, cx) + CELL_PAD * 2.;
                let width = t
                    .layout(window, cx)
                    .into_iter()
                    .find(|&(i, _)| i == 1)
                    .map(|(_, w)| w)
                    .expect("shown");
                assert!(
                    width >= needed,
                    "the total {:?} needs {needed:?}, the column has {width:?}",
                    total.text
                );
            })
        });
    }

    #[gpui::test]
    fn a_table_is_one_tab_stop_that_types_ahead(cx: &mut TestAppContext) {
        let (table, cx) = table(cx);
        let focus = cx.update(|_, cx| table.read(cx).focus.clone());
        assert!(focus.tab_stop, "the table is a Tab stop");
        cx.update(|window, cx| window.focus(&focus, cx));
        let name = |cx: &mut VisualTestContext| {
            table.update(cx, |t, _| t.selected().map(|r| t.rows()[r].name))
        };
        let order: Vec<&str> = table.update(cx, |t, _| {
            t.entries
                .iter()
                .filter_map(|e| match e {
                    Entry::Row(r) => Some(t.rows[*r].name),
                    Entry::Group(_) => None,
                })
                .collect()
        });
        cx.simulate_keystrokes("end");
        assert_eq!(name(cx), order.last().copied());
        cx.simulate_keystrokes("home");
        assert_eq!(name(cx), order.first().copied());
        // A letter jumps to the next row whose first column starts with it.
        cx.simulate_keystrokes("d");
        assert_eq!(name(cx), Some("dowel"));
        cx.simulate_keystrokes("space");
        assert_eq!(name(cx), Some("dowel"));
    }

    #[gpui::test]
    fn a_write_refused_later_reopens_the_editor(cx: &mut TestAppContext) {
        let (table, cx) = table(cx);
        cx.update(|window, cx| {
            table.update(cx, |t, cx| {
                t.reject_edit(1, "count", "12", "The server is offline.", window, cx)
            });
        });
        cx.run_until_parked();
        table.update(cx, |t, cx| {
            let (row, column, error) = t.editing().expect("editing again");
            assert_eq!((row, column.as_ref()), (1, "count"));
            assert_eq!(error.map(|e| e.as_ref()), Some("The server is offline."));
            assert_eq!(t.selected(), Some(1));
            let editing = t.editing.as_ref().unwrap();
            assert_eq!(editing.input.read(cx).value().as_ref(), "12");
        });
        // An unknown column opens nothing.
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| {
            table.update(cx, |t, cx| {
                t.reject_edit(0, "colour", "x", "No.", window, cx)
            });
        });
        table.update(cx, |t, _| assert!(t.editing().is_none()));
    }
}

#[test]
fn a_badge_column_keeps_its_text_and_tone() {
    let column = Column::text("kind", "Kind", |r: &Item| Some(r.kind.into()))
        .tone(|r: &Item| {
            if r.kind == "metal" {
                crate::Tone::Info
            } else {
                crate::Tone::Normal
            }
        })
        .badge();
    assert!(column.is_badge());
    let f = Format::new(Locale::EN);
    let text = column.text_of(&items()[0], &f).unwrap();
    assert_eq!(
        (text.text.as_str(), text.tone),
        ("metal", crate::Tone::Info)
    );
}

#[test]
fn a_fact_keeps_its_values_tone() {
    let mut late = crate::format::Formatted::from("Sun 13 Dec".to_owned());
    late.tone = Tone::Bad;
    assert_eq!(Fact::new("Due", late).value.tone, Tone::Bad);
    // Plain text stays plain.
    assert_eq!(Fact::new("Customer", "Dev Patel").value.tone, Tone::Normal);
}

mod drawn {
    use crate::gpui::prelude::*;
    use crate::gpui::{self, Context, Render, TestAppContext, Window, div};
    use crate::parts::{EmptyState, Fact, Tone, facts};

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let mut late = crate::format::Formatted::from("Sun 13 Dec".to_owned());
            late.tone = Tone::Bad;
            div()
                .child(facts([Fact::new("Due", late)], cx))
                .child(EmptyState::nothing_yet("orders-none", "No orders yet"))
        }
    }

    /// A status column and the line it sits in: a badge column beside a text one.
    #[derive(Clone)]
    struct Order {
        number: &'static str,
        status: &'static str,
    }

    struct Pills {
        table: gpui::Entity<super::super::Table<Order>>,
    }

    impl Render for Pills {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            use crate::parts::{PaneHeader, section_header, toned_badge};
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(PaneHeader::new("pane", "Order 1120").badge(
                    toned_badge("Confirmed", Tone::Info, cx).debug_selector(|| "pane-pill".into()),
                ))
                .child(section_header("Items", Some("2".into()), cx))
                .child(div().flex_1().child(self.table.clone()))
        }
    }

    /// The capitals' middle of the text in `bounds`, drawn in the body or a role of
    /// `size` (in rems) on one line box.
    fn caps_middle(bounds: gpui::Bounds<gpui::Pixels>, size: f32, cx: &gpui::App) -> f32 {
        let unit = crate::tokens(cx).metrics.unit;
        f32::from(bounds.center().y + unit * size * crate::parts::cap_drop(cx))
    }

    /// A pill hugs its text and sits on the middle of the line beside it: its own
    /// capitals in its middle, and that middle on the capitals of the text beside it,
    /// in a table row, a pane's header and a section's header, at both densities.
    #[gpui::test]
    fn pills_hug_their_text_and_centre_on_their_line(cx: &mut TestAppContext) {
        use crate::parts::{Column, Table, pill_height};
        use crate::{Appearance, Density};
        cx.update(crate::init);
        for density in [Density::Compact, Density::Comfortable] {
            cx.update(|cx| {
                let appearance = Appearance {
                    density,
                    ..Appearance::default()
                };
                crate::theme::apply(appearance, None, cx);
            });
            let (_, vcx) = cx.add_window_view(|window, cx| {
                // As the kit's windows are: the rem is the density's unit.
                window.set_rem_size(crate::tokens(cx).metrics.unit);
                let columns = vec![
                    Column::text("number", "Order", |r: &Order| Some(r.number.into())),
                    Column::text("status", "Status", |r: &Order| Some(r.status.into())).badge(),
                ];
                let rows = vec![
                    Order {
                        number: "1120",
                        status: "Confirmed",
                    },
                    Order {
                        number: "1119",
                        status: "In progress",
                    },
                ];
                let table = cx.new(|cx| Table::new("orders", columns, rows, cx));
                Pills { table }
            });
            vcx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(500.)));
            for _ in 0..3 {
                vcx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                });
                vcx.run_until_parked();
            }
            // A selector names the last element drawn with it: the last row's.
            let mut bounds = |name: &'static str| vcx.debug_bounds(name).expect(name);
            let pairs = [
                ("pane", bounds("pane-pill"), bounds("pane-title"), 16. / 14.),
                (
                    "section",
                    bounds("section-count"),
                    bounds("section-title"),
                    1.,
                ),
                ("row", bounds("badge"), bounds("cell-text"), 1.),
            ];
            let status = bounds("badge-cell");
            let own_text = bounds("badge-text");
            vcx.update(|window, cx| {
                let height = pill_height(cx);
                // Layout snaps lengths and places to device pixels: within one. (The
                // test font's capitals drop 0.026 em, Segoe UI's 0.064 em: the
                // snapshots show the real face.)
                let within = 1. / window.scale_factor();
                for (line, pill, beside, size) in pairs {
                    assert_eq!(pill.size.height, height, "{density:?}: {line}");
                    let (pill_middle, caps) =
                        (f32::from(pill.center().y), caps_middle(beside, size, cx));
                    assert!(
                        (pill_middle - caps).abs() <= within,
                        "{density:?}: the {line}'s pill is centred at {pill_middle}, the \
                         capitals beside it at {caps}"
                    );
                }
                let pill = pairs[2].1;
                // Its own text's line is lifted by its capitals' drop, so they sit in
                // its middle.
                let caption = crate::tokens(cx).metrics.unit * (12. / 14.);
                let lifted = pill.center().y - caption * crate::parts::cap_drop(cx);
                assert!(
                    (f32::from(own_text.center().y - lifted)).abs() <= within,
                    "{density:?}: the pill's text {own_text:?} in {pill:?}"
                );
                assert!(
                    pill.size.width < status.size.width / 2.,
                    "{density:?}: the pill hugs its text, {pill:?} in {status:?}"
                );
                assert_eq!(pill.left(), status.left() + super::super::measure::CELL_PAD);
            });
        }
    }

    #[gpui::test]
    fn facts_and_empty_states_can_be_found(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Host);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("fact-Due").is_some());
        assert!(cx.debug_bounds("empty-state-orders-none").is_some());
    }
}

/// The list's foot takes the totals row's start, before the first column with a
/// total, on the table's bottom edge; without totals, a row of its own.
mod foot {
    use super::*;
    use crate::gpui::{self, Context, Entity, Render, TestAppContext, Window, div, px, size};

    struct Host {
        table: Entity<Table<Item>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            let foot = div().debug_selector(|| "the-foot".into()).child("4 items");
            self.table
                .update(cx, |t, _| t.set_foot(Some(foot.into_any_element())));
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(self.table.clone())
        }
    }

    fn drawn(totals: bool, cx: &mut TestAppContext) -> &mut gpui::VisualTestContext {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(move |_, cx| Host {
            table: cx.new(|cx| Table::new("items", columns(), items(), cx).totals(totals)),
        });
        cx.simulate_resize(size(px(900.), px(600.)));
        for _ in 0..3 {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            cx.run_until_parked();
        }
        cx
    }

    #[gpui::test]
    fn the_foot_starts_the_totals_row_at_the_bottom(cx: &mut TestAppContext) {
        let cx = drawn(true, cx);
        let foot = cx.debug_bounds("table-foot").expect("the foot's span");
        assert!(cx.debug_bounds("the-foot").is_some());
        assert_eq!(foot.left(), px(0.));
        assert_eq!(foot.bottom(), px(600.), "on the bottom edge");
        // The span ends where the first column with a total starts: name and kind.
        assert!(foot.size.width > px(100.) && foot.size.width < px(900.));
    }

    #[gpui::test]
    fn without_totals_the_foot_is_a_row(cx: &mut TestAppContext) {
        let cx = drawn(false, cx);
        let foot = cx.debug_bounds("table-foot").expect("the foot's row");
        assert_eq!(foot.bottom(), px(600.));
        assert_eq!(foot.size.width, px(900.));
    }
}
