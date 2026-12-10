//! COND-23: sanity checks for the member register's dates (birthday and
//! member since). People write dates in many ways; these read the common
//! ones, store them one way (`YYYY-MM-DD`, or a year alone), and refuse
//! dates that cannot be right: not on the calendar (2023-02-30), in the
//! future, a birthday more than 120 years ago, or joining before birth.

/// A calendar date (year, month 1-12, day 1-31).
pub type Ymd = (i32, u32, u32);

/// What is wrong with a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DateProblem {
    /// Not a date we can read, or not on the calendar (31 April).
    Unreadable,
    /// After today.
    Future,
    /// Too long ago (a birthday over 120 years ago, joining before 1850).
    TooOld,
    /// Member since before the birthday.
    BeforeBirth,
}

impl DateProblem {
    /// English text for errors that reach a log or an import report.
    pub fn text(self) -> &'static str {
        match self {
            DateProblem::Unreadable => "not a date (write it as 1980-05-17)",
            DateProblem::Future => "in the future",
            DateProblem::TooOld => "too long ago",
            DateProblem::BeforeBirth => "before the birthday",
        }
    }
}

/// The civil date of a day count since 1970-01-01 (Howard Hinnant's
/// algorithm).
pub fn civil_from_days(days: i64) -> Ymd {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

/// Today's date from Unix seconds (UTC).
pub fn today_from(unix_secs: u64) -> Ymd {
    civil_from_days((unix_secs / 86_400) as i64)
}

fn leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap(y) => 29,
        2 => 28,
        _ => 0,
    }
}

fn real(y: i32, m: u32, d: u32) -> Option<Ymd> {
    ((1000..=9999).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= days_in(y, m))
        .then_some((y, m, d))
}

/// Reads a full date as people write it: `1980-05-17`, `1980/5/17`,
/// `1980.5.17`, `19800517`, or day first, `17.5.1980`, `17/5/1980`,
/// `17-05-1980` (Swedish and most of Europe). Two-digit years are refused
/// (17/5/80 could be 1880 or 1980). `None` if it is not a real date.
pub fn parse_date(s: &str) -> Option<Ymd> {
    let s = s.trim();
    if s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()) {
        let n = |a: usize, b: usize| s[a..b].parse::<u32>().ok();
        return real(n(0, 4)? as i32, n(4, 6)?, n(6, 8)?);
    }
    let parts: Vec<&str> = s.split(['-', '/', '.']).map(str::trim).collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let n = |p: &str| p.parse::<u32>().ok();
    if parts[0].len() == 4 {
        real(n(parts[0])? as i32, n(parts[1])?, n(parts[2])?)
    } else if parts[2].len() == 4 && parts[0].len() <= 2 && parts[1].len() <= 2 {
        real(n(parts[2])? as i32, n(parts[1])?, n(parts[0])?)
    } else {
        None
    }
}

