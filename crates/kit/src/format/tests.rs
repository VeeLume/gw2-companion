use std::borrow::Cow;
use std::time::Duration;

use chrono::{DateTime, FixedOffset, TimeDelta, TimeZone, Utc};

use super::*;
use crate::gpui::{self, TestAppContext};

/// Wednesday 16 December 2026, 15:00 UTC.
fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 15, 0, 0).unwrap()
}

fn en() -> Format {
    Format::new(Locale::EN).at(now())
}

fn de() -> Format {
    Format::new(Locale::DE).at(now())
}

fn both() -> [Format; 2] {
    [en(), de()]
}

/// The text with no-break spaces written as `_`, so expectations read plainly.
fn t(formatted: Formatted) -> String {
    formatted.text.replace(NBSP, "_")
}

/// The unit words of a formatted value.
fn units(formatted: &Formatted) -> Vec<&str> {
    formatted
        .units
        .iter()
        .map(|r| &formatted.text[r.clone()])
        .collect()
}

const M: char = MINUS;

#[test]
fn counts_are_grouped() {
    assert_eq!(t(en().count(3_880_120)), "3,880,120");
    assert_eq!(t(de().count(3_880_120)), "3.880.120");
    assert_eq!(t(en().count(0)), "0");
    assert_eq!(t(en().count(999)), "999");
    assert_eq!(t(en().count(1000)), "1,000");
    assert_eq!(t(de().count(1000)), "1.000");
    assert_eq!(t(en().count(-1234)), format!("{M}1,234"));
    assert_eq!(t(de().count(-1234)), format!("{M}1.234"));
    assert_eq!(t(en().count(u64::MAX)), "18,446,744,073,709,551,615");
    assert_eq!(
        t(en().count(i64::MIN)),
        format!("{M}9,223,372,036,854,775,808")
    );
    assert_eq!(t(en().count(7usize)), "7");
    assert_eq!(en().count(5).tone, Tone::Normal);
}

#[test]
fn decimals_keep_their_places() {
    assert_eq!(t(en().decimal(1.2, 2)), "1.20");
    assert_eq!(t(de().decimal(1.2, 2)), "1,20");
    assert_eq!(t(en().decimal(1234.5, 1)), "1,234.5");
    assert_eq!(t(de().decimal(1234.5, 1)), "1.234,5");
    assert_eq!(t(en().decimal(3.0, 0)), "3");
    assert_eq!(t(en().decimal(0.0, 3)), "0.000");
}

#[test]
fn decimals_round_half_away_from_zero_on_the_written_digits() {
    assert_eq!(t(en().decimal(1.005, 2)), "1.01");
    assert_eq!(t(en().decimal(2.675, 2)), "2.68");
    assert_eq!(t(en().decimal(0.125, 2)), "0.13");
    assert_eq!(t(en().decimal(1.0049, 2)), "1.00");
    assert_eq!(t(en().decimal(9.995, 2)), "10.00");
    assert_eq!(t(en().decimal(999.95, 1)), "1,000.0");
    assert_eq!(t(en().decimal(-2.5, 0)), format!("{M}3"));
    assert_eq!(t(en().decimal(2.5, 0)), "3");
    assert_eq!(t(en().decimal(0.5, 0)), "1");
    assert_eq!(t(en().decimal(0.4, 0)), "0");
}

#[test]
fn negative_zero_has_no_minus() {
    assert_eq!(t(en().decimal(-0.004, 2)), "0.00");
    assert_eq!(t(en().decimal(-0.0, 1)), "0.0");
    assert_eq!(t(en().percent(-0.00001, 0)), "0%");
    assert_eq!(t(en().amount(-0.01, 1, "SCU")), "0.0_SCU");
}

#[test]
fn decimals_of_large_and_tiny_values() {
    assert_eq!(t(en().decimal(1e21, 0)), "1,000,000,000,000,000,000,000");
    assert_eq!(t(en().decimal(1e-7, 2)), "0.00");
    assert_eq!(t(en().decimal(1e-7, 7)), "0.0000001");
    assert_eq!(
        t(de().decimal(-12_345_678.9, 2)),
        format!("{M}12.345.678,90")
    );
}

#[test]
fn not_a_number_is_unknown() {
    for f in both() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for formatted in [
                f.decimal(value, 2),
                f.percent(value, 0),
                f.change(value, 0, Better::Up),
                f.points(value, 0, Better::Up),
                f.amount(value, 1, "SCU"),
            ] {
                assert_eq!(formatted, f.missing(&Missing::Unknown));
            }
        }
    }
}

