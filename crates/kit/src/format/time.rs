//! Durations, clock times, dates and ages.

use std::time::Duration;

use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, TimeDelta, TimeZone, Timelike, Utc};

use super::{Format, Formatted, NBSP, Style, Text, group};
use crate::l10n::kt;

/// How long ago something happened, as [`Format::age`] says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Age {
    /// The age (Just now, 2 minutes ago, Yesterday, or the date), with the exact date
    /// and time in [`Formatted::full`] for a tooltip.
    pub text: Formatted,
    /// When the text next changes, so a view showing it can re-render then; `None`
    /// when it never will.
    pub changes_at: Option<DateTime<Utc>>,
}

impl Age {
    /// How long from `now` until the text changes (zero if that has passed); `None`
    /// when it never will.
    pub fn changes_in(&self, now: DateTime<Utc>) -> Option<Duration> {
        self.changes_at
            .map(|at| (at - now).to_std().unwrap_or_default())
    }
}

/// Whether a date shows its year.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Year {
    /// Unless it is the current year.
    Other,
    Always,
}

impl Format {
    /// A duration in its two largest units, rounded down: 2 h 15 min, 3 d 4 h, 45 s /
    /// 2 Std. 15 Min., 3 Tg. 4 Std., 45 Sek. The second unit is left out when it is
    /// zero (2 h, not 2 h 0 min); under a second is 0 s.
    pub fn duration(&self, duration: Duration) -> Formatted {
        let secs = duration.as_secs();
        let values = [
            secs / 86_400,
            secs % 86_400 / 3_600,
            secs % 3_600 / 60,
            secs % 60,
        ];
        let words = [
            kt!(self, "kit-unit-days"),
            kt!(self, "kit-unit-hours"),
            kt!(self, "kit-unit-minutes"),
            kt!(self, "kit-unit-seconds"),
        ];
        let first = values
            .iter()
            .position(|&v| v > 0)
            .unwrap_or(values.len() - 1);
        let mut text = Text::default();
        text.push(&group(&values[first].to_string(), self.style()))
            .char(NBSP)
            .unit(&words[first]);
        if let Some(&next) = values.get(first + 1)
            && next > 0
        {
            text.char(' ')
                .push(&next.to_string())
                .char(NBSP)
                .unit(&words[first + 1]);
        }
        text.done()
    }

    /// A duration as a timer shows it, hours not wrapping at a day: 02:15:07, 26:00:00.
    pub fn clock(&self, duration: Duration) -> Formatted {
        let secs = duration.as_secs();
        Formatted::plain(format!(
            "{:02}:{:02}:{:02}",
            secs / 3_600,
            secs % 3_600 / 60,
            secs % 60
        ))
    }

    /// How long something has run, as a stopwatch shows it: minutes and seconds
    /// (0:07, 12:34), hours in front past an hour (1:02:03), not wrapping at a day.
    pub fn elapsed(&self, duration: Duration) -> Formatted {
        let secs = duration.as_secs();
        let (h, m, s) = (secs / 3_600, secs % 3_600 / 60, secs % 60);
        Formatted::plain(if h > 0 {
            format!("{h}:{m:02}:{s:02}")
        } else {
            format!("{m}:{s:02}")
        })
    }

    /// The time of day, 24-hour: 14:20.
    pub fn time<Tz: TimeZone>(&self, at: &DateTime<Tz>) -> Formatted {
        Formatted::plain(time_text(at))
    }

    /// A date, the year dropped in the current year: 16 Dec, 16 Dec 2025 / 16.12.,
    /// 16.12.2025.
    pub fn date<Tz: TimeZone>(&self, at: &DateTime<Tz>) -> Formatted {
        Formatted::plain(self.date_text(at, false, Year::Other))
    }

    /// A month, short, for an axis over time: Dec / Dez.
    pub fn month<Tz: TimeZone>(&self, at: &DateTime<Tz>) -> Formatted {
        Formatted::plain(self.month_short(at.date_naive().month()))
    }

    /// A month's short name, January being 1: Dec / Dez.
    pub fn month_short(&self, month: u32) -> String {
        kt!(self, "kit-month-short", month = month)
    }

    /// A month's full name, January being 1: December / Dezember.
    pub fn month_name(&self, month: u32) -> String {
        kt!(self, "kit-month-long", month = month)
    }

    /// A month's full name and its year, for a calendar's heading: December 2026 /
    /// Dezember 2026.
    pub fn month_heading(&self, year: i32, month: u32) -> Formatted {
        Formatted::plain(kt!(
            self,
            "kit-month-year",
            month = self.month_name(month),
            year = year.to_string()
        ))
    }

    /// A weekday's short name: Wed / Mi.
    pub fn weekday_short(&self, day: chrono::Weekday) -> String {
        kt!(
            self,
            "kit-weekday-short",
            weekday = day.number_from_monday()
        )
    }

    /// A weekday's shortest name, for a calendar's column: We / Mi.
    pub fn weekday_narrow(&self, day: chrono::Weekday) -> String {
        kt!(
            self,
            "kit-weekday-narrow",
            weekday = day.number_from_monday()
        )
    }

    /// A weekday's full name, for a calendar's column tooltip: Wednesday / Mittwoch.
    pub fn weekday_name(&self, day: chrono::Weekday) -> String {
        kt!(self, "kit-weekday-long", weekday = day.number_from_monday())
    }

