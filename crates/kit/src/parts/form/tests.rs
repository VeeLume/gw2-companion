//! Forms in a window: checking, saving together and as you go, calculated values.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use super::*;
use crate::format::{Locale, set_locale};
use crate::gpui::component::Root;
use crate::gpui::prelude::FluentBuilder as _;
use crate::gpui::{
    self, App, Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render, Styled as _,
    Task, TestAppContext, VisualTestContext, Window, div, px, size,
};
use crate::gpui::{AppContext as _, InteractiveElement as _};

/// How a pretend store answers.
#[derive(Default)]
struct Store {
    fail: Cell<bool>,
    field_errors: RefCell<Vec<(SharedString, SharedString)>>,
    saved: RefCell<Vec<Vec<Entry>>>,
}

const STORE_TAKES: Duration = Duration::from_millis(100);

impl Store {
    fn answer(&self) -> Result<(), SaveError> {
        if self.fail.get() {
            let mut error = SaveError::new("Not saved: the server did not answer.");
            for (id, message) in self.field_errors.borrow().iter() {
                error = error.field(id.clone(), message.clone());
            }
            Err(error)
        } else {
            Ok(())
        }
    }
}

fn save_all(
    store: &Rc<Store>,
) -> impl Fn(Vec<Entry>, &mut App) -> Task<Result<(), SaveError>> + use<> {
    let store = store.clone();
    move |entries, cx| {
        let store = store.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(STORE_TAKES).await;
            let answer = store.answer();
            if answer.is_ok() {
                store.saved.borrow_mut().push(entries);
            }
            answer
        })
    }
}

fn save_one(store: &Rc<Store>) -> impl Fn(Entry, &mut App) -> Task<Result<(), SaveError>> + use<> {
    let store = store.clone();
    move |entry, cx| {
        let store = store.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(STORE_TAKES).await;
            let answer = store.answer();
            if answer.is_ok() {
                store.saved.borrow_mut().push(vec![entry]);
            }
            answer
        })
    }
}

/// A window with the form's fields, its bar, and somewhere else to put focus.
struct Host {
    form: Entity<Form>,
    elsewhere: FocusHandle,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let fields = self.form.read(cx).fields().to_vec();
        // Value rows go in a list of values, as an app shows them.
        let rows = fields.iter().all(|f| f.read(cx).is_row());
        div()
            .size_full()
            .when(rows, |el| el.child(value_list(fields.clone())))
            .when(!rows, |el| el.children(fields))
            .child(self.form.clone())
            .child(
                div()
                    .id("elsewhere")
                    .size(px(20.))
                    .track_focus(&self.elsewhere),
            )
    }
}

fn profile() -> Vec<Field> {
    vec![
        Field::text("name", "Name")
            .value("Linden Joinery")
            .expect("Enter the workshop's name"),
        Field::number("hours", "Hours per job")
            .unit("h")
            .value(6.)
            .expect("Enter a whole number of hours, like 6"),
        Field::multi_line("notes", "Notes").optional(),
    ]
}

fn pricing() -> Vec<Field> {
    vec![
        Field::number("overhead", "Overhead")
            .decimals(1)
            .unit("%")
            .value(18.),
        Field::number("price", "Suggested price")
            .decimals(2)
            .calculated(70.8),
    ]
}

