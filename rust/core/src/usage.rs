//! Plan usage limits: reading usage.json, and keeping it current from the copy Claude Code caches.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::date::parse_date;
use crate::json::{self, Value, number, quote};
use crate::{Invalid, files};

/// One limit: percent used (0 to 100) and when it resets (unix seconds, 0 if unknown).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Window {
    pub percent: f64,
    pub resets_at: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Limits {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    /// Who wrote usage.json: "api", "cache" or "statusline".
    pub source: String,
    /// When the values were measured (unix seconds).
    pub updated_at: f64,
}

impl Limits {
    pub fn has_data(&self) -> bool {
        self.five_hour.is_some() || self.seven_day.is_some()
    }

    fn parse(text: &str) -> Result<Self, Invalid> {
        let root = json::parse(text)?;
        let window = |key| -> Result<Option<Window>, Invalid> {
            let Some(w @ Value::Object(_)) = root.get(key)? else {
                return Ok(None);
            };
            let resets_at = w.number("resetsAt")?.unwrap_or(0.0);
            Ok(w.number("pct")?.map(|percent| Window {
                percent: percent.clamp(0.0, 100.0),
                resets_at,
            }))
        };
        Ok(Self {
            five_hour: window("fiveHour")?,
            seven_day: window("sevenDay")?,
            source: root.text("source")?,
            updated_at: root.number("ts")?.unwrap_or(0.0),
        })
    }
}

/// Reads usage.json, parsing it again only when it changes. A limit whose reset time has passed
/// is reported as empty, since Claude Code stops sending it.
pub struct UsageStore {
    path: PathBuf,
    written: Option<SystemTime>,
    current: Limits,
}

impl UsageStore {
    pub fn new(data: &Path) -> Self {
        Self {
            path: data.join("usage.json"),
            written: None,
            current: Limits::default(),
        }
    }

    pub fn poll(&mut self, now: f64) -> Limits {
        let written = files::written(&self.path);
        if written.is_none() {
            self.written = None;
            self.current = Limits::default();
        } else if written != self.written
            && let Ok(text) = files::read_text(&self.path)
            && let Ok(limits) = Limits::parse(&text)
        {
            self.current = limits;
            self.written = written; // only after a successful read, so a failed one retries
        }
        let effective = |w: Window| {
            let passed = w.resets_at > 0.0 && w.resets_at <= now;
            if passed { Window::default() } else { w }
        };
        Limits {
            five_hour: self.current.five_hour.map(effective),
            seven_day: self.current.seven_day.map(effective),
            ..self.current.clone()
        }
    }
}

/// The five-hour and weekly limits of a usage response.
pub type Response = [Option<Window>; 2];

/// Map a usage response to the two limits; None when it has neither.
pub fn parse_response(root: &Value) -> Result<Option<Response>, Invalid> {
    if !matches!(root, Value::Object(_)) {
        return Ok(None);
    }
    let windows = [
        response_window(root, "five_hour")?,
        response_window(root, "seven_day")?,
    ];
    Ok(windows.iter().any(Option::is_some).then_some(windows))
}

fn response_window(root: &Value, key: &str) -> Result<Option<Window>, Invalid> {
    let Some(w @ Value::Object(_)) = root.get(key)? else {
        return Ok(None);
    };
    let Some(percent) = w.number("utilization")? else {
        return Ok(None);
    };
    let resets_at = match w.get("resets_at")? {
        // "…:59.55" becomes ":00", as the statusLine reports it.
        Some(Value::Text(text)) => parse_date(text.as_deref().ok_or(Invalid)?)
            .map_or(0.0, |ms| (ms as f64 / 1000.0).round_ties_even()),
        other => other.and_then(Value::as_f64).unwrap_or(0.0),
    };
    Ok(Some(Window {
        percent: percent.clamp(0.0, 100.0),
        resets_at,
    }))
}

/// usage.json as every usage source writes it: unchanged values are skipped, the file is replaced
/// atomically. What happened comes back as a line for the usage log.
pub struct UsageFile {
    path: PathBuf,
    decimal_point: String,
    last_status: String,
}