#[test]
fn percentages() {
    assert_eq!(t(en().percent(0.84, 0)), "84%");
    assert_eq!(t(de().percent(0.84, 0)), "84_%");
    assert_eq!(t(en().percent(0.145, 0)), "15%");
    assert_eq!(t(en().percent(0.29, 0)), "29%");
    assert_eq!(t(en().percent(0.8456, 1)), "84.6%");
    assert_eq!(t(de().percent(0.8456, 1)), "84,6_%");
    assert_eq!(t(en().percent(1.0, 0)), "100%");
    assert_eq!(t(en().percent(12.5, 0)), "1,250%");
    assert_eq!(t(en().percent(0.0, 0)), "0%");
    assert_eq!(t(en().percent(-0.2, 0)), format!("{M}20%"));
    assert_eq!(t(en().percent(0.001, 1)), "0.1%");
    assert_eq!(units(&de().percent(0.84, 0)), ["%"]);
}

#[test]
fn changes_are_signed_with_a_true_minus_and_toned() {
    let up = en().change(0.27, 0, Better::Up);
    assert_eq!(t(up.clone()), "+27%");
    assert_eq!(up.tone, Tone::Good);
    let down = en().change(-0.15, 0, Better::Up);
    assert_eq!(t(down.clone()), format!("{M}15%"));
    assert_eq!(down.tone, Tone::Bad);
    assert_eq!(t(de().change(0.27, 0, Better::Up)), "+27_%");
    assert_eq!(t(de().change(-0.15, 0, Better::Up)), format!("{M}15_%"));
    // A cost going down is good.
    assert_eq!(en().change(-0.15, 0, Better::Down).tone, Tone::Good);
    assert_eq!(en().change(0.15, 0, Better::Down).tone, Tone::Bad);
    assert_eq!(en().change(0.15, 0, Better::Neither).tone, Tone::Normal);
    // Zero, also after rounding, has no sign and no tone.
    let flat = en().change(0.004, 0, Better::Up);
    assert_eq!(t(flat.clone()), "0%");
    assert_eq!(flat.tone, Tone::Normal);
    let flat = en().change(-0.004, 0, Better::Up);
    assert_eq!(t(flat.clone()), "0%");
    assert_eq!(flat.tone, Tone::Normal);
    assert_eq!(t(en().change(0.125, 1, Better::Up)), "+12.5%");
    assert_eq!(t(de().change(-0.125, 1, Better::Up)), format!("{M}12,5_%"));
    assert!(!t(en().change(-0.5, 0, Better::Up)).contains('-'));
}

#[test]
fn percentage_points() {
    let p = en().points(3.0, 0, Better::Up);
    assert_eq!(t(p.clone()), "+3_pp");
    assert_eq!(p.tone, Tone::Good);
    assert_eq!(units(&p), ["pp"]);
    assert_eq!(t(de().points(3.0, 0, Better::Up)), "+3_Pp.");
    assert_eq!(t(de().points(-2.5, 1, Better::Up)), format!("{M}2,5_Pp."));
    assert_eq!(t(en().points(0.0, 1, Better::Up)), "0.0_pp");
    assert_eq!(de().points(-2.5, 1, Better::Down).tone, Tone::Good);
}

#[test]
fn money_from_minor_units() {
    let eur = Currency::EUR;
    assert_eq!(t(en().money(123_456, &eur)), "\u{20ac}1,234.56");
    assert_eq!(t(de().money(123_456, &eur)), "1.234,56_\u{20ac}");
    assert_eq!(t(en().money(5, &eur)), "\u{20ac}0.05");
    assert_eq!(t(de().money(0, &eur)), "0,00_\u{20ac}");
    assert_eq!(
        t(en().money(-123_456, &eur)),
        format!("{M}\u{20ac}1,234.56")
    );
    assert_eq!(
        t(de().money(-123_456, &eur)),
        format!("{M}1.234,56_\u{20ac}")
    );
    assert_eq!(t(en().money(1999, &Currency::USD)), "$19.99");
    assert_eq!(t(de().money(1999, &Currency::USD)), "19,99_$");
    assert_eq!(t(en().money(1500, &Currency::JPY)), "\u{a5}1,500");
    assert_eq!(t(de().money(1500, &Currency::JPY)), "1.500_\u{a5}");
    assert_eq!(
        t(en().money(i64::MIN, &eur)),
        format!("{M}\u{20ac}92,233,720,368,547,758.08")
    );
    let chf = Currency::from_code("chf");
    assert_eq!(chf.symbol, "CHF");
    assert_eq!(t(en().money(123_456, &chf)), "CHF_1,234.56");
    assert_eq!(t(de().money(123_456, &chf)), "1.234,56_CHF");
    assert_eq!(Currency::from_code("EUR"), Currency::EUR);
    assert_eq!(units(&en().money(100, &chf)), ["CHF"]);
    assert_eq!(units(&de().money(100, &eur)), ["\u{20ac}"]);
}