fn open(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<'_, Form>) -> Form + 'static,
) -> (Entity<Host>, &mut VisualTestContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::motion::set_enabled(false, cx);
        set_locale(Locale::EN, cx);
    });
    let host = Rc::new(RefCell::new(None));
    let slot = host.clone();
    let (_, vcx) = cx.add_window_view(move |window, cx| {
        let form = cx.new(|cx| build(window, cx));
        let view = cx.new(|cx| Host {
            form,
            elsewhere: cx.focus_handle(),
        });
        *slot.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    vcx.simulate_resize(size(px(900.), px(1200.)));
    // Fields hear focus move (and are left) only in an active window.
    vcx.update(|window, _| window.activate_window());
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

fn form(host: &Entity<Host>, cx: &mut VisualTestContext) -> Entity<Form> {
    host.read_with(cx, |h, _| h.form.clone())
}

fn field(host: &Entity<Host>, id: &str, cx: &mut VisualTestContext) -> Entity<FormField> {
    let form = form(host, cx);
    form.read_with(cx, |f, _| f.field(id))
}

/// Focus field `id` and type `text` into it, as the user would.
fn type_into(host: &Entity<Host>, id: &str, text: &str, cx: &mut VisualTestContext) {
    let field = field(host, id, cx);
    cx.update(|window, cx| {
        field.update(cx, |f, cx| {
            f.focus(window, cx);
            f.enter(text, window, cx);
        });
    });
    settle(cx);
}

/// Put focus somewhere outside the form: the field focused is left.
fn leave(host: &Entity<Host>, cx: &mut VisualTestContext) {
    let elsewhere = host.read_with(cx, |h, _| h.elsewhere.clone());
    cx.update(|window, cx| elsewhere.focus(window, cx));
    settle(cx);
}

fn error(host: &Entity<Host>, id: &str, cx: &mut VisualTestContext) -> Option<SharedString> {
    let field = field(host, id, cx);
    field.read_with(cx, |f, _| f.error().cloned())
}

fn value(host: &Entity<Host>, id: &str, cx: &mut VisualTestContext) -> Option<Value> {
    let field = field(host, id, cx);
    cx.update(|_, cx| field.read(cx).value(cx))
}

fn wait(cx: &mut VisualTestContext, duration: Duration) {
    cx.executor().advance_clock(duration);
    settle(cx);
}

#[gpui::test]
fn a_field_checks_when_left_and_clears_as_soon_as_it_is_right(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(profile(), save_all(&store), w, cx)
    });
    type_into(&host, "hours", "6.5", cx);
    assert_eq!(error(&host, "hours", cx), None, "no error while typing");
    leave(&host, cx);
    assert_eq!(
        error(&host, "hours", cx).as_deref(),
        Some("Enter a whole number of hours, like 6")
    );
    // Back in the field: the error goes with the first keystroke that makes it right.
    type_into(&host, "hours", "7", cx);
    assert_eq!(error(&host, "hours", cx), None);
    assert_eq!(value(&host, "hours", cx), Some(Value::Number(Some(7.))));
    // An optional field left empty is right; a required one is not.
    type_into(&host, "notes", "", cx);
    type_into(&host, "name", "  ", cx);
    leave(&host, cx);
    assert_eq!(error(&host, "notes", cx), None);
    assert_eq!(
        error(&host, "name", cx).as_deref(),
        Some("Enter the workshop's name")
    );
}

#[gpui::test]
fn saving_checks_every_field_and_focuses_the_first_wrong_one(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let saver = store.clone();
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(profile(), save_all(&saver), w, cx)
    });
    // Typed without ever leaving the fields: only the save checks them.
    for (id, text) in [("name", ""), ("hours", "lots")] {
        let field = field(&host, id, cx);
        cx.update(|window, cx| field.update(cx, |f, cx| f.enter(text, window, cx)));
    }
    settle(cx);
    assert_eq!(error(&host, "name", cx), None);
    let form = form(&host, cx);
    cx.update(|window, cx| form.update(cx, |f, cx| f.save(window, cx)));
    settle(cx);
    assert!(error(&host, "name", cx).is_some());
    assert!(error(&host, "hours", cx).is_some());
    let name = field(&host, "name", cx);
    assert!(cx.update(|window, cx| name.read(cx).is_focused(window, cx)));
    assert_eq!(
        form.read_with(cx, |f, _| f.status().clone()),
        FormStatus::Idle
    );
    assert!(store.saved.borrow().is_empty(), "nothing wrong is saved");
}

#[gpui::test]
fn changes_are_counted_and_discarded(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(profile(), save_all(&store), w, cx)
    });
    let form = form(&host, cx);
    let changes = |cx: &mut VisualTestContext| cx.update(|_, cx| form.read(cx).changes(cx));
    assert_eq!(changes(cx), 0);
    type_into(&host, "name", "Oak and Iron", cx);
    type_into(&host, "hours", "8", cx);
    assert_eq!(changes(cx), 2);
    // Typing the saved value back is no change.
    type_into(&host, "hours", "6", cx);
    assert_eq!(changes(cx), 1);
    type_into(&host, "hours", "8", cx);
    cx.update(|window, cx| form.update(cx, |f, cx| f.discard(window, cx)));
    settle(cx);
    assert_eq!(changes(cx), 0);
    assert_eq!(
        value(&host, "name", cx),
        Some(Value::Text("Linden Joinery".into()))
    );
    assert_eq!(value(&host, "hours", cx), Some(Value::Number(Some(6.))));
}

