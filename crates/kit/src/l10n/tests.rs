//! Catalogues: completeness, fallback, overrides, plurals, numbers, the locale.

use chrono::Weekday;

use super::*;
use crate::gpui::{self, TestAppContext};
use crate::t;

crate::catalogue! {
    /// An app's catalogue: its own messages, one of the kit's overridden.
    App {
        "en" => "\
greeting = Hello, { $name }
items = { $count ->
    [one] One item
   *[other] { $count } items
}
total = { $amount } in all
kit-form-save = Store
",
        "de" => "\
greeting = Hallo, { $name }
items = { $count ->
    [one] Ein Eintrag
   *[other] { $count } Einträge
}
total = { $amount } insgesamt
kit-form-save = Ablegen
",
        "fr" => "\
greeting = Bonjour, { $name }
items = { $count ->
    [one] Un article
   *[other] { $count } articles
}
total = { $amount } au total
kit-form-save = Enregistrer
",
    }
}

crate::catalogue! {
    /// A catalogue with mistakes in its second language.
    Broken {
        "en" => "a = A\nb = { $n } things\n",
        "de" => "b = { $m } Dinge\nc = C\n",
    }
}

fn de() -> Texts {
    Texts::new(Locale::DE)
}

fn en() -> Texts {
    Texts::new(Locale::EN)
}

#[test]
fn the_kits_catalogue_is_complete() {
    let problems = Catalogue::of::<Kit>().problems();
    assert!(problems.is_empty(), "{problems:#?}");
    let problems = Catalogue::of::<App>().problems();
    assert!(problems.is_empty(), "{problems:#?}");
    let problems = Catalogue::of::<Gallery>().problems();
    assert!(problems.is_empty(), "{problems:#?}");
}

crate::catalogue! {
    /// The gallery example's own words, checked here: examples have no test run.
    Gallery {
        "en" => include_str!("../../examples/gallery/locales/en.ftl"),
        "de" => include_str!("../../examples/gallery/locales/de.ftl"),
    }
}

#[test]
fn a_missing_message_or_other_arguments_are_problems() {
    let problems = Catalogue::of::<Broken>().problems();
    assert!(
        problems.iter().any(|p| p.contains("`a` is missing")),
        "{problems:#?}"
    );
    assert!(
        problems.iter().any(|p| p.contains("`b` takes")),
        "{problems:#?}"
    );
    assert!(
        problems.iter().any(|p| p.contains("`c` is not in en")),
        "{problems:#?}"
    );
}

#[test]
fn every_kit_message_is_read_rightly_while_compiling() {
    // The compile-time reading agrees with Fluent's parser on every kit message (the
    // completeness check compares them); here, a few by hand.
    let source = <Kit as Messages>::FIRST;
    assert!(check::has_message(source, "kit-age-minutes"));
    assert_eq!(check::variable_count(source, "kit-age-minutes"), 1);
    assert_eq!(check::variable_count(source, "kit-table-sorted-key"), 5);
    assert!(check::uses(source, "kit-table-sorted-key", "other"));
    assert!(!check::has_message(source, "kit-no-such-message"));
}

#[test]
fn the_locale_falls_back_along_its_chain() {
    let at = Locale::from_tag("de-AT").unwrap();
    assert_eq!(
        at.chain().map(|l| l.to_string()).collect::<Vec<_>>(),
        ["de-AT", "de", "en"]
    );
    assert_eq!(Locale::EN_GB.chain().count(), 2);
    // Austrian German finds German; French, which the kit lacks, finds English.
    assert_eq!(kt!(Texts::new(at), "kit-form-save"), "Speichern");
    let fr = Locale::from_tag("fr-CA").unwrap();
    assert_eq!(kt!(Texts::new(fr), "kit-form-save"), "Save");
}

#[test]
fn plurals_follow_the_language() {
    assert_eq!(kt!(en(), "kit-age-minutes", count = 1), "1 minute ago");
    assert_eq!(kt!(en(), "kit-age-minutes", count = 2), "2 minutes ago");
    assert_eq!(kt!(de(), "kit-age-minutes", count = 1), "vor 1 Minute");
    assert_eq!(kt!(de(), "kit-age-minutes", count = 5), "vor 5 Minuten");
    assert_eq!(kt!(en(), "kit-form-changes", count = 0), "0 changes");
    assert_eq!(kt!(de(), "kit-form-changes", count = 1), "1 Änderung");
}

