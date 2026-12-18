//! All sessions: reading them, which one leads, their names, order and wording.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::state::Session;
use crate::text::{fold, rfind_ascii, strip_end_ascii};
use crate::{Invalid, files, json};

/// Quiet sessions with no event for this long are leftovers of crashed ones, and hidden.
pub const LEFTOVER_SECONDS: f64 = 12.0 * 3600.0;

struct Entry {
    written: SystemTime,
    session: Session,
    order: u64,
}

#[derive(Default)]
struct Title {
    written: Option<SystemTime>,
    session: String,
    title: String,
}

/// Reads sessions.d, one JSON file per session, parsing a file only when it changes. Sessions
/// come in the order they were first seen, so their dots keep their places. See SessionStore in
/// src/Sessions.cs for what is hidden and why.
pub struct SessionStore {
    dir: PathBuf,
    records: PathBuf,
    cache: HashMap<String, Entry>,
    titles: HashMap<i32, Title>,
    order: u64,
}

impl SessionStore {
    /// `data`: the status-bar folder. Claude Code's own session records are in the folder beside it.
    pub fn new(data: &Path) -> Self {
        Self {
            dir: data.join("sessions.d"),
            records: data.with_file_name("sessions"),
            cache: HashMap::new(),
            titles: HashMap::new(),
            order: 0,
        }
    }

    /// Whether the last poll found any session status, shown or hidden.
    pub fn any_tracked(&self) -> bool {
        !self.cache.is_empty()
    }

    /// `gone`: whether a session's recorded process has exited, or its id is another program's now.
    pub fn poll(&mut self, now: f64, gone: impl Fn(i32) -> bool) -> Vec<Session> {
        let found: Vec<(String, PathBuf)> = files::files_in(&self.dir)
            .into_iter()
            .map(|path| (fold(&path.to_string_lossy()), path))
            .collect();
        let present: HashSet<&str> = found.iter().map(|(key, _)| key.as_str()).collect();
        self.cache.retain(|key, _| present.contains(key.as_str()));

        for (key, path) in &found {
            self.refresh(key, path);
            // A crash, a killed terminal, or a hook that finished after SessionEnd leaves the file
            // of a session that no longer runs. Remove it, as SessionEnd would have.
            if let Some(entry) = self.cache.get(key)
                && entry.session.pid > 0
                && gone(entry.session.pid)
            {
                let _ = fs::remove_file(path);
                self.cache.remove(key);
            }
        }

        let mut entries: Vec<&Entry> = self.cache.values().collect();
        entries.sort_by_key(|e| e.order);
        let mut shown: Vec<Session> = entries
            .into_iter()
            .map(|e| e.session.effective(now))
            .filter(|s| {
                let quiet = matches!(s.state.as_str(), "idle" | "done" | "background");
                !(quiet && now - s.ts > LEFTOVER_SECONDS)
            })
            // Spare sessions the editor extension starts: there is nothing to open in one.
            .filter(|s| !(s.state == "idle" && s.has_conversation() == Some(false)))
            .collect();
        for s in &mut shown {
            s.title = self.title(s);
        }
        shown
    }

    fn refresh(&mut self, key: &str, path: &Path) {
        if strip_end_ascii(key, ".tmp").is_some() {
            return;
        }
        let Some(written) = files::written(path) else {
            return;
        };
        let cached = self.cache.get_mut(key);
        if cached.as_ref().is_some_and(|c| c.written == written) {
            return;
        }
        // Nothing from an empty, partial or unreadable file: keep what we had, retry next poll.
        let Some(session) = read(path) else {
            return;
        };
        if let Some(entry) = cached {
            entry.written = written;
            entry.session = session;
            return;
        }
        let entry = Entry {
            written,
            session,
            order: self.order,
        };
        self.order += 1;
        self.cache.insert(key.to_owned(), entry);
    }

    /// The name Claude Code or the user gave the session, from sessions/<pid>.json. That file is
    /// internal to Claude Code, so anything unexpected means no name.
    fn title(&mut self, s: &Session) -> String {
        if s.pid <= 0 {
            return String::new();
        }
        let known = self.titles.entry(s.pid).or_default();
        let path = self.records.join(format!("{}.json", s.pid));
        let written = files::written(&path);
        if written.is_some()
            && written != known.written
            // On an error it is being written: keep what we had and retry next poll.
            && let Ok(title) = read_title(&path, written)
        {
            *known = title;
        }
        // One process can move on to another session (/clear), and process ids are reused.
        if known.session == s.id {
            known.title.clone()
        } else {
            String::new()
        }
    }
}