#[gpui::test]
fn saving_together_lands_or_fails_keeping_the_edits(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let saver = store.clone();
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(profile(), save_all(&saver), w, cx)
    });
    let form = form(&host, cx);
    let status = |cx: &mut VisualTestContext| form.read_with(cx, |f, _| f.status().clone());
    let changes = |cx: &mut VisualTestContext| cx.update(|_, cx| form.read(cx).changes(cx));

    // A failure says why in the bar and at the field the store named; edits stay.
    store.fail.set(true);
    store
        .field_errors
        .borrow_mut()
        .push(("name".into(), "Another workshop has this name".into()));
    type_into(&host, "name", "Oak and Iron", cx);
    type_into(&host, "hours", "8", cx);
    cx.update(|window, cx| form.update(cx, |f, cx| f.save(window, cx)));
    settle(cx);
    assert_eq!(status(cx), FormStatus::Saving);
    wait(cx, STORE_TAKES);
    assert_eq!(
        status(cx),
        FormStatus::Failed("Not saved: the server did not answer.".into())
    );
    assert_eq!(
        error(&host, "name", cx).as_deref(),
        Some("Another workshop has this name")
    );
    assert_eq!(changes(cx), 2);
    assert_eq!(
        value(&host, "name", cx),
        Some(Value::Text("Oak and Iron".into()))
    );

    // Saved: the store holds the values, nothing is left to save, Save says so a while.
    store.fail.set(false);
    cx.update(|window, cx| form.update(cx, |f, cx| f.save(window, cx)));
    wait(cx, STORE_TAKES);
    assert_eq!(status(cx), FormStatus::Saved);
    assert_eq!(changes(cx), 0);
    let saved = store.saved.borrow().last().cloned().unwrap_or_default();
    assert!(saved.contains(&Entry {
        id: "hours".into(),
        value: Value::Number(Some(8.)),
        calculated: false,
    }));
    wait(cx, crate::parts::DONE_FOR);
    assert_eq!(status(cx), FormStatus::Idle);
}

#[gpui::test]
fn saving_as_you_go_marks_each_field(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let saver = store.clone();
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_as_you_go(pricing(), save_one(&saver), w, cx)
    });
    let overhead = field(&host, "overhead", cx);
    let mark = |cx: &mut VisualTestContext| overhead.read_with(cx, |f, _| f.mark().clone());

    // Leaving the field saves it: Saving, then Saved, then gone after a while.
    type_into(&host, "overhead", "22.5", cx);
    assert_eq!(mark(cx), SaveMark::Idle);
    leave(&host, cx);
    assert_eq!(mark(cx), SaveMark::Saving);
    wait(cx, STORE_TAKES);
    assert_eq!(mark(cx), SaveMark::Saved);
    assert_eq!(store.saved.borrow().len(), 1);
    wait(cx, SAVED_FOR);
    assert_eq!(mark(cx), SaveMark::Idle, "without motion it goes at once");

    // A pause in typing saves too.
    type_into(&host, "overhead", "20", cx);
    wait(cx, PAUSE);
    assert_eq!(mark(cx), SaveMark::Saving);
    wait(cx, STORE_TAKES);
    assert_eq!(store.saved.borrow().len(), 2);

    // A failure stays at the field and keeps the typed value; Try again saves it.
    store.fail.set(true);
    type_into(&host, "overhead", "30", cx);
    leave(&host, cx);
    wait(cx, STORE_TAKES);
    assert_eq!(
        mark(cx),
        SaveMark::Failed("Not saved: the server did not answer.".into())
    );
    assert_eq!(value(&host, "overhead", cx), Some(Value::Number(Some(30.))));
    store.fail.set(false);
    cx.update(|_, cx| overhead.update(cx, |_, cx| cx.emit(FieldEvent::Retry)));
    settle(cx);
    assert_eq!(mark(cx), SaveMark::Saving);
    wait(cx, STORE_TAKES);
    assert_eq!(mark(cx), SaveMark::Saved);
    assert_eq!(store.saved.borrow().len(), 3);

    // A wrong value is not saved: the field says what would be right.
    type_into(&host, "overhead", "12.25", cx);
    leave(&host, cx);
    assert_eq!(mark(cx), SaveMark::Idle);
    assert!(error(&host, "overhead", cx).is_some());
    assert_eq!(store.saved.borrow().len(), 3);
}