const COIN: [Unit<'static>; 3] = [
    Unit::new(10_000, "g"),
    Unit::new(100, "s"),
    Unit::new(1, "c"),
];

#[test]
fn compound_units_largest_first_zero_parts_dropped() {
    assert_eq!(t(en().compound(1_234_567, &COIN)), "123_g 45_s 67_c");
    assert_eq!(t(en().compound(1_000_067, &COIN)), "100_g 67_c");
    assert_eq!(t(en().compound(10_000, &COIN)), "1_g");
    assert_eq!(t(en().compound(45, &COIN)), "45_c");
    assert_eq!(t(en().compound(0, &COIN)), "0_c");
    assert_eq!(
        t(en().compound(-1_234_567, &COIN)),
        format!("{M}123_g 45_s 67_c")
    );
    assert_eq!(t(en().compound(12_345_670_000, &COIN)), "1,234,567_g");
    assert_eq!(t(de().compound(12_345_670_000, &COIN)), "1.234.567_g");
    let german = [
        Unit::new(10_000, "g"),
        Unit::new(100, "s"),
        Unit::new(1, "k"),
    ];
    assert_eq!(t(de().compound(1_234_567, &german)), "123_g 45_s 67_k");
    assert_eq!(units(&en().compound(1_234_567, &COIN)), ["g", "s", "c"]);
    // No units: the plain count.
    assert_eq!(t(en().compound(1234, &[])), "1,234");
}

#[test]
fn compound_parts_for_icons() {
    let parts = en().compound_parts(-1_000_067, &COIN);
    assert!(parts.negative);
    assert_eq!(
        parts.parts,
        [
            CompoundPart {
                unit: 0,
                amount: 100,
                text: "100".into()
            },
            CompoundPart {
                unit: 2,
                amount: 67,
                text: "67".into()
            },
        ]
    );
    let zero = en().compound_parts(0, &COIN);
    assert!(!zero.negative);
    assert_eq!(zero.parts.len(), 1);
    assert_eq!((zero.parts[0].unit, zero.parts[0].amount), (2, 0));
    // A remainder below the smallest unit is dropped.
    let hours = [Unit::new(3600, "h"), Unit::new(60, "min")];
    assert_eq!(t(en().compound(3661, &hours)), "1_h 1_min");
    assert_eq!(t(en().compound(-59, &hours)), "0_min");
    let big = en().compound_parts(i64::MIN, &COIN);
    assert_eq!(big.parts[0].text, "922,337,203,685,477");
}

#[test]
fn amounts_with_the_apps_unit() {
    assert_eq!(t(en().amount(12.5, 1, "SCU")), "12.5_SCU");
    assert_eq!(t(de().amount(12.5, 1, "SCU")), "12,5_SCU");
    assert_eq!(t(en().amount(3.0, 0, "pcs")), "3_pcs");
    assert_eq!(t(de().amount(3.0, 0, "Stk.")), "3_Stk.");
    assert_eq!(t(en().amount(-1500.25, 2, "kg")), format!("{M}1,500.25_kg"));
    assert_eq!(units(&en().amount(3.0, 0, "pcs")), ["pcs"]);
}

