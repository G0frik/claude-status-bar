//! The JSON fixtures of rust/oracle/Program.cs, read and applied the same way. A malformed
//! fixture panics: it is a mistake in a test, not input.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use status_core::json::{Name, Value, quote};
use status_core::state::Session;

pub fn list<'v>(v: &'v Value, key: &str) -> &'v [Value<'v>] {
    v.get(key).expect("an object").map_or(&[], items)
}

pub fn items<'v>(v: &'v Value) -> &'v [Value<'v>] {
    match v {
        Value::Array(items) => items,
        _ => panic!("expected a list, got {v:?}"),
    }
}

fn properties<'v>(v: &'v Value, key: &str) -> impl Iterator<Item = (&'v str, &'v Value<'v>)> {
    let all = match v.get(key).expect("an object") {
        None => &[][..],
        Some(Value::Object(all)) => all,
        Some(other) => panic!("expected an object, got {other:?}"),
    };
    all.iter().map(|(name, value)| match name {
        Name::Good(name) => (name.as_ref(), value),
        Name::Broken(raw) => panic!("a broken name: {raw}"),
    })
}

pub fn text<'v>(v: &'v Value) -> &'v str {
    match v {
        Value::Text(Some(text)) => text,
        _ => panic!("expected a string, got {v:?}"),
    }
}

/// A string property; None when it is missing or null.
pub fn string<'v>(v: &'v Value, key: &str) -> Option<&'v str> {
    match v.get(key).expect("an object") {
        None | Some(Value::Null) => None,
        Some(v) => Some(text(v)),
    }
}

pub fn float(v: &Value) -> f64 {
    v.as_f64().expect("a number")
}

pub fn number(v: &Value, key: &str) -> f64 {
    v.get(key).expect("an object").map_or(0.0, float)
}

pub fn flag(v: &Value, key: &str) -> bool {
    v.get(key) == Ok(Some(&Value::Bool(true)))
}

pub fn window(v: &Value) -> Option<status_core::usage::Window> {
    let [percent, resets_at] = match v {
        Value::Null => return None,
        v => [float(&items(v)[0]), float(&items(v)[1])],
    };
    Some(status_core::usage::Window { percent, resets_at })
}

pub fn session(v: &Value) -> Session {
    let text = |key| string(v, key).unwrap_or_default().to_owned();
    Session {
        state: string(v, "state").unwrap_or("idle").to_owned(),
        label: text("label"),
        tool: text("tool"),
        project: text("project"),
        id: text("sessionId"),
        title: text("title"),
        transcript: text("transcript"),
        started_at: number(v, "startedAt"),
        ts: number(v, "ts"),
        pid: number(v, "pid") as i32,
        detail: text("detail"),
        last_turn_seconds: number(v, "lastTurnSeconds"),
        t3_thread: text("t3Thread"),
    }
}

pub fn sessions(v: &Value) -> Vec<Session> {
    items(v).iter().map(session).collect()
}

/// The throwaway user folder of one run.
pub struct Home(PathBuf);

impl Home {
    pub fn create() -> Self {
        let started = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
        let name = format!("rust-{}-{}", std::process::id(), started.as_nanos());
        let home = Self(std::env::temp_dir().join("csb-oracle").join(name));
        fs::create_dir_all(home.data()).expect("a folder for the fixture");
        home
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn data(&self) -> PathBuf {
        self.0.join(".claude\\statusbar")
    }

    pub fn with_slashes(&self) -> String {
        self.0.to_string_lossy().replace('\\', "/")
    }

    pub fn hide(&self, text: &str) -> String {
        text.replace(&*self.0.to_string_lossy(), "{dir}")
            .replace(&self.with_slashes(), "{dir}")
    }

    fn full(&self, relative: &str) -> PathBuf {
        self.0.join(relative.replace('/', "\\"))
    }

    /// Run `after` for each step, once its file changes are made. A file written in step n gets
    /// its own write time unless one is given.
    pub fn steps(&self, input: &Value, mut after: impl FnMut(&Value)) {
        for (index, step) in list(input, "steps").iter().enumerate() {
            self.apply(step, index).expect("the step's file changes");
            after(step);
        }
    }

    fn apply(&self, step: &Value, index: usize) -> std::io::Result<()> {
        for path in list(step, "delete") {
            let _ = fs::remove_file(self.full(text(path)));
        }
        for path in list(step, "rmdir") {
            fs::remove_dir_all(self.full(text(path)))?;
        }
        for path in list(step, "mkdir") {
            fs::create_dir_all(self.full(text(path)))?;
        }
        for (path, content) in properties(step, "write") {
            let full = self.full(path);
            fs::create_dir_all(full.parent().expect("a file in a folder"))?;
            match string_or_base64(content) {
                Ok(text) => fs::write(&full, text)?,
                Err(bytes) => fs::write(&full, bytes)?,
            }
            set_written(&full, 1_700_000_000.0 + index as f64)?;
        }
        for (path, at) in properties(step, "mtime") {
            set_written(&self.full(path), float(at))?;
        }
        Ok(())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn set_written(path: &Path, unix_seconds: f64) -> std::io::Result<()> {
    let time = SystemTime::UNIX_EPOCH + Duration::from_secs_f64(unix_seconds);
    fs::File::options()
        .write(true)
        .open(path)?
        .set_modified(time)
}

fn string_or_base64<'v>(v: &'v Value) -> Result<&'v str, Vec<u8>> {
    match v {
        Value::Object(_) => Err(base64(string(v, "b64").expect("b64"))),
        v => Ok(text(v)),
    }
}

fn base64(text: &str) -> Vec<u8> {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut bits, mut count, mut bytes) = (0u32, 0, Vec::new());
    for c in text.bytes().filter(|c| *c != b'=') {
        let value = alphabet.iter().position(|a| *a == c).expect("base64");
        bits = bits << 6 | value as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    bytes
}

/// `[a,b]` from texts that are JSON already.
pub fn array(items: impl IntoIterator<Item = String>) -> String {
    let items: Vec<String> = items.into_iter().collect();
    format!("[{}]", items.join(","))
}

pub fn quoted(text: Option<&str>) -> String {
    text.map_or("null".into(), quote)
}