#[gpui::test]
fn a_calculated_value_can_be_typed_over_and_restored(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let saver = store.clone();
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_as_you_go(pricing(), save_one(&saver), w, cx)
    });
    let form = form(&host, cx);
    let price = field(&host, "price", cx);
    assert!(price.read_with(cx, |f, _| f.uses_calculated()));
    assert_eq!(value(&host, "price", cx), Some(Value::Number(Some(70.8))));

    // The calculation moves while the field follows it; nothing to save.
    cx.update(|window, cx| {
        form.update(cx, |f, cx| f.set_calculated("price", 74.4, window, cx));
    });
    settle(cx);
    assert_eq!(value(&host, "price", cx), Some(Value::Number(Some(74.4))));
    assert!(!cx.update(|_, cx| price.read(cx).is_changed(cx)));

    // Typed over: the badge becomes Use calculated; the typed value is saved as such.
    type_into(&host, "price", "75", cx);
    leave(&host, cx);
    wait(cx, STORE_TAKES);
    assert!(price.read_with(cx, |f, _| f.is_overridden()));
    let last = || store.saved.borrow().last().and_then(|e| e.first().cloned());
    assert_eq!(
        last(),
        Some(Entry {
            id: "price".into(),
            value: Value::Number(Some(75.)),
            calculated: false,
        })
    );
    // A new calculation leaves the typed value alone.
    cx.update(|window, cx| {
        form.update(cx, |f, cx| f.set_calculated("price", 80., window, cx));
    });
    settle(cx);
    assert_eq!(value(&host, "price", cx), Some(Value::Number(Some(75.))));

    // Use calculated brings the calculation back and saves that the field follows it.
    cx.update(|window, cx| price.update(cx, |f, cx| f.use_calculated(window, cx)));
    wait(cx, STORE_TAKES);
    assert!(price.read_with(cx, |f, _| f.uses_calculated()));
    assert_eq!(value(&host, "price", cx), Some(Value::Number(Some(80.))));
    assert_eq!(
        last(),
        Some(Entry {
            id: "price".into(),
            value: Value::Number(Some(80.)),
            calculated: true,
        })
    );
}

#[gpui::test]
fn numbers_read_and_show_by_locale(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(
            vec![Field::number("stock", "Stock").decimals(1)],
            save_all(&store),
            w,
            cx,
        )
    });
    let shown = |cx: &mut VisualTestContext| {
        let field = field(&host, "stock", cx);
        cx.update(|_, cx| match &field.read(cx).editor_text(cx) {
            Some(text) => text.clone(),
            None => SharedString::default(),
        })
    };
    type_into(&host, "stock", "1234.5", cx);
    leave(&host, cx);
    assert_eq!(value(&host, "stock", cx), Some(Value::Number(Some(1234.5))));
    assert_eq!(shown(cx).as_ref(), "1,234.5", "grouped once left");
    // German reads German: the English text is not a German number.
    cx.update(|_, cx| set_locale(Locale::DE, cx));
    type_into(&host, "stock", "1.234,5", cx);
    leave(&host, cx);
    assert_eq!(value(&host, "stock", cx), Some(Value::Number(Some(1234.5))));
    assert_eq!(shown(cx).as_ref(), "1.234,5");
    type_into(&host, "stock", "12.5", cx);
    assert_eq!(value(&host, "stock", cx), None);
    // Focused again, the digits are ungrouped for editing.
    type_into(&host, "stock", "1234,5", cx);
    leave(&host, cx);
    let field = field(&host, "stock", cx);
    cx.update(|window, cx| field.update(cx, |f, cx| f.focus(window, cx)));
    settle(cx);
    assert_eq!(shown(cx).as_ref(), "1234,5");
}

#[gpui::test]
fn dates_and_times_are_typed_in_the_locales_order(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(
            vec![
                Field::date("opened", "Opening date"),
                Field::time("opens", "Opens at").step(15),
            ],
            save_all(&store),
            w,
            cx,
        )
    });
    cx.update(|_, cx| set_locale(Locale::DE, cx));
    type_into(&host, "opened", "24.12.2026", cx);
    type_into(&host, "opens", "0730", cx);
    leave(&host, cx);
    assert_eq!(
        value(&host, "opened", cx),
        Some(Value::Date(NaiveDate::from_ymd_opt(2026, 12, 24)))
    );
    assert_eq!(
        value(&host, "opens", cx),
        Some(Value::Time(chrono::NaiveTime::from_hms_opt(7, 30, 0)))
    );
    type_into(&host, "opened", "31.02.2026", cx);
    leave(&host, cx);
    assert!(error(&host, "opened", cx).is_some());
}