#[test]
fn durations_in_their_two_largest_units() {
    let secs = Duration::from_secs;
    assert_eq!(t(en().duration(secs(2 * 3600 + 15 * 60 + 7))), "2_h 15_min");
    assert_eq!(
        t(de().duration(secs(2 * 3600 + 15 * 60 + 7))),
        "2_Std. 15_Min."
    );
    assert_eq!(
        t(en().duration(secs(3 * 86_400 + 4 * 3600 + 59))),
        "3_d 4_h"
    );
    assert_eq!(
        t(de().duration(secs(3 * 86_400 + 4 * 3600))),
        "3_Tg. 4_Std."
    );
    assert_eq!(t(en().duration(secs(45))), "45_s");
    assert_eq!(t(de().duration(secs(45))), "45_Sek.");
    assert_eq!(t(en().duration(secs(90))), "1_min 30_s");
    // The second unit is dropped when it is zero, not replaced by the third.
    assert_eq!(t(en().duration(secs(2 * 3600 + 30))), "2_h");
    assert_eq!(t(en().duration(secs(86_400 + 59 * 60))), "1_d");
    assert_eq!(t(en().duration(secs(0))), "0_s");
    assert_eq!(t(en().duration(Duration::from_millis(999))), "0_s");
    assert_eq!(t(en().duration(secs(1500 * 86_400))), "1,500_d");
    assert_eq!(units(&en().duration(secs(8100))), ["h", "min"]);
}

#[test]
fn clocks_for_timers() {
    let secs = Duration::from_secs;
    for f in both() {
        assert_eq!(t(f.clock(secs(2 * 3600 + 15 * 60 + 7))), "02:15:07");
        assert_eq!(t(f.clock(secs(0))), "00:00:00");
        assert_eq!(t(f.clock(secs(26 * 3600))), "26:00:00");
        assert_eq!(t(f.clock(secs(123 * 3600 + 59))), "123:00:59");
    }
}

#[test]
fn elapsed_time_as_a_stopwatch() {
    let secs = Duration::from_secs;
    for f in both() {
        assert_eq!(t(f.elapsed(secs(0))), "0:00");
        assert_eq!(t(f.elapsed(secs(7))), "0:07");
        assert_eq!(t(f.elapsed(secs(12 * 60 + 34))), "12:34");
        assert_eq!(t(f.elapsed(secs(3599))), "59:59");
        assert_eq!(t(f.elapsed(secs(3600 + 2 * 60 + 3))), "1:02:03");
        assert_eq!(t(f.elapsed(secs(26 * 3600))), "26:00:00");
    }
}

#[test]
fn times_and_dates() {
    let at = Utc.with_ymd_and_hms(2026, 12, 16, 14, 20, 5).unwrap();
    assert_eq!(t(en().time(&at)), "14:20");
    assert_eq!(t(de().time(&at)), "14:20");
    assert_eq!(
        t(en().time(&Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 0).unwrap())),
        "03:04"
    );
    // The current year is dropped.
    assert_eq!(t(en().date(&at)), "16 Dec");
    assert_eq!(t(de().date(&at)), "16.12.");
    let last_year = Utc.with_ymd_and_hms(2025, 1, 6, 9, 0, 0).unwrap();
    assert_eq!(t(en().date(&last_year)), "6 Jan 2025");
    assert_eq!(t(de().date(&last_year)), "06.01.2025");
    assert_eq!(t(en().weekday_date(&at)), "Wed 16 Dec");
    assert_eq!(t(de().weekday_date(&at)), "Mi., 16.12.");
    assert_eq!(t(en().weekday_date(&last_year)), "Mon 6 Jan 2025");
    assert_eq!(t(de().weekday_date(&last_year)), "Mo., 06.01.2025");
    assert_eq!(t(en().date_time(&at)), "16 Dec 2026 at 14:20");
    assert_eq!(t(de().date_time(&at)), "16.12.2026 um 14:20");
    // A form's date keeps its year, this year's too.
    let day = at.date_naive();
    assert_eq!(t(en().full_date(day)), "16 Dec 2026");
    assert_eq!(t(de().full_date(day)), "16.12.2026");
}

#[test]
fn every_month_and_weekday_has_its_word() {
    let mut seen = Vec::new();
    for month in 1..=12 {
        let at = Utc.with_ymd_and_hms(2025, month, 1, 12, 0, 0).unwrap();
        seen.push(t(en().date(&at)));
    }
    assert_eq!(seen[8], "1 Sep 2025");
    seen.dedup();
    assert_eq!(seen.len(), 12);
    let week: Vec<String> = (15..22)
        .map(|day| t(de().weekday_date(&Utc.with_ymd_and_hms(2025, 12, day, 12, 0, 0).unwrap())))
        .collect();
    assert_eq!(week[0], "Mo., 15.12.2025");
    assert_eq!(week[6], "So., 21.12.2025");
}

