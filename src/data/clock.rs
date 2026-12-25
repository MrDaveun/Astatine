use std::fmt::Write as _;

use chrono::{Datelike, Local, NaiveDate, Weekday};

use crate::data::config::ClockLocale;

pub fn write_clock_time(buf: &mut String) {
    write_clock_time_fmt(buf, false);
}

pub fn write_clock_time_fmt(buf: &mut String, show_seconds: bool) {
    buf.clear();
    let now = Local::now();
    if show_seconds {
        let _ = write!(buf, "{}", now.format("%H:%M:%S"));
    } else {
        let _ = write!(buf, "{}", now.format("%H:%M"));
    }
}

/// Resolves whether Portuguese formatting should be used for dates & calendar labels.
pub fn use_pt_br(locale: ClockLocale) -> bool {
    match locale {
        ClockLocale::PtBr => true,
        ClockLocale::En => false,
        ClockLocale::Auto => {
            for key in ["LC_TIME", "LC_ALL", "LANG"] {
                if let Ok(val) = std::env::var(key) {
                    let lower = val.trim().to_ascii_lowercase();
                    if !lower.is_empty() && lower != "c" && lower != "posix" {
                        return lower.starts_with("pt");
                    }
                }
            }
            false
        }
    }
}

/// Formats a compact date for the bar pill, e.g. `"21 dez"` or `"Dec 21"`.
pub fn write_date_short(date: NaiveDate, pt_br: bool, buf: &mut String) {
    buf.clear();
    let day = date.day();
    let month = month_short(date.month(), pt_br);
    if pt_br {
        let _ = write!(buf, "{day:02} {month}");
    } else {
        let _ = write!(buf, "{month} {day:02}");
    }
}

/// Formats a full date for the calendar card, e.g. `"segunda-feira, 21 de dezembro"`.
pub fn write_date_long(date: NaiveDate, pt_br: bool, buf: &mut String) {
    buf.clear();
    let wd = weekday_long(date.weekday(), pt_br);
    let day = date.day();
    let month = month_long(date.month(), pt_br);
    if pt_br {
        let _ = write!(buf, "{wd}, {day} de {month}");
    } else {
        let _ = write!(buf, "{wd}, {month} {day}");
    }
}

/// Formats a month heading for the calendar grid, e.g. `"Dezembro 2026"` or `"December 2026"`.
pub fn write_month_year(year: i32, month: u32, pt_br: bool, buf: &mut String) {
    buf.clear();
    let name = month_title(month, pt_br);
    let _ = write!(buf, "{name} {year}");
}

/// Weekday column headers starting on Sunday.
pub fn weekday_headers(pt_br: bool) -> [&'static str; 7] {
    if pt_br {
        ["D", "S", "T", "Q", "Q", "S", "S"]
    } else {
        ["S", "M", "T", "W", "T", "F", "S"]
    }
}

/// Calendar metadata for `(year, month)`:
/// `(first_weekday_sunday_0, days_in_month)`.
pub fn month_metrics(year: i32, month: u32) -> (u32, u32) {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_else(|| {
        NaiveDate::from_ymd_opt(1970, 1, 1).expect("epoch date")
    });
    let first_sun0 = first.weekday().num_days_from_sunday();
    let days = days_in_month(year, month);
    (first_sun0, days)
}

/// Shifts `(year, month)` by `delta` months (`-1` or `+1`, clamped to sane range).
pub fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let ny = total.div_euclid(12).clamp(1970, 2199);
    let nm = total.rem_euclid(12) as u32 + 1;
    (ny, nm)
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let next_first = NaiveDate::from_ymd_opt(ny, nm, 1);
    let this_first = NaiveDate::from_ymd_opt(year, month, 1);
    match (this_first, next_first) {
        (Some(a), Some(b)) => (b - a).num_days().max(28) as u32,
        _ => 30,
    }
}