#[test]
fn numbers_in_messages_are_written_by_locale() {
    let big = 3_880_120;
    assert_eq!(
        kt!(en(), "kit-form-changes", count = big),
        "3,880,120 changes"
    );
    assert_eq!(
        kt!(de(), "kit-form-changes", count = big),
        "3.880.120 Änderungen"
    );
}

#[test]
fn messages_have_no_isolation_marks() {
    let text = kt!(en(), "kit-dashboard-removed", title = "Revenue");
    assert_eq!(text, "Revenue removed");
}

#[gpui::test]
fn an_app_catalogue_overrides_the_kit_and_adds_its_own(cx: &mut TestAppContext) {
    cx.update(|cx| {
        set_locale(Locale::EN, cx);
        assert_eq!(
            kt!(cx, "kit-form-save"),
            "Save",
            "the kit's own until registered"
        );
        register::<App>(cx);
        register::<App>(cx);
        assert_eq!(kt!(cx, "kit-form-save"), "Store");
        assert_eq!(t!(cx, App, "greeting", name = "Ana"), "Hello, Ana");
        assert_eq!(t!(cx, App, "items", count = 1), "One item");
        set_locale(Locale::DE, cx);
        assert_eq!(kt!(cx, "kit-form-save"), "Ablegen");
        assert_eq!(t!(cx, App, "items", count = 3), "3 Einträge");
        // A kit message the app does not override stays the kit's.
        assert_eq!(kt!(cx, "kit-form-discard"), "Verwerfen");
    });
}

#[gpui::test]
fn an_app_may_offer_a_language_the_kit_lacks(cx: &mut TestAppContext) {
    cx.update(|cx| {
        register::<App>(cx);
        let fr = Locale::from_tag("fr").unwrap();
        set_locale(fr, cx);
        assert_eq!(t!(cx, App, "greeting", name = "Ana"), "Bonjour, Ana");
        assert_eq!(
            kt!(cx, "kit-form-save"),
            "Enregistrer",
            "overridden in French"
        );
        assert_eq!(kt!(cx, "kit-form-discard"), "Discard", "the kit falls back");
        assert_eq!(
            t!(cx, App, "total", amount = 1234.5),
            "1,234.5 au total",
            "numbers written the English way"
        );
        assert!(languages(cx).contains(&fr));
        assert_eq!(language_name(Locale::DE, cx), "Deutsch");
        assert_eq!(language_name(fr, cx), "fr", "no name in any catalogue");
    });
}

#[gpui::test]
fn views_hear_the_locale_change(cx: &mut TestAppContext) {
    let heard = std::rc::Rc::new(std::cell::Cell::new(0));
    cx.update(|cx| {
        let count = heard.clone();
        observe_app(cx, move |_| count.set(count.get() + 1)).detach();
        set_locale(Locale::DE, cx);
    });
    cx.update(|cx| set_locale(Locale::EN, cx));
    cx.run_until_parked();
    assert_eq!(heard.get(), 2);
}

#[test]
fn the_week_starts_where_the_region_starts_it() {
    assert_eq!(Locale::DE.first_weekday(), Weekday::Mon);
    assert_eq!(Locale::EN.first_weekday(), Weekday::Mon);
    assert_eq!(Locale::EN_GB.first_weekday(), Weekday::Mon);
    assert_eq!(Locale::EN_US.first_weekday(), Weekday::Sun);
    assert_eq!(
        Locale::from_tag("ar-EG").unwrap().first_weekday(),
        Weekday::Sat
    );
}

#[test]
fn month_and_weekday_names_come_from_the_catalogue() {
    use crate::format::Format;
    let de = Format::new(Locale::DE);
    assert_eq!(de.month_name(3), "März");
    assert_eq!(de.month_short(9), "Sept.");
    assert_eq!(de.weekday_name(Weekday::Sun), "Sonntag");
    let en = Format::new(Locale::EN);
    assert_eq!(en.month_heading(2026, 12).text, "December 2026");
    assert_eq!(en.weekday_narrow(Weekday::Thu), "Th");
}