#[test]
fn months_for_an_axis_and_its_tooltip() {
    let march = Utc.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap();
    assert_eq!(t(en().month(&now())), "Dec");
    assert_eq!(t(de().month(&now())), "Dez.");
    assert_eq!(t(de().month(&march)), "März");
    assert_eq!(t(en().month_year(&march)), "Mar 2026");
    assert_eq!(t(de().month_year(&now())), "Dez. 2026");
}

#[test]
fn dates_are_in_the_values_time_zone() {
    // 23:30 UTC on 31 Dec 2025 is already 2026 in Berlin.
    let utc = Utc.with_ymd_and_hms(2025, 12, 31, 23, 30, 0).unwrap();
    let berlin = utc.with_timezone(&FixedOffset::east_opt(3600).unwrap());
    assert_eq!(t(en().date(&utc)), "31 Dec 2025");
    assert_eq!(t(en().date(&berlin)), "1 Jan");
    assert_eq!(t(de().time(&berlin)), "00:30");
}

fn ago(delta: TimeDelta) -> DateTime<Utc> {
    now() - delta
}

#[test]
fn ages_while_recent() {
    let cases = [
        (TimeDelta::zero(), "Just now", "Gerade eben"),
        (TimeDelta::seconds(59), "Just now", "Gerade eben"),
        (TimeDelta::seconds(60), "1 minute ago", "vor 1 Minute"),
        (TimeDelta::seconds(150), "2 minutes ago", "vor 2 Minuten"),
        (TimeDelta::minutes(59), "59 minutes ago", "vor 59 Minuten"),
        (TimeDelta::minutes(60), "1 hour ago", "vor 1 Stunde"),
        (TimeDelta::minutes(200), "3 hours ago", "vor 3 Stunden"),
        // 15:00:01 yesterday is still within a day.
        (
            TimeDelta::hours(24) - TimeDelta::seconds(1),
            "23 hours ago",
            "vor 23 Stunden",
        ),
        (TimeDelta::hours(24), "Yesterday", "Gestern"),
        (TimeDelta::hours(38), "Yesterday", "Gestern"),
        // 00:00 on the 14th: two days back.
        (TimeDelta::hours(63), "14 Dec", "14.12."),
        (TimeDelta::days(400), "11 Nov 2025", "11.11.2025"),
    ];
    for (delta, english, german) in cases {
        let at = ago(delta);
        assert_eq!(en().age(&at).text.text, english, "{delta}");
        assert_eq!(de().age(&at).text.text, german, "{delta}");
    }
    // Clock skew: a time in the future is just now.
    assert_eq!(
        en().age(&(now() + TimeDelta::minutes(5))).text.text,
        "Just now"
    );
}

#[test]
fn ages_carry_the_exact_time_and_when_they_change() {
    let at = Utc.with_ymd_and_hms(2026, 12, 16, 14, 57, 30).unwrap();
    let age = en().age(&at);
    assert_eq!(age.text.text, "2 minutes ago");
    assert_eq!(age.text.full.as_deref(), Some("16 Dec 2026 at 14:57"));
    assert_eq!(age.text.tone, Tone::Normal);
    // 3 minutes after `at`, it reads 3 minutes ago.
    assert_eq!(age.changes_at, Some(at + TimeDelta::minutes(3)));
    assert_eq!(age.changes_in(now()), Some(Duration::from_secs(30)));
    assert_eq!(
        age.changes_in(now() + TimeDelta::hours(1)),
        Some(Duration::ZERO)
    );

    let just = en().age(&(now() - TimeDelta::seconds(10)));
    assert_eq!(just.changes_in(now()), Some(Duration::from_secs(50)));

    let hours = en().age(&(now() - TimeDelta::minutes(200)));
    assert_eq!(hours.changes_in(now()), Some(Duration::from_secs(40 * 60)));

    // Yesterday until the day after next begins: 00:00 on the 17th.
    let yesterday = en().age(&Utc.with_ymd_and_hms(2026, 12, 15, 2, 0, 0).unwrap());
    assert_eq!(yesterday.text.text, "Yesterday");
    assert_eq!(
        yesterday.changes_at,
        Some(Utc.with_ymd_and_hms(2026, 12, 17, 0, 0, 0).unwrap())
    );

    // A date of this year changes when the year ends; an older one never.
    let date = en().age(&Utc.with_ymd_and_hms(2026, 3, 1, 8, 0, 0).unwrap());
    assert_eq!(date.text.text, "1 Mar");
    assert_eq!(
        date.changes_at,
        Some(Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap())
    );
    let old = de().age(&Utc.with_ymd_and_hms(2024, 3, 1, 8, 0, 0).unwrap());
    assert_eq!(old.text.text, "01.03.2024");
    assert_eq!(old.text.full.as_deref(), Some("01.03.2024 um 08:00"));
    assert_eq!(old.changes_at, None);
}