fn read(path: &Path) -> Option<Session> {
    let text = files::read_text(path).ok()?;
    if text.trim().is_empty() {
        return None;
    }
    let mut session = Session::parse(&text).ok()?;
    session.id = path.file_name()?.to_string_lossy().into_owned();
    Some(session)
}

fn read_title(path: &Path, written: Option<SystemTime>) -> Result<Title, Invalid> {
    let text = files::read_text(path)?;
    let root = json::parse(&text)?;
    // A "derived" name is a placeholder made from the folder name ("my-project-ee").
    let derived = root.text("nameSource")? == "derived";
    let title = if derived {
        String::new()
    } else {
        root.text("name")?.trim().to_owned()
    };
    Ok(Title {
        written,
        session: root.text("sessionId")?,
        title,
    })
}

/// How much a state needs attention.
pub fn rank(state: &str) -> u8 {
    match state {
        "permission" => 4,
        "thinking" | "tool" => 3,
        "background" => 2,
        "done" => 1,
        _ => 0,
    }
}

/// The session the icon, label and timer follow: the one that most needs attention. The current
/// one keeps its place while it is still in the highest class, so a session that starts working
/// later doesn't take over.
pub fn focus<'a>(sessions: &'a [Session], current: Option<&str>) -> Option<&'a Session> {
    let top = sessions.iter().map(|s| rank(&s.state)).max()?;
    let current = sessions.iter().find(|s| Some(s.id.as_str()) == current);
    current.filter(|s| rank(&s.state) == top).or_else(|| {
        sessions
            .iter()
            .filter(|s| rank(&s.state) == top)
            .reduce(|best, s| if s.ts > best.ts { s } else { best })
    })
}

/// Display name by session id: Claude Code's name, else the project; numbered when shared.
pub fn names(sessions: &[Session]) -> HashMap<String, String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut names = HashMap::new();
    for s in sessions {
        let name = [&s.title, &s.project]
            .into_iter()
            .find(|name| !name.trim().is_empty())
            .map_or("Claude", String::as_str);
        let n = counts.entry(fold(name)).or_default();
        *n += 1;
        let name = match *n {
            1 => name.to_owned(),
            n => format!("{name} · {n}"),
        };
        names.insert(s.id.clone(), name);
    }
    names
}

/// The panel's order: each project's sessions together, the most recently active project and
/// session first.
pub fn by_project(sessions: &[Session]) -> Vec<&Session> {
    let mut recent: Vec<&Session> = sessions.iter().collect();
    recent.sort_by(|a, b| b.ts.partial_cmp(&a.ts).unwrap_or(Ordering::Equal));
    let mut groups: Vec<(String, Vec<&Session>)> = Vec::new();
    for s in recent {
        let project = fold(&s.project);
        match groups.iter_mut().find(|(key, _)| *key == project) {
            Some((_, group)) => group.push(s),
            None => groups.push((project, vec![s])),
        }
    }
    groups.into_iter().flat_map(|(_, group)| group).collect()
}

pub fn status(s: &Session) -> String {
    let label_or = |other: &str| match s.label.as_str() {
        "" => other.to_owned(),
        label => label.to_owned(),
    };
    match s.state.as_str() {
        "thinking" => "Thinking…".into(),
        "tool" => label_or("Working…"),
        "permission" if s.detail.is_empty() => "Awaiting permission".into(),
        "permission" => format!("Awaiting permission · {}", permission_subject(&s.detail)),
        "background" => label_or("Background tasks"),
        "done" => "Done".into(),
        _ => "Idle".into(),
    }
}

/// The project to show beside the session's name; "" when the name already is the project.
pub fn project(s: &Session) -> &str {
    if s.title.trim().is_empty() {
        ""
    } else {
        &s.project
    }
}

/// What a permission request is for, short: the tool name as recorded, or the tool from a
/// message ("Claude needs your permission to use Bash").
pub fn permission_subject(detail: &str) -> &str {
    const MARKER: &str = " use ";
    match rfind_ascii(detail, MARKER) {
        Some(at) => detail[at + MARKER.len()..].trim().trim_end_matches('.'),
        None => detail.trim(),
    }
}

/// How long a working session has been at it, how long ago a quiet one was last active, or "".
pub fn time(s: &Session, now: f64) -> String {
    match s.state.as_str() {
        "thinking" | "tool" | "background" if s.started_at > 0.0 => duration(now - s.started_at),
        "thinking" | "tool" | "background" | "permission" => String::new(),
        _ if s.ts > 0.0 => match now - s.ts {
            ago if ago < 60.0 => "now".into(),
            ago if ago < 3600.0 => format!("{}m", ago as i32 / 60),
            ago => format!("{}h", ago as i32 / 3600),
        },
        _ => String::new(),
    }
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