impl UsageFile {
    /// `decimal_point`: the user's, for the log.
    pub fn new(data: &Path, decimal_point: String) -> Self {
        Self {
            path: data.join("usage.json"),
            decimal_point,
            last_status: String::new(),
        }
    }

    /// When the current values were measured (unix seconds), 0 if unknown.
    pub fn timestamp(&self) -> f64 {
        files::read_text(&self.path)
            .ok()
            .and_then(|text| json::parse(&text).ok()?.number("ts").ok()?)
            .unwrap_or(0.0)
    }

    /// `ts`: when the values were measured.
    pub fn write(
        &self,
        [five_hour, seven_day]: Response,
        source: &str,
        ts: i64,
    ) -> Result<Option<String>, Invalid> {
        let (five_json, seven_json) = (window_json(five_hour)?, window_json(seven_day)?);
        if self.holds(&five_json, &seven_json) == Ok(true) {
            return Ok(None);
        }
        let source_json = quote(source);
        files::write_atomically(
            &self.path,
            &format!(
                "{{\"fiveHour\":{five_json},\"sevenDay\":{seven_json},\"source\":{source_json},\"ts\":{ts}}}"
            ),
        )?;
        let percent = |w: Option<Window>| {
            w.map_or("-".to_owned(), |w| {
                tenths(w.percent).replace('.', &self.decimal_point) + "%"
            })
        };
        Ok(Some(format!(
            "{source:<10} wrote usage.json  5h={}  7d={}",
            percent(five_hour),
            percent(seven_day)
        )))
    }

    fn holds(&self, five_hour: &str, seven_day: &str) -> Result<bool, Invalid> {
        let text = files::read_text(&self.path)?;
        let root = json::parse(&text)?;
        let same = |key, expected: &str| -> Result<bool, Invalid> {
            let mut old = String::new();
            root.get(key)?.unwrap_or(&Value::Null).write(&mut old);
            Ok(old == expected)
        };
        Ok(same("fiveHour", five_hour)? && same("sevenDay", seven_day)?)
    }

    /// A source's outcome as a log line, only when it differs from the last one.
    pub fn status(&mut self, source: &str, status: &str) -> Option<String> {
        let line = format!("{source:<10} {status}");
        if line == self.last_status {
            return None;
        }
        self.last_status.clone_from(&line);
        Some(line)
    }
}

fn window_json(window: Option<Window>) -> Result<String, Invalid> {
    let Some(w) = window else {
        return Ok("null".into());
    };
    // JSON has no infinity, so the original can't write one.
    if !w.resets_at.is_finite() {
        return Err(Invalid);
    }
    let (pct, resets_at) = (number(w.percent), number(w.resets_at));
    Ok(format!("{{\"pct\":{pct},\"resetsAt\":{resets_at}}}"))
}

/// .NET's "0.#" for a percentage: at most one decimal, rounded half up from its first 15 digits.
fn tenths(x: f64) -> String {
    let fifteen: f64 = format!("{:.14e}", x.abs()).parse().unwrap_or(x);
    // Back through the shortest text, so that 0.35 has a 5 to round up and not 0.34999….
    let text = fifteen.to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let digit = |at: usize| u64::from(fraction.as_bytes().get(at).map_or(0, |b| b - b'0'));
    let tenths = whole.parse().unwrap_or(0) * 10 + digit(0) + u64::from(digit(1) >= 5);
    let sign = if x.is_sign_negative() { "-" } else { "" };
    match tenths % 10 {
        0 => format!("{sign}{}", tenths / 10),
        tenth => format!("{sign}{}.{tenth}", tenths / 10),
    }
}

/// Keeps usage.json current for clients that never run the statusLine command, from the usage
/// response Claude Code caches in ~/.claude.json. Of that file only `cachedUsageUtilization` is used.
pub struct Updater {
    claude_json: PathBuf,
    output: UsageFile,
    written: Option<SystemTime>,
    #[cfg(feature = "online")]
    online: Online,
}