/// The calendar opens under the date field, left-aligned with it.
#[gpui::test]
fn the_calendar_opens_under_the_field_from_its_left_edge(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(
            vec![Field::date("opened", "Opening date")],
            save_all(&store),
            w,
            cx,
        )
    });
    let date = field(&host, "opened", cx);
    cx.update(|window, cx| date.update(cx, |f, cx| f.open_picker(window, cx)));
    settle(cx);
    let field = cx.debug_bounds("kit-picker-field").expect("the date field");
    let picker = cx.debug_bounds("kit-picker").expect("the calendar is open");
    let padding = crate::space::S8;
    // The calendar sits inside the popover's tight padding (and its 1 px border); the popup
    // keeps 8 px from the window's edge, where this field starts.
    let inset = picker.left() - field.left().max(px(8.));
    assert!(
        inset >= padding && inset <= padding + px(2.),
        "the popover starts at the field's left edge: {inset:?}"
    );
    assert!(picker.top() > field.bottom(), "under the field");
}

/// The calendar's button opens it and closes it again; Esc closes it too.
#[gpui::test]
fn the_calendar_button_opens_and_closes_it(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let (_, cx) = open(cx, move |w, cx| {
        Form::save_together(
            vec![Field::date("opened", "Opening date")],
            save_all(&store),
            w,
            cx,
        )
    });
    let click = |cx: &mut VisualTestContext| {
        let button = cx.debug_bounds("kit-date-button").expect("the button");
        cx.simulate_click(button.center(), Default::default());
        settle(cx);
    };
    click(cx);
    assert!(cx.debug_bounds("kit-picker").is_some(), "opened");
    click(cx);
    assert!(
        cx.debug_bounds("kit-picker").is_none(),
        "closed by its button"
    );
    click(cx);
    assert!(cx.debug_bounds("kit-picker").is_some(), "opened again");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.debug_bounds("kit-picker").is_none(), "closed by Esc");
}

#[test]
fn a_picker_flips_to_the_fields_right_edge_only_without_room() {
    use crate::gpui::{Anchor, Bounds, point, size};
    let field = |x: f32, w: f32| Bounds::new(point(px(x), px(100.)), size(px(w), px(30.)));
    let anchor = |f, width: f32, viewport: f32| picker_anchor(f, px(width), px(viewport));
    // Room to the right: from the field's left edge, even when wider than the field.
    assert_eq!(anchor(field(20., 160.), 280., 900.), Anchor::TopLeft);
    // A field near the window's right edge: right-aligned with the field.
    assert_eq!(anchor(field(700., 180.), 280., 900.), Anchor::TopRight);
    // No room either way (a narrow window): left, and the popup keeps to the window.
    assert_eq!(anchor(field(10., 100.), 280., 200.), Anchor::TopLeft);
    // Not yet drawn: a calendar's width is assumed.
    assert_eq!(anchor(field(700., 180.), 0., 900.), Anchor::TopRight);
}

use chrono::NaiveDate;

#[gpui::test]
fn a_page_may_leave_from_its_own_update(cx: &mut TestAppContext) {
    // The page's button listener runs inside the page's update; leaving with nothing
    // unsaved must not update the page again while it is still being updated.
    let store = Rc::new(Store::default());
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(profile(), save_all(&store), w, cx)
    });
    let left = Rc::new(Cell::new(false));
    let seen = left.clone();
    cx.update(|window, cx| {
        host.update(cx, |page, cx| {
            let this = cx.entity().downgrade();
            let seen = seen.clone();
            Form::leave(
                &page.form,
                move |_, cx| {
                    this.update(cx, |_, cx| cx.notify()).ok();
                    seen.set(true);
                },
                window,
                cx,
            );
        });
    });
    settle(cx);
    assert!(left.get(), "left the page");
}

