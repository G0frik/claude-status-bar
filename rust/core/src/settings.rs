//! The user's preferences, in win-settings.json. Keys, defaults and layout match the C# offline
//! build, so either version of the widget can read what the other saved.

use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::json::{self, Name, Value, quote};
use crate::{Invalid, files};

/// The icon. A number rather than an enum: the original keeps values it has no name for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style(pub i32);

impl Style {
    /// 1 was this one sped up; saved settings still load, and it shows as the spark.
    pub const SPARK: Self = Self(0);
    pub const CRAB: Self = Self(2);

    const NAMES: [&str; 3] = ["Spark", "Code", "Crab"];

    fn read(value: &Value) -> Result<Self, Invalid> {
        let text = match value {
            Value::Number(raw) => return raw.parse().map(Self).map_err(|_| Invalid),
            Value::Text(Some(text)) => text.trim(),
            _ => return Err(Invalid),
        };
        if text.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') {
            return text.parse().map(Self).map_err(|_| Invalid);
        }
        // Several names separated by commas are combined, and one comma may end the list.
        let list = text.strip_suffix(',').unwrap_or(text);
        list.split(',').try_fold(Self(0), |style, name| {
            let name = name.trim();
            let is_named = |known: &&str| known.eq_ignore_ascii_case(name);
            let at = Self::NAMES.iter().position(is_named).ok_or(Invalid)?;
            Ok(Self(style.0 | at as i32))
        })
    }

    fn write(self) -> String {
        match usize::try_from(self.0)
            .ok()
            .and_then(|at| Self::NAMES.get(at))
        {
            Some(name) => quote(name),
            None => self.0.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub show_timer: bool,
    pub play_completion_sound: bool,
    pub show_usage_bars: bool,
    /// Online build: fetch usage from Anthropic's usage endpoint. Off by default, so the
    /// credentials file is never read unless the user turns it on.
    #[cfg(feature = "online")]
    pub usage_api_opt_in: bool,
    /// Online build: minutes between fetches while Claude Code is active.
    #[cfg(feature = "online")]
    pub usage_refresh_minutes: i32,
    /// Also switch the editor to the session's chat tab, not just bring its window forward.
    pub open_chat_tab: bool,
    pub show_notifications: bool,
    pub notify_permission: bool,
    pub notify_finished: bool,
    /// Monitor device names to show the widget on; empty means the primary one only. A file can
    /// hold null for the list or a name, which is kept.
    pub monitors: Option<Vec<Option<String>>>,
    pub style: Style,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show_timer: true,
            play_completion_sound: false,
            show_usage_bars: true,
            #[cfg(feature = "online")]
            usage_api_opt_in: false,
            #[cfg(feature = "online")]
            usage_refresh_minutes: 5,
            open_chat_tab: true,
            show_notifications: true,
            notify_permission: true,
            notify_finished: true,
            monitors: Some(Vec::new()),
            style: Style::SPARK,
        }
    }
}

impl Settings {
    fn path(data: &Path) -> PathBuf {
        data.join("win-settings.json")
    }