fn weekday_long(wd: Weekday, pt_br: bool) -> &'static str {
    if pt_br {
        match wd {
            Weekday::Mon => "segunda-feira",
            Weekday::Tue => "terça-feira",
            Weekday::Wed => "quarta-feira",
            Weekday::Thu => "quinta-feira",
            Weekday::Fri => "sexta-feira",
            Weekday::Sat => "sábado",
            Weekday::Sun => "domingo",
        }
    } else {
        match wd {
            Weekday::Mon => "Monday",
            Weekday::Tue => "Tuesday",
            Weekday::Wed => "Wednesday",
            Weekday::Thu => "Thursday",
            Weekday::Fri => "Friday",
            Weekday::Sat => "Saturday",
            Weekday::Sun => "Sunday",
        }
    }
}

fn month_short(month: u32, pt_br: bool) -> &'static str {
    if pt_br {
        match month {
            1 => "jan",
            2 => "fev",
            3 => "mar",
            4 => "abr",
            5 => "mai",
            6 => "jun",
            7 => "jul",
            8 => "ago",
            9 => "set",
            10 => "out",
            11 => "nov",
            _ => "dez",
        }
    } else {
        match month {
            1 => "Jan",
            2 => "Feb",
            3 => "Mar",
            4 => "Apr",
            5 => "May",
            6 => "Jun",
            7 => "Jul",
            8 => "Aug",
            9 => "Sep",
            10 => "Oct",
            11 => "Nov",
            _ => "Dec",
        }
    }
}

fn month_long(month: u32, pt_br: bool) -> &'static str {
    if pt_br {
        match month {
            1 => "janeiro",
            2 => "fevereiro",
            3 => "março",
            4 => "abril",
            5 => "maio",
            6 => "junho",
            7 => "julho",
            8 => "agosto",
            9 => "setembro",
            10 => "outubro",
            11 => "novembro",
            _ => "dezembro",
        }
    } else {
        month_title(month, false)
    }
}

fn month_title(month: u32, pt_br: bool) -> &'static str {
    if pt_br {
        match month {
            1 => "Janeiro",
            2 => "Fevereiro",
            3 => "Março",
            4 => "Abril",
            5 => "Maio",
            6 => "Junho",
            7 => "Julho",
            8 => "Agosto",
            9 => "Setembro",
            10 => "Outubro",
            11 => "Novembro",
            _ => "Dezembro",
        }
    } else {
        match month {
            1 => "January",
            2 => "February",
            3 => "March",
            4 => "April",
            5 => "May",
            6 => "June",
            7 => "July",
            8 => "August",
            9 => "September",
            10 => "October",
            11 => "November",
            _ => "December",
        }
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn clock_time() -> String {
    let mut buf = String::with_capacity(5);
    write_clock_time(&mut buf);
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_time_uses_hh_mm_format() {
        let time = clock_time();
        assert_eq!(time.len(), 5);

        let (hour, minute) = time.split_once(':').expect("expected HH:MM format");
        assert_eq!(hour.len(), 2);
        assert_eq!(minute.len(), 2);
        assert!(hour.parse::<u32>().unwrap() < 24);
        assert!(minute.parse::<u32>().unwrap() < 60);
    }

    #[test]
    fn formats_dates_in_pt_br_and_english() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let mut buf = String::new();
        write_date_long(d, true, &mut buf);
        assert_eq!(buf, "segunda-feira, 21 de dezembro");
        write_date_long(d, false, &mut buf);
        assert_eq!(buf, "Monday, December 21");
        write_date_short(d, true, &mut buf);
        assert_eq!(buf, "21 dez");
        write_date_short(d, false, &mut buf);
        assert_eq!(buf, "Dec 21");
    }

    #[test]
    fn month_grid_and_shifting() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
        let (start, days) = month_metrics(2026, 12);
        assert_eq!(days, 31);
        assert!(start < 7);
    }
}
