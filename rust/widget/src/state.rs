//! Prototype only: just enough of the session files to drive the pill. Phase 3's logic crate
//! replaces it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Default)]
pub struct Session {
    pub state: String,
    pub label: String,
    pub started_at: f64,
    ts: f64,
}

pub struct Sessions {
    dir: PathBuf,
    cache: HashMap<PathBuf, (SystemTime, Session)>,
}

impl Sessions {
    pub fn new(data: &Path) -> Self {
        Self {
            dir: data.join("sessions.d"),
            cache: HashMap::new(),
        }
    }

    /// The session that most needs attention, the latest one when several do.
    pub fn poll(&mut self) -> Session {
        let mut seen = HashMap::new();
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let Ok(written) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            let old = self.cache.remove(&path);
            let current = match old {
                Some(c) if c.0 == written => Some(c),
                old => read(&path).map(|s| (written, s)).or(old),
            };
            if let Some(c) = current {
                seen.insert(path, c);
            }
        }
        self.cache = seen;
        let rank = |s: &Session| match s.state.as_str() {
            "permission" => 4,
            "thinking" | "tool" => 3,
            "background" => 2,
            "done" => 1,
            _ => 0,
        };
        self.cache
            .values()
            .map(|(_, s)| s)
            .max_by(|a, b| rank(a).cmp(&rank(b)).then(a.ts.total_cmp(&b.ts)))
            .cloned()
            .unwrap_or_default()
    }
}

fn read(path: &Path) -> Option<Session> {
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let text = |key: &str| json[key].as_str().unwrap_or_default().to_owned();
    let number = |key: &str| json[key].as_f64().unwrap_or_default();
    Some(Session {
        state: text("state"),
        label: text("label"),
        started_at: number("startedAt"),
        ts: number("ts"),
    })
}

/// Whether the saved settings choose the crab.
pub fn crab_style(data: &Path) -> bool {
    std::fs::read(data.join("win-settings.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .is_some_and(|v| v["Style"] == "Crab")
}

/// "42s", "3m 12s", "1h 05m".
pub fn duration(seconds: f64) -> String {
    let s = (seconds as i32).max(0);
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}h {:02}m", s / 3600, s % 3600 / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_compact() {
        let cases = [
            (0.0, "0s"),
            (-5.0, "0s"),
            (59.9, "59s"),
            (60.0, "1m 0s"),
            (3900.0, "1h 05m"),
        ];
        for (seconds, expected) in cases {
            assert_eq!(duration(seconds), expected);
        }
    }
}
