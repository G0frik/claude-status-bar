//! Times and numbers in the user's language and time zone, from Windows.

mod icu;

use std::cell::OnceCell;

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, GetTimeFormatEx, GetUserDefaultLocaleName, LOCALE_SABBREVDAYNAME1,
    LOCALE_SDECIMAL, LOCALE_SSHORTTIME, TIME_FORMAT_FLAGS,
};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTimeEx};
use windows::core::HSTRING;

/// A language by name; "" is the language-neutral one.
pub struct Locale {
    name: HSTRING,
    weekdays: OnceCell<Option<[String; 7]>>,
}

impl Locale {
    /// The user's own.
    pub fn user() -> Self {
        let mut buffer = [0; 85]; // LOCALE_NAME_MAX_LENGTH
        // SAFETY: the buffer is a live slice.
        let name = read(&mut buffer, |buffer| unsafe {
            GetUserDefaultLocaleName(buffer)
        });
        Self::named(&name.unwrap_or_default())
    }

    pub fn named(name: &str) -> Self {
        Self {
            name: name.into(),
            weekdays: OnceCell::new(),
        }
    }

    /// What separates a number's decimals.
    pub fn decimal_point(&self) -> String {
        self.info(LOCALE_SDECIMAL).unwrap_or_else(|| ".".into())
    }

    /// The short weekday and the short time of a unix time, in the user's time zone. None when it
    /// is past the year 9999.
    pub fn day_and_time(&self, unix_seconds: i64) -> Option<(String, String)> {
        let time = local_time(unix_seconds)?;
        let pattern = HSTRING::from(self.info(LOCALE_SSHORTTIME)?);
        let weekdays = self.weekdays.get_or_init(|| icu::weekdays(&self.name));
        let day = match weekdays {
            Some(names) => names.get(usize::from(time.wDayOfWeek))?.clone(),
            None => self.info(LOCALE_SABBREVDAYNAME1 + (u32::from(time.wDayOfWeek) + 6) % 7)?,
        };
        let flags = TIME_FORMAT_FLAGS(0);
        // SAFETY: `time` outlives the call, the strings end in NUL, the buffer is a live slice.
        let time = read(&mut [0; 80], |buffer| unsafe {
            GetTimeFormatEx(&self.name, flags, Some(&time), &pattern, Some(buffer))
        })?;
        Some((day, time))
    }

    fn info(&self, kind: u32) -> Option<String> {
        // SAFETY: the name ends in NUL, and the buffer is a live slice.
        read(&mut [0; 80], |buffer| unsafe {
            GetLocaleInfoEx(&self.name, kind, Some(buffer))
        })
    }
}

/// Text from a function that fills a buffer and returns the length with the closing NUL.
fn read(buffer: &mut [u16], fill: impl FnOnce(&mut [u16]) -> i32) -> Option<String> {
    let length = usize::try_from(fill(buffer)).ok()?.checked_sub(1)?;
    Some(String::from_utf16_lossy(buffer.get(..length)?))
}

/// A unix time as "22:05:09" in the user's time zone. None when it is past the year 9999.
pub fn clock(unix_seconds: i64) -> Option<String> {
    let t = local_time(unix_seconds)?;
    Some(format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond))
}

fn local_time(unix_seconds: i64) -> Option<SYSTEMTIME> {
    if !(0..=253_402_300_799).contains(&unix_seconds) {
        return None;
    }
    let since_1601 = (unix_seconds as u64 + 11_644_473_600) * 10_000_000;
    let file_time = FILETIME {
        dwLowDateTime: since_1601 as u32,
        dwHighDateTime: (since_1601 >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: all three point at live values of the right type; no time zone means the user's.
    unsafe {
        FileTimeToSystemTime(&file_time, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut local).ok()?;
    }
    Some(local)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Monday 15 January 2024, noon UTC: a Monday in every time zone but the farthest.
    const MONDAY: i64 = 1_705_320_000;

    #[test]
    fn weekdays_are_named_as_in_dotnet() {
        for (name, expected) in [
            ("uk-UA", "пн"),
            ("en-US", "Mon"),
            ("de-DE", "Mo"),
            ("", "Mon"),
        ] {
            let (day, _) = Locale::named(name).day_and_time(MONDAY).unwrap();
            assert_eq!(day, expected);
        }
    }

    #[test]
    fn the_users_language_works() {
        let user = Locale::user();
        assert!(!user.name.is_empty());
        assert!(user.day_and_time(MONDAY).is_some());
        assert!(user.day_and_time(i64::MAX).is_none());
        assert!(clock(MONDAY).unwrap().ends_with(":00"));
    }
}