    /// A month and its year, for a period's tooltip: Dec 2026 / Dez. 2026.
    pub fn month_year<Tz: TimeZone>(&self, at: &DateTime<Tz>) -> Formatted {
        let month = self.month(at).text;
        Formatted::plain(format!("{month} {}", at.date_naive().year()))
    }

    /// A calendar day with its year always, as a form field shows the date it edits:
    /// 16 Dec 2026 / 16.12.2026.
    pub fn full_date(&self, date: NaiveDate) -> Formatted {
        let at = date.and_time(NaiveTime::MIN).and_utc();
        Formatted::plain(self.date_text(&at, false, Year::Always))
    }

    /// A date with its weekday: Wed 16 Dec / Mi., 16.12.
    pub fn weekday_date<Tz: TimeZone>(&self, at: &DateTime<Tz>) -> Formatted {
        Formatted::plain(self.date_text(at, true, Year::Other))
    }

    /// The exact date and time, year included, for a tooltip:
    /// 16 Dec 2026 at 14:20 / 16.12.2026 um 14:20.
    pub fn date_time<Tz: TimeZone>(&self, at: &DateTime<Tz>) -> Formatted {
        Formatted::plain(self.date_time_text(at))
    }

    /// How long ago `at` was: Just now (under a minute, or in the future), 2 minutes
    /// ago, 3 hours ago (under a day), Yesterday, then the date. Gerade eben, vor 2
    /// Minuten, vor 3 Stunden, Gestern. Calendar days are those of `at`'s time zone.
    pub fn age<Tz: TimeZone>(&self, at: &DateTime<Tz>) -> Age {
        let now = self.now();
        let zone = at.timezone();
        let at_utc = at.with_timezone(&Utc);
        let ago = now - at_utc;
        let full = self.date_time_text(at);
        let (text, changes_at) = if ago < TimeDelta::minutes(1) {
            let text = kt!(self, "kit-age-now");
            (text, Some(at_utc + TimeDelta::minutes(1)))
        } else if ago < TimeDelta::hours(1) {
            let minutes = ago.num_minutes();
            let text = kt!(self, "kit-age-minutes", count = minutes);
            (text, Some(at_utc + TimeDelta::minutes(minutes + 1)))
        } else if ago < TimeDelta::days(1) {
            let hours = ago.num_hours();
            let text = kt!(self, "kit-age-hours", count = hours);
            (text, Some(at_utc + TimeDelta::hours(hours + 1)))
        } else {
            let day = at.date_naive();
            let today = now.with_timezone(&zone).date_naive();
            if today.pred_opt() == Some(day) {
                let text = kt!(self, "kit-age-yesterday");
                let ends = day
                    .checked_add_days(chrono::Days::new(2))
                    .and_then(|d| start_of(d, &zone));
                (text, ends)
            } else {
                let text = self.date_text(at, false, Year::Other);
                // A date of this year gains its year when the year ends.
                let ends = (day.year() == today.year())
                    .then(|| NaiveDate::from_ymd_opt(day.year() + 1, 1, 1))
                    .flatten()
                    .and_then(|d| start_of(d, &zone));
                (text, ends)
            }
        };
        Age {
            text: Formatted::plain(text).with_full(full),
            changes_at,
        }
    }

    fn date_text<Tz: TimeZone>(&self, at: &DateTime<Tz>, weekday: bool, year: Year) -> String {
        let date = at.date_naive();
        let this_year = self.now().with_timezone(&at.timezone()).year();
        let show_year = year == Year::Always || date.year() != this_year;
        match self.style() {
            Style::En => {
                let mut text = String::new();
                if weekday {
                    text.push_str(&self.weekday_short(date.weekday()));
                    text.push(' ');
                }
                text.push_str(&format!(
                    "{} {}",
                    date.day(),
                    self.month_short(date.month())
                ));
                if show_year {
                    text.push_str(&format!(" {}", date.year()));
                }
                text
            }
            Style::De => {
                let mut text = String::new();
                if weekday {
                    text.push_str(&self.weekday_short(date.weekday()));
                    text.push_str(", ");
                }
                text.push_str(&format!("{:02}.{:02}.", date.day(), date.month()));
                if show_year {
                    text.push_str(&date.year().to_string());
                }
                text
            }
        }
    }

    fn date_time_text<Tz: TimeZone>(&self, at: &DateTime<Tz>) -> String {
        let date = self.date_text(at, false, Year::Always);
        kt!(self, "kit-date-time", date = date, time = time_text(at))
    }
}

fn time_text<Tz: TimeZone>(at: &DateTime<Tz>) -> String {
    format!("{:02}:{:02}", at.hour(), at.minute())
}

/// The first instant of `date` in `zone` (an hour later where midnight is skipped).
fn start_of<Tz: TimeZone>(date: NaiveDate, zone: &Tz) -> Option<DateTime<Utc>> {
    let midnight = date.and_time(NaiveTime::MIN);
    zone.from_local_datetime(&midnight)
        .earliest()
        .or_else(|| {
            zone.from_local_datetime(&(midnight + TimeDelta::hours(1)))
                .earliest()
        })
        .map(|at| at.with_timezone(&Utc))
}