/// The kit's month: arrows move a day or a week, Page Down a month, Home to the week's
/// first day (Monday in English), Enter picks and closes.
#[gpui::test]
fn the_calendar_moves_by_keys_and_picks_with_enter(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(
            vec![Field::date("opened", "Opening date")],
            save_all(&store),
            w,
            cx,
        )
    });
    type_into(&host, "opened", "16 Dec 2026", cx);
    let date = field(&host, "opened", cx);
    cx.update(|window, cx| date.update(cx, |f, cx| f.open_picker(window, cx)));
    settle(cx);
    assert!(
        cx.debug_bounds("kit-month-grid").is_some(),
        "the month is open"
    );
    // Wednesday 16 Dec, then Thursday 17, Thursday 24, Sunday 24 Jan, Monday 18 Jan.
    cx.simulate_keystrokes("right down pagedown home enter");
    settle(cx);
    assert!(cx.debug_bounds("kit-picker").is_none(), "a pick closes it");
    assert_eq!(
        value(&host, "opened", cx),
        Some(Value::Date(NaiveDate::from_ymd_opt(2027, 1, 18)))
    );
}

/// In German the month's names are German and its week starts on Monday; in US
/// English it starts on Sunday.
#[gpui::test]
fn the_calendar_speaks_the_locale(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(
            vec![Field::date("opened", "Opening date")],
            save_all(&store),
            w,
            cx,
        )
    });
    cx.update(|_, cx| set_locale(Locale::DE, cx));
    let f = cx.update(|_, cx| crate::format::Format::of(cx));
    assert_eq!(f.month_heading(2026, 12).text, "Dezember 2026");
    assert_eq!(f.weekday_narrow(chrono::Weekday::Wed), "Mi");
    type_into(&host, "opened", "16.12.2026", cx);
    let date = field(&host, "opened", cx);
    cx.update(|window, cx| date.update(cx, |f, cx| f.open_picker(window, cx)));
    settle(cx);
    cx.simulate_keystrokes("home enter");
    settle(cx);
    assert_eq!(
        value(&host, "opened", cx),
        Some(Value::Date(NaiveDate::from_ymd_opt(2026, 12, 14))),
        "Home goes to Monday"
    );
    cx.update(|_, cx| set_locale(Locale::EN_US, cx));
    cx.update(|window, cx| date.update(cx, |f, cx| f.open_picker(window, cx)));
    settle(cx);
    cx.simulate_keystrokes("home enter");
    settle(cx);
    assert_eq!(
        value(&host, "opened", cx),
        Some(Value::Date(NaiveDate::from_ymd_opt(2026, 12, 13))),
        "Home goes to Sunday in the United States"
    );
}

#[test]
fn a_month_is_laid_out_from_the_locales_first_weekday() {
    use chrono::Weekday;
    let december = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
    let monday = month_weeks(december, Weekday::Mon);
    assert_eq!(monday.len(), 5);
    assert_eq!(monday[0][0], NaiveDate::from_ymd_opt(2026, 11, 30).unwrap());
    assert_eq!(monday[4][6], NaiveDate::from_ymd_opt(2027, 1, 3).unwrap());
    let sunday = month_weeks(december, Weekday::Sun);
    assert_eq!(sunday[0][0], NaiveDate::from_ymd_opt(2026, 11, 29).unwrap());
    assert_eq!(
        sunday.last().unwrap()[6],
        NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()
    );
    assert_eq!(week_days(Weekday::Sun)[0], Weekday::Sun);
    assert_eq!(week_days(Weekday::Mon)[6], Weekday::Sun);
}

#[test]
fn keys_move_the_calendars_day() {
    use chrono::Weekday;
    let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let wed = day(2026, 12, 16);
    let mon = Weekday::Mon;
    assert_eq!(moved(wed, "left", false, mon), Some(day(2026, 12, 15)));
    assert_eq!(moved(wed, "up", false, mon), Some(day(2026, 12, 9)));
    assert_eq!(moved(wed, "pageup", false, mon), Some(day(2026, 11, 16)));
    assert_eq!(moved(wed, "pagedown", true, mon), Some(day(2027, 12, 16)));
    assert_eq!(moved(wed, "home", false, mon), Some(day(2026, 12, 14)));
    assert_eq!(moved(wed, "end", false, mon), Some(day(2026, 12, 20)));
    assert_eq!(
        moved(wed, "end", false, Weekday::Sun),
        Some(day(2026, 12, 19))
    );
    // A month on from the 31st is the month's last day.
    assert_eq!(
        moved(day(2027, 1, 31), "pagedown", false, mon),
        Some(day(2027, 2, 28))
    );
    assert_eq!(moved(wed, "a", false, mon), None);
}