#[test]
fn yesterday_is_a_calendar_day_of_the_values_zone() {
    // Now is 16 Dec 15:00 UTC, which is 17 Dec 01:00 at +10:00.
    let plus10 = FixedOffset::east_opt(10 * 3600).unwrap();
    // 30 hours earlier is 15 Dec 19:00 there: two days back.
    let at = (now() - TimeDelta::hours(30)).with_timezone(&plus10);
    assert_eq!(en().age(&at).text.text, "15 Dec");
    // 25 hours earlier is 16 Dec 00:00 there: yesterday, until 18 Dec begins there.
    let at = (now() - TimeDelta::hours(25)).with_timezone(&plus10);
    let age = en().age(&at);
    assert_eq!(age.text.text, "Yesterday");
    assert_eq!(
        age.changes_at,
        Some(
            plus10
                .with_ymd_and_hms(2026, 12, 18, 0, 0, 0)
                .unwrap()
                .with_timezone(&Utc)
        )
    );
}

#[test]
fn ranges_in_words() {
    assert_eq!(t(en().range(12, 18)), "12 to 18");
    assert_eq!(t(de().range(12, 18)), "12 bis 18");
    assert_eq!(t(en().range(1200, 1800)), "1,200 to 1,800");
    assert_eq!(t(en().range(-5, 3)), format!("{M}5 to 3"));
    assert_eq!(t(en().range(7, 7)), "7");
    let hours = en().range_of(
        &en().duration(Duration::from_secs(7200)),
        &en().duration(Duration::from_secs(10800)),
    );
    assert_eq!(t(hours.clone()), "2_h to 3_h");
    assert_eq!(units(&hours), ["h", "h"]);
    let money = de().range_of(
        &de().money(100, &Currency::EUR),
        &de().money(250, &Currency::EUR),
    );
    assert_eq!(t(money.clone()), "1,00_\u{20ac} bis 2,50_\u{20ac}");
    assert_eq!(units(&money), ["\u{20ac}", "\u{20ac}"]);
}

#[test]
fn compact_only_on_request_with_the_full_value() {
    let c = en().compact(12_400);
    assert_eq!(t(c.clone()), "12.4k");
    assert_eq!(c.full.as_deref(), Some("12,400"));
    assert_eq!(units(&c), ["k"]);
    let c = de().compact(12_400);
    assert_eq!(t(c.clone()), "12,4_Tsd.");
    assert_eq!(c.full.as_deref(), Some("12.400"));
    assert_eq!(t(en().compact(999)), "999");
    assert_eq!(en().compact(999).full, None);
    assert_eq!(t(en().compact(1000)), "1k");
    assert_eq!(t(en().compact(1050)), "1.1k");
    assert_eq!(t(en().compact(12_449)), "12.4k");
    assert_eq!(t(en().compact(12_450)), "12.5k");
    assert_eq!(t(en().compact(99_960)), "100k");
    assert_eq!(t(en().compact(123_456)), "123k");
    assert_eq!(t(en().compact(999_499)), "999k");
    assert_eq!(t(en().compact(999_500)), "1M");
    assert_eq!(t(en().compact(3_200_000)), "3.2M");
    assert_eq!(t(de().compact(3_200_000)), "3,2_Mio.");
    assert_eq!(t(de().compact(1_500_000_000)), "1,5_Mrd.");
    assert_eq!(t(en().compact(1_500_000_000)), "1.5B");
    assert_eq!(t(de().compact(2_000_000_000_000u64)), "2_Bio.");
    assert_eq!(t(en().compact(u64::MAX)), "18,446,744T");
    assert_eq!(t(en().compact(-12_400)), format!("{M}12.4k"));
    assert_eq!(
        en().compact(-12_400).full.as_deref(),
        Some(format!("{M}12,400").as_str())
    );
}