fn year_only(s: &str) -> Option<i32> {
    let s = s.trim();
    (s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

fn fmt((y, m, d): Ymd) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

/// The earliest a date written as a year alone can mean.
fn start_of(year: i32) -> Ymd {
    (year, 1, 1)
}

/// A birthday as stored: `YYYY-MM-DD`, or a year alone when only that is
/// known; `""` stays empty. Not in the future, and not more than 120 years
/// before `today`.
pub fn check_birthday(s: &str, today: Ymd) -> Result<String, DateProblem> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    let (date, out) = match year_only(s) {
        Some(y) => (start_of(y), y.to_string()),
        None => {
            let d = parse_date(s).ok_or(DateProblem::Unreadable)?;
            (d, fmt(d))
        }
    };
    if date > today {
        return Err(DateProblem::Future);
    }
    if date.0 < today.0 - 120 {
        return Err(DateProblem::TooOld);
    }
    Ok(out)
}

/// Member since as stored: a year (`2019`) or a date (`YYYY-MM-DD`); `""`
/// stays empty. Not in the future, not before 1850, and not before the
/// person's `birthday` (as stored by [`check_birthday`]) when known.
pub fn check_since(s: &str, today: Ymd, birthday: &str) -> Result<String, DateProblem> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    let since_year = year_only(s);
    let (date, out) = match since_year {
        Some(y) => (start_of(y), y.to_string()),
        None => {
            let d = parse_date(s).ok_or(DateProblem::Unreadable)?;
            (d, fmt(d))
        }
    };
    if date > today {
        return Err(DateProblem::Future);
    }
    if date.0 < 1850 {
        return Err(DateProblem::TooOld);
    }
    let birth_year = year_only(birthday);
    let born = birth_year.map(start_of).or_else(|| parse_date(birthday));
    if let Some(b) = born {
        // With a year alone on either side, only the years can say so.
        let before = if since_year.is_some() || birth_year.is_some() {
            date.0 < b.0
        } else {
            date < b
        };
        if before {
            return Err(DateProblem::BeforeBirth);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Ymd = (2026, 12, 10);

    #[test]
    fn cond_23_dates_are_read_as_people_write_them() {
        for s in [
            "1980-05-17",
            "1980/5/17",
            "1980.05.17",
            "19800517",
            "17.5.1980",
            "17/05/1980",
            "17-5-1980",
            " 1980-05-17 ",
        ] {
            assert_eq!(parse_date(s), Some((1980, 5, 17)), "{s}");
        }
        // Not on the calendar, two-digit years, words.
        for s in [
            "1980-02-30",
            "2023-02-29",
            "1980-13-01",
            "1980-04-31",
            "17/5/80",
            "maj 1980",
            "1980-5",
            "",
            "0000-01-01",
        ] {
            assert_eq!(parse_date(s), None, "{s}");
        }
        assert_eq!(parse_date("2024-02-29"), Some((2024, 2, 29)));
        assert_eq!(parse_date("1900-02-29"), None);
        assert_eq!(parse_date("2000-02-29"), Some((2000, 2, 29)));
    }

    #[test]
    fn cond_23_a_birthday_is_stored_one_way_and_must_be_possible() {
        assert_eq!(check_birthday("17.5.1980", TODAY), Ok("1980-05-17".into()));
        assert_eq!(check_birthday("1980", TODAY), Ok("1980".into()));
        assert_eq!(check_birthday("", TODAY), Ok(String::new()));
        assert_eq!(check_birthday("2026-12-10", TODAY), Ok("2026-12-10".into()));
        assert_eq!(
            check_birthday("2026-12-11", TODAY),
            Err(DateProblem::Future)
        );
        assert_eq!(check_birthday("2030", TODAY), Err(DateProblem::Future));
        assert_eq!(
            check_birthday("1880-01-01", TODAY),
            Err(DateProblem::TooOld)
        );
        assert_eq!(
            check_birthday("1980-02-30", TODAY),
            Err(DateProblem::Unreadable)
        );
        assert_eq!(
            check_birthday("someday", TODAY),
            Err(DateProblem::Unreadable)
        );
    }

    #[test]
    fn cond_23_member_since_is_a_year_or_a_date_after_birth_and_not_ahead() {
        assert_eq!(check_since("2019", TODAY, ""), Ok("2019".into()));
        assert_eq!(
            check_since("1.9.2019", TODAY, "1980-05-17"),
            Ok("2019-09-01".into())
        );
        assert_eq!(check_since("2027", TODAY, ""), Err(DateProblem::Future));
        assert_eq!(
            check_since("2026-12-24", TODAY, ""),
            Err(DateProblem::Future)
        );
        assert_eq!(check_since("1820", TODAY, ""), Err(DateProblem::TooOld));
        assert_eq!(
            check_since("1975", TODAY, "1980-05-17"),
            Err(DateProblem::BeforeBirth)
        );
        assert_eq!(
            check_since("1980-05-16", TODAY, "1980-05-17"),
            Err(DateProblem::BeforeBirth)
        );
        // The birth year itself is possible (a children's choir).
        assert_eq!(check_since("1980", TODAY, "1980-05-17"), Ok("1980".into()));
        assert_eq!(
            check_since("1980-03-01", TODAY, "1980"),
            Ok("1980-03-01".into())
        );
        assert_eq!(
            check_since("1979", TODAY, "1980"),
            Err(DateProblem::BeforeBirth)
        );
        assert_eq!(check_since("x", TODAY, ""), Err(DateProblem::Unreadable));
    }

    #[test]
    fn cond_23_today_comes_from_the_clock() {
        assert_eq!(today_from(0), (1970, 1, 1));
        assert_eq!(today_from(1_796_904_000), (2026, 12, 10));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
    }
}