fn value_rows() -> Vec<Field> {
    vec![
        Field::money("rate", "Hourly rate", crate::format::Currency::EUR)
            .row()
            .value(Value::Money(Some(4_800))),
        Field::number("markup", "Markup")
            .unit("%")
            .row()
            .calculated(35.),
    ]
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn edit(host: &Entity<Host>, id: &str, cx: &mut VisualTestContext) {
    let field = field(host, id, cx);
    cx.update(|window, cx| field.update(cx, |f, cx| f.begin_edit(window, cx)));
    settle(cx);
    // The input takes focus in the frame after; a test puts it there itself.
    cx.update(|window, cx| field.update(cx, |f, cx| f.focus(window, cx)));
    settle(cx);
}

#[gpui::test]
fn a_calculated_value_shows_as_text_until_set_by_hand(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let saver = store.clone();
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_as_you_go(pricing(), save_one(&saver), w, cx)
    });
    let price = field(&host, "price", cx);
    assert!(
        price.read_with(cx, |f, _| f.shows_text()),
        "text, not an input"
    );
    assert!(cx.debug_bounds("field-calculated-price").is_some());
    assert!(cx.debug_bounds("field-value-price").is_some());

    // Editing is a step of its own; Esc goes back to the calculation untouched.
    edit(&host, "price", cx);
    assert!(price.read_with(cx, |f, _| f.is_editing() && !f.shows_text()));
    assert!(
        price.read_with(cx, |f, _| f.uses_calculated()),
        "not until typed over"
    );
    press(cx, "escape");
    assert!(price.read_with(cx, |f, _| !f.is_editing() && f.shows_text()));
    wait(cx, STORE_TAKES);
    assert!(store.saved.borrow().is_empty(), "nothing changed");

    // Typed over and kept with Enter: set by you, saved as such.
    edit(&host, "price", cx);
    type_into(&host, "price", "75", cx);
    press(cx, "enter");
    wait(cx, STORE_TAKES);
    assert!(price.read_with(cx, |f, _| f.is_overridden() && !f.is_editing()));
    assert!(cx.debug_bounds("field-set-by-you-price").is_some());
    assert!(cx.debug_bounds("field-calculated-price").is_none());
    let last = || store.saved.borrow().last().and_then(|e| e.first().cloned());
    assert_eq!(last(), Some(Entry::new("price", 75.)));

    // The reset brings the calculation back, as text.
    cx.update(|window, cx| price.update(cx, |f, cx| f.use_calculated(window, cx)));
    wait(cx, STORE_TAKES);
    assert!(price.read_with(cx, |f, _| f.shows_text()));
    assert_eq!(last(), Some(Entry::calculated("price", 70.8)));
}

#[gpui::test]
fn a_value_row_edits_in_place_enter_keeps_esc_puts_back(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let saver = store.clone();
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_as_you_go(value_rows(), save_one(&saver), w, cx)
    });
    let rate = field(&host, "rate", cx);
    assert!(rate.read_with(cx, |f, _| f.is_row() && f.shows_text()));
    assert!(cx.debug_bounds("value-row-rate").is_some());
    assert!(cx.debug_bounds("field-value-rate").is_some());
    // A calculated row shows its mark.
    assert!(cx.debug_bounds("field-calculated-markup").is_some());

    // Enter keeps the typed value, saves it, and shows it as text again.
    edit(&host, "rate", cx);
    assert!(rate.read_with(cx, |f, _| f.is_editing()));
    type_into(&host, "rate", "52", cx);
    press(cx, "enter");
    wait(cx, STORE_TAKES);
    assert!(rate.read_with(cx, |f, _| !f.is_editing() && f.shows_text()));
    assert_eq!(value(&host, "rate", cx), Some(Value::Money(Some(5_200))));
    assert_eq!(store.saved.borrow().len(), 1);

    // Esc puts back what the row held, and saves nothing.
    edit(&host, "rate", cx);
    type_into(&host, "rate", "99", cx);
    press(cx, "escape");
    wait(cx, STORE_TAKES);
    assert!(rate.read_with(cx, |f, _| !f.is_editing()));
    assert_eq!(value(&host, "rate", cx), Some(Value::Money(Some(5_200))));
    assert_eq!(store.saved.borrow().len(), 1);

    // A wrong value keeps the input, saying what would be right.
    edit(&host, "rate", cx);
    type_into(&host, "rate", "lots", cx);
    press(cx, "enter");
    assert!(rate.read_with(cx, |f, _| f.is_editing()));
    assert!(error(&host, "rate", cx).is_some());
}

