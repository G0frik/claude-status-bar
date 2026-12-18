//! Dates in a usage response.

use std::ops::RangeInclusive;

const SECOND: i64 = 10_000_000; // in .NET's 100 ns ticks

/// An ISO 8601 date in unix milliseconds, UTC unless it says otherwise; None if it isn't one.
/// shortcut: .NET also reads other notations ("10/15/2026", RFC 1123), add them if a source uses one.
pub fn parse_date(text: &str) -> Option<i64> {
    let text = text.trim();
    let (year, rest) = digits(text, 4..=4)?;
    let (month, rest) = digits(rest.strip_prefix('-')?, 1..=2)?;
    let (day, rest) = digits(rest.strip_prefix('-')?, 1..=2)?;
    if year < 1 || !(1..=12).contains(&month) || !(1..=days_in_month(year, month)).contains(&day) {
        return None;
    }

    let after_space = rest.trim_start();
    let (time, rest) = if let Some(time) = rest.strip_prefix(['T', 't']) {
        parse_time(time)?
    } else if after_space.len() < rest.len()
        && after_space.starts_with(|c: char| c.is_ascii_digit())
    {
        parse_time(after_space)?
    } else {
        (0, rest)
    };

    let local = days_since_1970(year, month, day) * 86400 * SECOND + time;
    let utc = local - parse_offset(rest.trim_start())? * 60 * SECOND;
    let years_1_to_9999 = -62_135_596_800 * SECOND..253_402_300_800 * SECOND;
    let valid = years_1_to_9999.contains(&local) && years_1_to_9999.contains(&utc);
    valid.then(|| utc.div_euclid(SECOND / 1000))
}

/// The number at the start of `text`, when it has that many digits, and what follows.
fn digits(text: &str, count: RangeInclusive<usize>) -> Option<(i64, &str)> {
    let n = text.bytes().take_while(u8::is_ascii_digit).count();
    if !count.contains(&n) {
        return None;
    }
    Some((text[..n].parse().ok()?, &text[n..]))
}

/// "hh:mm", "hh:mm:ss" or "hh:mm:ss.fff" in ticks, and what follows.
fn parse_time(text: &str) -> Option<(i64, &str)> {
    let (hour, rest) = digits(text, 2..=2)?;
    let (minute, mut rest) = digits(rest.strip_prefix(':')?, 2..=2)?;
    let (mut second, mut fraction) = (0, 0);
    if let Some(after) = rest.strip_prefix(':') {
        (second, rest) = digits(after, 2..=2)?;
        if let Some(after) = rest.strip_prefix(['.', ',']) {
            let n = after.bytes().take_while(u8::is_ascii_digit).count();
            if n == 0 {
                return None;
            }
            let part: f64 = format!("0.{}", &after[..n]).parse().ok()?;
            fraction = (part * SECOND as f64).round() as i64;
            rest = &after[n..];
        }
    }
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some((
        (hour * 3600 + minute * 60 + second) * SECOND + fraction,
        rest,
    ))
}

/// The minutes of "", "Z", "+3", "+03", "+0300" or "+03:00".
fn parse_offset(text: &str) -> Option<i64> {
    if text.is_empty() || text.eq_ignore_ascii_case("z") {
        return Some(0);
    }
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let text = text.strip_prefix(['+', '-'])?;
    let (hours, minutes) = match digits(text, 4..=4) {
        Some((both, "")) => (both / 100, both % 100),
        _ => match digits(text, 1..=2)? {
            (hours, "") => (hours, 0),
            (hours, rest) => match digits(rest.strip_prefix(':')?, 2..=2)? {
                (minutes, "") => (hours, minutes),
                _ => return None,
            },
        },
    };
    let total = hours * 60 + minutes;
    (minutes < 60 && total <= 14 * 60).then_some(sign * total)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn days_since_1970(year: i64, month: i64, day: i64) -> i64 {
    // Years start in March here, so the leap day comes last.
    let year = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    year * 365 + year / 4 - year / 100 + year / 400 + day_of_year - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    // What .NET 9 answered for the same texts.
    #[test]
    fn dates_read_as_in_dotnet() {
        for (text, expected) in [
            ("2026-10-15t20:09:59z", Some(1792094999000)),
            ("2026-10-15T20:09:59+0300", Some(1792084199000)),
            ("2026-10-15T20:09:59+03", Some(1792084199000)),
            ("2026-10-15T20:09:59+3", Some(1792084199000)),
            ("2026-10-15T20:09:59-3:00", Some(1792105799000)),
            ("2026-10-15T20:09:59 +03:00", Some(1792084199000)),
            ("2026-10-15T20:09:59 Z", Some(1792094999000)),
            ("2026-10-15T20:09:59+14:00", Some(1792044599000)),
            ("2026-10-15T20:09:59.99999995Z", Some(1792095000000)),
            ("2026-10-15T20:09:59.1234567891234567Z", Some(1792094999123)),
            ("2026-10-15T20:09:59,5Z", Some(1792094999500)),
            ("2026-1-5", Some(1767571200000)),
            ("2026-10-15Z", Some(1792022400000)),
            ("2026-10-15+03:00", Some(1792011600000)),
            ("2026-10-15  20:09:59", Some(1792094999000)),
            ("9999-12-31T23:59:59.9999999Z", Some(253402300799999)),
            ("9999-12-31T23:59:59.99999999Z", None),
            ("0001-01-01T00:00:00+01:00", None),
            ("2026-10-15T20:09:59+14:01", None),
            ("2026-10-15T20:09:59+03:60", None),
            ("2026-10-15T20:09:59.Z", None),
            ("2026-10-15T2:09:59Z", None),
            ("2026-10-15T20Z", None),
            ("2026-10-15T20:09:59GMT", None),
            ("20261015T200959Z", None),
        ] {
            assert_eq!(parse_date(text), expected, "{text}");
        }
    }
}