#[test]
fn plural_nouns() {
    assert_eq!(t(en().plural(1, "currency", "currencies")), "1 currency");
    assert_eq!(
        t(en().plural(24, "currency", "currencies")),
        "24 currencies"
    );
    assert_eq!(t(en().plural(0, "currency", "currencies")), "No currencies");
    assert_eq!(t(en().plural(1200, "item", "items")), "1,200 items");
    assert_eq!(
        t(de().plural(1, "W\u{e4}hrung", "W\u{e4}hrungen")),
        "1 W\u{e4}hrung"
    );
    assert_eq!(
        t(de().plural(24, "W\u{e4}hrung", "W\u{e4}hrungen")),
        "24 W\u{e4}hrungen"
    );
    assert_eq!(
        t(de().plural(0, "W\u{e4}hrung", "W\u{e4}hrungen")),
        "Keine W\u{e4}hrungen"
    );
    assert_eq!(t(de().plural(1200, "Stück", "Stück")), "1.200 Stück");
    assert_eq!(t(en().plural(-3, "day", "days")), format!("{M}3 days"));
}

#[test]
fn sentence_lists() {
    let items = ["Gold", "karma", "laurels"];
    assert_eq!(t(en().list(&items[..1])), "Gold");
    assert_eq!(t(en().list(&items[..2])), "Gold and karma");
    assert_eq!(t(en().list(&items)), "Gold, karma and laurels");
    let german = ["Gold", "Karma", "Lorbeeren"];
    assert_eq!(t(de().list(&german)), "Gold, Karma und Lorbeeren");
    assert_eq!(t(de().list(&german[..2])), "Gold und Karma");
    let many: Vec<String> = std::iter::once("Gold".to_owned())
        .chain(std::iter::once("karma".to_owned()))
        .chain((0..22).map(|i| format!("item {i}")))
        .collect();
    assert_eq!(t(en().list(&many)), "Gold, karma and 22 more");
    assert_eq!(t(de().list(&many)), "Gold, karma und 22 weitere");
    assert_eq!(t(en().list(&["a", "b", "c", "d"])), "a, b and 2 more");
    let empty: [&str; 0] = [];
    let none = en().list(&empty);
    assert_eq!(t(none.clone()), "None");
    assert_eq!(none.tone, Tone::Muted);
    assert_eq!(t(de().list(&empty)), "Keine");
    let thousands: Vec<String> = (0..1202).map(|i| i.to_string()).collect();
    assert_eq!(t(de().list(&thousands)), "0, 1 und 1.200 weitere");
}

#[test]
fn missing_values_are_muted_reasons() {
    let all = [
        (Missing::NotStarted, "Not started", "Nicht begonnen"),
        (Missing::NoneYet, "None yet", "Noch keine"),
        (Missing::Unknown, "Unknown", "Unbekannt"),
        (Missing::NotReadYet, "Not read yet", "Noch nicht gelesen"),
        (
            Missing::HiddenByKey,
            "Hidden by your key",
            "Vom Schl\u{fc}ssel verborgen",
        ),
        (Missing::NotSold, "Not sold", "Nicht im Handel"),
        (Missing::NoPrice, "No price", "Kein Preis"),
    ];
    for (missing, english, german) in all {
        let e = en().missing(&missing);
        assert_eq!(e.text, english);
        assert_eq!(e.tone, Tone::Muted);
        let d = de().missing(&missing);
        assert_eq!(d.text, german);
        assert_eq!(d.tone, Tone::Muted);
    }
    let custom = Missing::Custom(Cow::Borrowed("Not in this expansion"));
    assert_eq!(en().missing(&custom).text, "Not in this expansion");
    assert_eq!(de().missing(&custom).tone, Tone::Muted);
}

#[test]
fn locales_from_tags() {
    assert_eq!(Locale::from_tag("de-DE").unwrap().as_str(), "de-DE");
    assert_eq!(Locale::from_tag("de_AT.UTF-8").unwrap().as_str(), "de-AT");
    assert_eq!(Locale::from_tag("DE"), Some(Locale::DE));
    assert_eq!(Locale::from_tag("en-gb"), Some(Locale::EN_GB));
    assert_eq!(
        Locale::from_tag("zh_hant_tw").unwrap().as_str(),
        "zh-Hant-TW"
    );
    assert_eq!(Locale::from_tag("fr-FR").unwrap().language(), "fr");
    assert_eq!(Locale::from_tag(""), None);
    assert_eq!(Locale::from_tag("not a tag"), None);
    // Whatever the machine, the system locale is a language.
    assert!(!Locale::system().language().is_empty());
}