/// The rows of a list of values share columns: the hints start at one line, the
/// values end at one, whatever the values' widths and whether a row has a reset;
/// editing a row and hovering one move nothing.
#[gpui::test]
fn a_value_lists_rows_share_their_columns(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let saver = store.clone();
    let (host, cx) = open(cx, move |w, cx| {
        let rows = vec![
            Field::money("rate", "Hourly rate", crate::format::Currency::EUR)
                .row()
                .value(Value::Money(Some(4_800))),
            Field::number("markup", "Markup")
                .unit("%")
                .row()
                .calculated(35.),
            // Set by hand over its calculation: its hint has a reset beside it.
            Field::money("price", "Table price", crate::format::Currency::EUR)
                .row()
                .calculated(Value::Money(Some(124_250)))
                .value(Value::Money(Some(242_100))),
        ];
        Form::save_as_you_go(rows, save_one(&saver), w, cx)
    });
    let price = field(&host, "price", cx);
    assert!(price.read_with(cx, |f, _| f.is_overridden()));
    let rate = cx.debug_bounds("field-value-rate").expect("rate").right();
    let (values, hints) = edges(cx);
    assert_eq!(values, [rate, rate], "values end at one line");
    assert_eq!(hints[0], hints[1], "hints start at one line");
    let rows = ["value-row-rate", "value-row-markup", "value-row-price"]
        .map(|name| cx.debug_bounds(name).expect(name).right());
    assert!(
        rate < rows[0],
        "the Edit button keeps its place after the value"
    );

    // Editing a row moves nothing in the others.
    edit(&host, "rate", cx);
    assert_eq!(edges(cx), (values, hints), "editing moves nothing");
}

/// The right edges of the calculated rows' values and the left edges of their hints.
fn edges(cx: &mut VisualTestContext) -> ([gpui::Pixels; 2], [gpui::Pixels; 2]) {
    let mut at = |name: &'static str| cx.debug_bounds(name).expect(name);
    (
        [
            at("field-value-markup").right(),
            at("field-value-price").right(),
        ],
        [
            at("field-calculated-markup").left(),
            at("field-set-by-you-price").left(),
        ],
    )
}

#[gpui::test]
fn typed_money_shows_in_its_form_once_entered(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(
            vec![Field::money("total", "Total", crate::format::Currency::EUR)],
            save_all(&store),
            w,
            cx,
        )
    });
    type_into(&host, "total", "1450", cx);
    press(cx, "enter");
    let total = field(&host, "total", cx);
    let text = cx.update(|_, cx| total.read(cx).editor_text(cx));
    assert_eq!(text.as_deref(), Some("1450.00"));
    leave(&host, cx);
    let text = cx.update(|_, cx| total.read(cx).editor_text(cx));
    assert_eq!(text.as_deref(), Some("1,450.00"));
}

#[gpui::test]
fn a_form_takes_its_saved_values_after_it_is_built(cx: &mut TestAppContext) {
    let store = Rc::new(Store::default());
    let (host, cx) = open(cx, move |w, cx| {
        Form::save_together(
            vec![
                Field::text("name", "Name"),
                Field::number("hours", "Hours per job"),
                Field::number("price", "Price").decimals(2).calculated(0.),
            ],
            save_all(&store),
            w,
            cx,
        )
    });
    // The user typed before the data came.
    type_into(&host, "hours", "8", cx);
    leave(&host, cx);
    let form = form(&host, cx);
    cx.update(|window, cx| {
        form.update(cx, |f, cx| {
            f.set_saved(
                [
                    Entry::new("name", "Linden Joinery"),
                    Entry::new("hours", 6.),
                    Entry::calculated("price", 70.8),
                    Entry::new("nothing", "ignored"),
                ],
                window,
                cx,
            );
        });
    });
    settle(cx);
    assert_eq!(
        value(&host, "name", cx),
        Some(Value::Text("Linden Joinery".into()))
    );
    assert_eq!(
        value(&host, "hours", cx),
        Some(Value::Number(Some(8.))),
        "kept"
    );
    let price = field(&host, "price", cx);
    assert!(price.read_with(cx, |f, _| f.uses_calculated()));
    assert_eq!(value(&host, "price", cx), Some(Value::Number(Some(70.8))));
    // Only the field the user changed counts as a change.
    assert_eq!(cx.update(|_, cx| form.read(cx).changes(cx)), 1);
}