    /// The saved settings, or the defaults when there are none or they can't be read.
    pub fn load(data: &Path) -> Self {
        files::read_text(&Self::path(data))
            .ok()
            .and_then(|text| Self::parse(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data: &Path) -> io::Result<()> {
        fs::create_dir_all(data)?;
        fs::write(Self::path(data), self.to_json())
    }

    pub fn parse(text: &str) -> Result<Self, Invalid> {
        Self::read(&json::parse(text)?)
    }

    /// Names match in any letter case; unknown ones are ignored, a wrong type refuses the whole file.
    pub fn read(root: &Value) -> Result<Self, Invalid> {
        let mut settings = Self::default();
        let all = match root {
            Value::Null => return Ok(settings),
            Value::Object(all) => all,
            _ => return Err(Invalid),
        };
        for (name, value) in all {
            let Name::Good(key) = name else {
                return Err(Invalid);
            };
            #[cfg(feature = "online")]
            if key.eq_ignore_ascii_case("UsageRefreshMinutes") {
                // An int, as System.Text.Json reads one: no fraction, exponent or quotes.
                let Value::Number(raw) = value else {
                    return Err(Invalid);
                };
                settings.usage_refresh_minutes = raw.parse().map_err(|_| Invalid)?;
                continue;
            }
            let flag = settings
                .flags()
                .into_iter()
                .find(|(name, _)| key.eq_ignore_ascii_case(name));
            if let Some((_, flag)) = flag {
                let Value::Bool(on) = value else {
                    return Err(Invalid);
                };
                *flag = *on;
            } else if key.eq_ignore_ascii_case("Monitors") {
                settings.monitors = read_monitors(value)?;
            } else if key.eq_ignore_ascii_case("Style") {
                settings.style = Style::read(value)?;
            }
        }
        Ok(settings)
    }

    /// The on/off settings with their names in the file, in the file's order.
    fn flags(&mut self) -> Vec<(&'static str, &mut bool)> {
        vec![
            ("ShowTimer", &mut self.show_timer),
            ("PlayCompletionSound", &mut self.play_completion_sound),
            ("ShowUsageBars", &mut self.show_usage_bars),
            #[cfg(feature = "online")]
            ("UsageApiOptIn", &mut self.usage_api_opt_in),
            ("OpenChatTab", &mut self.open_chat_tab),
            ("ShowNotifications", &mut self.show_notifications),
            ("NotifyPermission", &mut self.notify_permission),
            ("NotifyFinished", &mut self.notify_finished),
        ]
    }

    pub fn to_json(&self) -> String {
        let mut out = String::from("{\r\n");
        for (name, on) in self.clone().flags() {
            out.push_str(&format!("  \"{name}\": {on},\r\n"));
            #[cfg(feature = "online")]
            if name == "UsageApiOptIn" {
                let minutes = self.usage_refresh_minutes;
                out.push_str(&format!("  \"UsageRefreshMinutes\": {minutes},\r\n"));
            }
        }
        let monitors = match &self.monitors {
            None => "null".into(),
            Some(list) if list.is_empty() => "[]".into(),
            Some(list) => {
                let name = |name: &Option<String>| name.as_deref().map_or("null".into(), quote);
                let names: Vec<String> = list.iter().map(name).collect();
                format!("[\r\n    {}\r\n  ]", names.join(",\r\n    "))
            }
        };
        out.push_str(&format!("  \"Monitors\": {monitors},\r\n"));
        out.push_str(&format!("  \"Style\": {}\r\n}}", self.style.write()));
        out
    }
}

fn read_monitors(value: &Value) -> Result<Option<Vec<Option<String>>>, Invalid> {
    let list = match value {
        Value::Null => return Ok(None),
        Value::Array(list) => list,
        _ => return Err(Invalid),
    };
    let names = list.iter().map(|name| match name {
        Value::Null => Ok(None),
        Value::Text(Some(name)) => Ok(Some(name.clone().into_owned())),
        _ => Err(Invalid),
    });
    names.collect::<Result<_, _>>().map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    // What .NET 9 answered for the same texts.
    #[test]
    fn styles_read_as_in_dotnet() {
        for (text, expected) in [
            ("Crab, ", Ok(2)),
            ("Crab ,Code", Ok(3)),
            ("1 ", Ok(1)),
            ("00002", Ok(2)),
            (",Crab", Err(Invalid)),
            ("Crab,,Code", Err(Invalid)),
            ("Crab,2", Err(Invalid)),
            ("1,1", Err(Invalid)),
            ("+", Err(Invalid)),
            ("+-1", Err(Invalid)),
            ("  ", Err(Invalid)),
            ("2147483648", Err(Invalid)),
        ] {
            let read = Style::read(&Value::Text(Some(text.into())));
            assert_eq!(read, expected.map(Style), "{text}");
        }
        assert_eq!(Style::read(&Value::Number("-0")), Ok(Style::SPARK));
        assert_eq!(Style::read(&Value::Number("1e0")), Err(Invalid));
    }

    #[cfg(feature = "online")]
    #[test]
    fn the_online_keys_round_trip_in_the_online_builds_order() {
        let json = Settings::default().to_json();
        let expected = "\"ShowUsageBars\": true,\r\n  \"UsageApiOptIn\": false,\r\n  \"UsageRefreshMinutes\": 5,\r\n  \"OpenChatTab\"";
        assert!(json.contains(expected), "{json}");
        let s = Settings::parse(
            r#"{"usageapioptin":true,"UsageRefreshMinutes":-0,"FetchUsageOnline":true}"#,
        )
        .unwrap();
        assert!(s.usage_api_opt_in);
        assert_eq!(s.usage_refresh_minutes, 0);
        assert_eq!(Settings::parse(&s.to_json()), Ok(s));
        for bad in ["5.0", "1e1", "\"5\"", "2147483648", "true"] {
            assert_eq!(
                Settings::parse(&format!(r#"{{"UsageRefreshMinutes":{bad}}}"#)),
                Err(Invalid),
                "{bad}"
            );
        }
        assert_eq!(Settings::parse(r#"{"UsageApiOptIn":1}"#), Err(Invalid));
    }
}