/// When the online build asks the usage endpoint next (unix seconds; 0 asks on the next tick),
/// and how many asks in a row failed, for the backoff.
#[cfg(feature = "online")]
#[derive(Default)]
struct Online {
    next: f64,
    fetched_once: bool,
    failures: u32,
}

/// What the usage endpoint answered, as the online build's request saw it.
#[cfg(feature = "online")]
#[derive(Debug)]
pub enum Reply {
    /// No usable sign-in token: nothing was sent.
    NoToken,
    /// An answer other than 2xx: its status code, and Retry-After when given in seconds.
    Refused(u16, Option<f64>),
    Body(String),
    /// No answer, or one too large; the reason never holds the token.
    Failed(String),
}

/// Claude Code's claude.ai sign-in token from its credentials file, unless expired. Only
/// claudeAiOauth.accessToken and expiresAt are read. It is never refreshed: that would rotate
/// Claude Code's own login.
#[cfg(feature = "online")]
pub fn access_token(credentials: &str, now_ms: f64) -> Option<String> {
    let root = json::parse(credentials).ok()?;
    let oauth = root.get("claudeAiOauth").ok()??;
    let Some(Value::Text(Some(token))) = oauth.get("accessToken").ok()? else {
        return None;
    };
    let expired = oauth
        .number("expiresAt")
        .ok()?
        .is_some_and(|at| at <= now_ms);
    (!expired).then(|| token.clone().into_owned())
}

/// Seconds between asks: the setting in minutes, from 1 to 60.
#[cfg(feature = "online")]
fn interval(minutes: i32) -> f64 {
    f64::from(minutes.clamp(1, 60)) * 60.0
}

impl Updater {
    /// `home`: the folder holding .claude.json.
    pub fn new(home: &Path, output: UsageFile) -> Self {
        Self {
            claude_json: home.join(".claude.json"),
            output,
            written: None,
            #[cfg(feature = "online")]
            online: Online::default(),
        }
    }

    /// Ask the endpoint on the next tick (after a settings change).
    #[cfg(feature = "online")]
    pub fn refresh(&mut self) {
        self.online.next = 0.0;
    }

    /// The online build's tick: the cache, then the endpoint, which is asked every `minutes`
    /// while Claude Code is active and for one interval after, never while idle. The flag says
    /// a request is due now; its reply goes to [`Self::fetched`].
    #[cfg(feature = "online")]
    pub fn tick_online(
        &mut self,
        opt_in: bool,
        minutes: i32,
        state: &crate::state::Session,
        now: f64,
    ) -> (Vec<String>, bool) {
        let mut lines: Vec<String> = self.read_cache().ok().flatten().into_iter().collect();
        if !opt_in {
            lines.extend(self.output.status(
                "cache",
                "usage API off; using Claude Code's cached usage in ~/.claude.json and the terminal statusLine",
            ));
            return (lines, false);
        }
        if now < self.online.next {
            return (lines, false);
        }
        // Active while a turn runs, and for an interval plus a minute after the last hook event,
        // so the ask that follows a turn still happens.
        let active = matches!(state.state.as_str(), "thinking" | "tool" | "permission")
            || now - state.ts < interval(minutes) + 60.0;
        if self.online.fetched_once && !active {
            lines.extend(
                self.output
                    .status("api", "idle: paused until Claude Code is active"),
            );
            return (lines, false);
        }
        self.online.fetched_once = true;
        (lines, true)
    }