#[test]
fn a_language_the_kit_lacks_is_written_the_english_way() {
    let fr = Format::new(Locale::from_tag("fr-FR").unwrap());
    assert_eq!(fr.count(3_880_120).text, "3,880,120");
    assert_eq!(fr.missing(&Missing::NoPrice).text, "No price");
    let at = Format::new(Locale::from_tag("de-AT").unwrap());
    assert_eq!(at.count(3_880_120).text, "3.880.120");
    assert_eq!(at.missing(&Missing::NoPrice).text, "Kein Preis");
}

#[gpui::test]
fn the_app_sets_the_locale(cx: &mut TestAppContext) {
    cx.update(|cx| {
        assert_eq!(Locale::current(cx), Locale::system());
        set_locale(Locale::DE, cx);
        assert_eq!(Locale::current(cx), Locale::DE);
        assert_eq!(Format::of(cx).locale, Locale::DE);
    });
}

#[test]
fn units_mark_the_unit_words() {
    let f = de().compound(1_234_567, &COIN);
    for range in &f.units {
        assert!(f.text.is_char_boundary(range.start) && f.text.is_char_boundary(range.end));
    }
    assert!(en().count(5).units.is_empty());
}

/// Every kind's output, in both locales, over values that reach every branch: none may
/// carry what `cargo xtask tropes` refuses in UI text, a dash of any kind, or nothing.
#[test]
fn no_output_carries_a_trope() {
    let mut outputs: Vec<Formatted> = Vec::new();
    let integers: [i64; 9] = [0, 1, -1, 7, 999, 1000, -12_345, 1_234_567_890, i64::MIN];
    let floats = [
        0.0, -0.0, 0.004, -0.004, 0.5, 1.005, -2.5, 0.8456, 12.5, 1e21, 1e-7,
    ];
    let durations = [0, 45, 90, 3600, 8107, 86_400 * 3 + 3600 * 4, 86_400 * 1500];
    let deltas = [0, 30, 150, 3600 * 3, 3600 * 30, 86_400 * 3, 86_400 * 400];
    let currencies = [
        Currency::EUR,
        Currency::USD,
        Currency::JPY,
        Currency::from_code("CHF"),
    ];
    let items = ["Gold", "karma", "laurels", "spirit shards", "badges"];
    for f in both() {
        for n in integers {
            outputs.push(f.count(n));
            outputs.push(f.compact(n));
            outputs.push(f.compound(n, &COIN));
            outputs.push(f.plural(n, "currency", "currencies"));
            outputs.push(f.range(n, 18));
            for currency in &currencies {
                outputs.push(f.money(n, currency));
            }
        }
        for x in floats {
            for places in [0, 1, 2] {
                outputs.push(f.decimal(x, places));
                outputs.push(f.percent(x, places));
                outputs.push(f.amount(x, places, "SCU"));
                for better in [Better::Up, Better::Down, Better::Neither] {
                    outputs.push(f.change(x, places, better));
                    outputs.push(f.points(x, places, better));
                }
            }
        }
        outputs.push(f.decimal(f64::NAN, 2));
        for secs in durations {
            outputs.push(f.duration(Duration::from_secs(secs)));
            outputs.push(f.clock(Duration::from_secs(secs)));
            outputs.push(f.elapsed(Duration::from_secs(secs)));
        }
        for secs in deltas {
            let at = now() - TimeDelta::seconds(secs);
            let age = f.age(&at);
            outputs.push(age.text.clone());
            outputs.push(Formatted::plain(age.text.full.unwrap_or_default()));
            outputs.push(f.time(&at));
            outputs.push(f.date(&at));
            outputs.push(f.weekday_date(&at));
            outputs.push(f.date_time(&at));
        }
        for len in 0..=items.len() {
            outputs.push(f.list(&items[..len]));
        }
        for missing in [
            Missing::NotStarted,
            Missing::NoneYet,
            Missing::Unknown,
            Missing::NotReadYet,
            Missing::HiddenByKey,
            Missing::NotSold,
            Missing::NoPrice,
        ] {
            outputs.push(f.missing(&missing));
        }
    }
    let forbidden = [
        // tropes: allow (the sweep names what it refuses)
        "\u{b7}", "\u{2022}", "\u{2014}", "\u{2013}", "\u{2026}", "...", " | ", "-",
    ];
    for formatted in &outputs {
        for text in std::iter::once(&formatted.text).chain(&formatted.full) {
            assert!(!text.trim().is_empty(), "blank output: {formatted:?}");
            for trope in forbidden {
                assert!(!text.contains(trope), "{trope:?} in {text:?}");
            }
        }
    }
}
