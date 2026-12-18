//! One session's status, as the hooks write it.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::{Invalid, files, json, text};

/// Active states with no hook event for this long are reported as idle.
pub const STALE_ACTIVE_SECONDS: f64 = 900.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    /// idle, thinking, tool, permission, background or done
    pub state: String,
    pub label: String,
    pub tool: String,
    pub project: String,
    pub id: String,
    /// The session's name in Claude Code, "" until it has one; not from the hooks.
    pub title: String,
    pub transcript: String,
    pub started_at: f64,
    pub ts: f64,
    /// The session's Claude Code process, 0 when unknown.
    pub pid: i32,
    /// What a permission request is for: the tool name or the notification message.
    pub detail: String,
    /// Length of the turn that just finished.
    pub last_turn_seconds: f64,
    /// The T3 Code thread the session runs in, "" outside T3 Code.
    pub t3_thread: String,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            label: String::new(),
            tool: String::new(),
            project: String::new(),
            id: String::new(),
            title: String::new(),
            transcript: String::new(),
            started_at: 0.0,
            ts: 0.0,
            pid: 0,
            detail: String::new(),
            last_turn_seconds: 0.0,
            t3_thread: String::new(),
        }
    }
}

impl Session {
    pub fn parse(text: &str) -> Result<Self, Invalid> {
        let root = json::parse(text)?;
        let number = |key| -> Result<f64, Invalid> { Ok(root.number(key)?.unwrap_or(0.0)) };
        let mut state = root.text("state")?;
        if state.is_empty() {
            state = "idle".into();
        }
        Ok(Self {
            state,
            label: root.text("label")?,
            tool: root.text("tool")?,
            project: root.text("project")?,
            id: root.text("sessionId")?,
            title: String::new(),
            transcript: root.text("transcript")?,
            started_at: number("startedAt")?,
            ts: number("ts")?,
            pid: number("pid")? as i32,
            detail: root.text("detail")?,
            last_turn_seconds: number("lastTurnSeconds")?,
            t3_thread: root.text("t3Thread")?,
        })
    }

    /// The state to display: an active state with no event for [`STALE_ACTIVE_SECONDS`], or whose
    /// transcript ends with an interruption, is idle. What identifies the session is kept.
    pub fn effective(&self, now: f64) -> Self {
        if matches!(self.state.as_str(), "thinking" | "tool" | "permission")
            && (now - self.ts > STALE_ACTIVE_SECONDS
                || !self.transcript.is_empty() && ends_interrupted(&self.transcript))
        {
            return Self {
                project: self.project.clone(),
                id: self.id.clone(),
                transcript: self.transcript.clone(),
                ts: self.ts,
                pid: self.pid,
                ..Self::default()
            };
        }
        self.clone()
    }

    /// Whether the session has a conversation; None when its transcript isn't known.
    pub fn has_conversation(&self) -> Option<bool> {
        (!self.transcript.is_empty()).then(|| Path::new(&self.transcript).is_file())
    }
}

// Claude Code's own text block. The same words quoted in a prompt or a tool result don't match:
// there the key's quotes are escaped or the text doesn't start the value.
const INTERRUPTION: &str = "\"text\":\"[Request interrupted by user";

fn ends_interrupted(transcript: &str) -> bool {
    tail(transcript).is_ok_and(|tail| {
        tail.rsplit('\n')
            .map(str::trim)
            .find(|line| !line.is_empty())
            .is_some_and(|line| text::contains_ascii(line, INTERRUPTION))
    })
}

fn tail(path: &str) -> io::Result<String> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(8192);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(text::decode(&bytes))
}

/// Reads state.json, parsing it again only when it changes.
pub struct StateStore {
    path: PathBuf,
    sessions: PathBuf,
    written: Option<SystemTime>,
    current: Session,
}

impl StateStore {
    pub fn new(data: &Path) -> Self {
        Self {
            path: data.join("state.json"),
            sessions: data.join("sessions.d"),
            written: None,
            current: Session::default(),
        }
    }

    pub fn poll(&mut self, now: f64) -> Session {
        let written = files::written(&self.path);
        if written.is_some()
            && written != self.written
            && let Ok(text) = files::read_text(&self.path)
            && let Ok(state) = Session::parse(&text)
        {
            self.current = state;
            self.written = written; // only after a successful read, so a failed one retries
        }
        self.current.effective(now)
    }

    /// Number of active sessions: one file each under sessions.d.
    pub fn session_count(&self) -> usize {
        files::files_in(&self.sessions).len()
    }
}