    /// Act on the endpoint's reply: write usage.json, or back off. Returns lines for the usage log.
    #[cfg(feature = "online")]
    pub fn fetched(&mut self, reply: Reply, minutes: i32, now: f64) -> Vec<String> {
        let interval = interval(minutes);
        let body = match reply {
            Reply::NoToken => {
                self.online.next = now + interval;
                let status = "skipped: no valid claude.ai sign-in token (not signed in, or expired until Claude Code refreshes it)";
                return self.output.status("api", status).into_iter().collect();
            }
            Reply::Refused(code, retry_after) => {
                let reason = match code {
                    429 => "rate limited (429)".to_owned(),
                    300..400 => format!("redirect refused ({code})"),
                    _ => format!("HTTP {code}"),
                };
                return self.backoff(&reason, retry_after, interval, now);
            }
            Reply::Failed(error) => {
                return self.backoff(&format!("error: {error}"), None, interval, now);
            }
            Reply::Body(body) => body,
        };
        let Ok(root) = json::parse(&body) else {
            return self.backoff("error: the response is not JSON", None, interval, now);
        };
        let Some(windows) = parse_response(&root).ok().flatten() else {
            return self.backoff("unrecognized response", None, interval, now);
        };
        self.online.failures = 0;
        self.online.next = now + interval;
        let minutes = interval / 60.0;
        let status = format!("ok, refreshing every {minutes} min while Claude Code is active");
        let mut lines: Vec<String> = self.output.status("api", &status).into_iter().collect();
        lines.extend(self.output.write(windows, "api", now as i64).ok().flatten());
        lines
    }

    // Wait interval × 2^failures (at least Retry-After, at most 30 minutes) before the next ask.
    #[cfg(feature = "online")]
    fn backoff(
        &mut self,
        reason: &str,
        retry_after: Option<f64>,
        interval: f64,
        now: f64,
    ) -> Vec<String> {
        self.online.failures += 1;
        let mut wait = interval * f64::from(1u32 << self.online.failures.min(5));
        if let Some(retry_after) = retry_after.filter(|&r| r > wait) {
            wait = retry_after;
        }
        let wait = wait.min(30.0 * 60.0);
        self.online.next = now + wait;
        let status = format!("{reason}, next try in {} min", (wait / 60.0).round());
        self.output.status("api", &status).into_iter().collect()
    }

    /// Due every 15 s; cheap, as it mostly checks a file's time. Returns lines for the usage log.
    pub fn tick(&mut self) -> Vec<String> {
        // An error means Claude Code is writing the file: try again next tick.
        let wrote = self.read_cache().ok().flatten();
        let status = self.output.status(
            "cache",
            "using Claude Code's cached usage in ~/.claude.json and the terminal statusLine",
        );
        wrote.into_iter().chain(status).collect()
    }

    fn read_cache(&mut self) -> Result<Option<String>, Invalid> {
        let written = files::written(&self.claude_json);
        if written.is_none() || written == self.written {
            return Ok(None);
        }
        let text = files::read_text(&self.claude_json)?;
        let root = json::parse(&text)?;
        self.written = written; // only after a successful read, so a failed one retries
        let Some(cache) = root.get("cachedUsageUtilization")? else {
            return Ok(None);
        };
        let Some(fetched_ms) = cache.number("fetchedAtMs")? else {
            return Ok(None);
        };
        let Some(utilization) = cache.get("utilization")? else {
            return Ok(None);
        };
        let Some(windows) = parse_response(utilization)? else {
            return Ok(None);
        };
        let fetched_at = (fetched_ms / 1000.0) as i64;
        if fetched_at as f64 <= self.output.timestamp() {
            return Ok(None);
        }
        self.output.write(windows, "cache", fetched_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // What .NET 9 printed for the same numbers.
    #[test]
    fn percentages_round_as_in_dotnet() {
        for (x, expected) in [
            (-0.0, "-0"),
            (0.04, "0"),
            (0.05, "0.1"),
            (0.15, "0.2"),
            (0.45, "0.5"),
            (2.675, "2.7"),
            (12.45, "12.5"),
            (99.95, "100"),
            (1e-7, "0"),
        ] {
            assert_eq!(tenths(x), expected);
        }
    }

    #[cfg(feature = "online")]
    #[test]
    fn the_online_fetch_runs_on_schedule_and_backs_off() {
        use crate::state::Session;
        let dir = std::env::temp_dir().join(format!("status-core-online-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut updater = Updater::new(&dir, UsageFile::new(&dir, ".".into()));
        let (t, minutes) = (1_000_000.0, 5);
        let busy = Session {
            state: "thinking".into(),
            ts: t,
            ..Session::default()
        };
        let idle = Session {
            ts: t - 3600.0,
            ..Session::default()
        };

        let (lines, due) = updater.tick_online(false, minutes, &busy, t);
        assert!(!due);
        assert!(lines[0].starts_with("cache      usage API off"));

        // The first ask happens even while idle; then only while Claude Code is active.
        assert!(updater.tick_online(true, minutes, &idle, t).1);
        let body = r#"{"five_hour":{"utilization":31,"resets_at":"2026-10-15T20:00:00Z"},"seven_day":{"utilization":24,"resets_at":null}}"#;
        let lines = updater.fetched(Reply::Body(body.into()), minutes, t);
        assert_eq!(
            lines[0],
            "api        ok, refreshing every 5 min while Claude Code is active"
        );
        assert_eq!(lines[1], "api        wrote usage.json  5h=31%  7d=24%");
        let written = std::fs::read_to_string(dir.join("usage.json")).unwrap();
        assert!(
            written.contains(r#""source":"api","ts":1000000"#),
            "{written}"
        );
        assert!(!updater.tick_online(true, minutes, &busy, t + 299.0).1);
        let (lines, due) = updater.tick_online(true, minutes, &idle, t + 300.0);
        assert!(!due);
        assert_eq!(
            lines,
            ["api        idle: paused until Claude Code is active"]
        );
        assert!(updater.tick_online(true, minutes, &busy, t + 300.0).1);

        // Twice the wait after each failure, at least Retry-After, at most 30 minutes.
        let fail = |u: &mut Updater, reply, at| u.fetched(reply, minutes, at).join("|");
        assert_eq!(
            fail(&mut updater, Reply::Refused(429, None), t),
            "api        rate limited (429), next try in 10 min"
        );
        assert_eq!(
            fail(&mut updater, Reply::Refused(302, None), t),
            "api        redirect refused (302), next try in 20 min"
        );
        assert_eq!(
            fail(&mut updater, Reply::Refused(401, Some(90.0)), t),
            "api        HTTP 401, next try in 30 min"
        );
        assert_eq!(
            fail(&mut updater, Reply::Body("{}".into()), t),
            "api        unrecognized response, next try in 30 min"
        );
        assert_eq!(
            fail(&mut updater, Reply::Failed("timed out".into()), t),
            "api        error: timed out, next try in 30 min"
        );
        assert!(!updater.tick_online(true, minutes, &busy, t + 1799.0).1);
        updater.refresh();
        assert!(updater.tick_online(true, minutes, &busy, t + 1.0).1);
        // A success resets the backoff.
        updater.fetched(Reply::Body(body.into()), minutes, t);
        assert_eq!(
            fail(&mut updater, Reply::Refused(500, Some(1500.0)), t),
            "api        HTTP 500, next try in 25 min"
        );
        assert_eq!(
            fail(&mut updater, Reply::NoToken, t),
            "api        skipped: no valid claude.ai sign-in token (not signed in, or expired until Claude Code refreshes it)"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(feature = "online")]
    #[test]
    fn only_an_unexpired_token_is_used() {
        let file = |expires: &str| {
            format!(
                r#"{{"claudeAiOauth":{{"accessToken":"tok","refreshToken":"r","expiresAt":{expires}}}}}"#
            )
        };
        assert_eq!(access_token(&file("2000"), 1999.0).as_deref(), Some("tok"));
        assert_eq!(access_token(&file("2000"), 2000.0), None);
        assert_eq!(access_token(&file("null"), 1e15).as_deref(), Some("tok"));
        assert_eq!(
            access_token(r#"{"claudeAiOauth":{"accessToken":1}}"#, 0.0),
            None
        );
        assert_eq!(access_token("{}", 0.0), None);
        assert_eq!(access_token("not json", 0.0), None);
    }
}
