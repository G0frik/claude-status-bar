//! Whether a click can also switch the editor to the session's own chat tab, and with which link.
//! See src/ChatTabLink.cs for why only sessions in the extension's panel qualify.

use std::collections::HashMap;
use std::path::Path;

use crate::text::{file_name, fold, folder, starts_with_ascii, strip_end_ascii};
use crate::{files, json};

const AUTHORITY: &str = "anthropic.claude-code";

/// A link that switches an editor to a session's chat tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatTab {
    pub editor_exe: String,
    pub uri: String,
    /// The extension's folder name (it carries the version), for the log.
    pub extension: String,
}

/// The files the check reads.
pub trait EditorFiles {
    /// The text of the editor's product.json.
    fn product_json(&mut self, editor_exe: &str) -> Option<String>;
    /// Whether the Claude Code extension in this folder handles the /open link.
    fn has_open_route(&mut self, extension_dir: &str) -> bool;
}

/// The link, or why there is none. The paths are the image paths of the session's process, its
/// parent, and the process owning the window.
pub fn plan(
    session_id: &str,
    session_exe: Option<&str>,
    parent_exe: Option<&str>,
    owner_exe: Option<&str>,
    files: &mut impl EditorFiles,
) -> Result<ChatTab, &'static str> {
    let id = parse_id(session_id).ok_or("bad-id")?;
    let (Some(session), Some(parent), Some(owner)) = (session_exe, parent_exe, owner_exe) else {
        return Err("no-process");
    };
    let extension = bundled_extension(session)
        .filter(|_| fold(parent) == fold(owner))
        .ok_or("not-panel")?;
    let product = files.product_json(owner);
    let scheme = product
        .and_then(|p| url_protocol(&p))
        .ok_or("no-protocol")?;
    if !files.has_open_route(extension) {
        return Err("no-open-route");
    }
    // Never a prompt (it would be typed into the session) and never a windowId (routing is ours).
    Ok(ChatTab {
        editor_exe: owner.to_owned(),
        uri: format!("{scheme}://{AUTHORITY}/open?session={id}"),
        extension: file_name(extension).to_owned(),
    })
}

/// The link that switches T3 Code to a session's thread, when the window is T3 Code's.
/// `environment`: the text of T3 Code's userdata\environment-id file.
pub fn t3_plan(
    thread: &str,
    environment: Option<&str>,
    owner_exe: Option<&str>,
) -> Result<ChatTab, &'static str> {
    let owner = owner_exe.ok_or("no-process")?;
    if !starts_with_ascii(file_name(owner), "T3 Code") {
        return Err("not-t3");
    }
    // Ids only: nothing in them can change the link's meaning.
    let is_id = |s: &str| {
        !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let environment = environment
        .map(str::trim)
        .filter(|e| is_id(e))
        .ok_or("no-environment")?;
    if !is_id(thread) {
        return Err("bad-thread");
    }
    Ok(ChatTab {
        editor_exe: owner.to_owned(),
        uri: format!("t3code://threads/{environment}/{thread}"),
        extension: "t3code".into(),
    })
}

/// A session id, written as Guid.ToString does. Guid.ParseExact also takes surrounding spaces,
/// and a "+" or "0x" in front of every group but the last eight digits.
fn parse_id(text: &str) -> Option<String> {
    let text = text.trim();
    let dashed = |at: usize| text.as_bytes()[at] == b'-';
    if text.len() != 36 || !text.is_ascii() || ![8, 13, 18, 23].into_iter().all(dashed) {
        return None;
    }
    let group = |at: usize, len: usize| {
        let digits = &text[at..at + len];
        let digits = digits.strip_prefix('+').unwrap_or(digits);
        let digits = digits
            .strip_prefix("0x")
            .or_else(|| digits.strip_prefix("0X"))
            .unwrap_or(digits);
        hex(digits).map(|value| format!("{value:0len$x}"))
    };
    Some(format!(
        "{}-{}-{}-{}-{}{:08x}",
        group(0, 8)?,
        group(9, 4)?,
        group(14, 4)?,
        group(19, 4)?,
        group(24, 4)?,
        hex(&text[28..])?
    ))
}

// from_str_radix alone would accept a sign.
fn hex(digits: &str) -> Option<u32> {
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

/// The extension folder of a bundled claude.exe:
/// `...\anthropic.claude-code-<version>\resources\native-binary\claude[.exe]`, in any letter case.
fn bundled_extension(exe: &str) -> Option<&str> {
    let is_separator = |c| matches!(c, '\\' | '/');
    let exe = exe.strip_suffix('\n').unwrap_or(exe); // the pattern's "$" allows one
    let mut rest = strip_end_ascii(exe, ".exe").unwrap_or(exe);
    for part in ["claude", "native-binary", "resources"] {
        rest = strip_end_ascii(rest, part)?.strip_suffix(is_separator)?;
    }
    let (before, name) = rest.rsplit_once(is_separator)?;
    let prefix = "anthropic.claude-code-";
    let is_extension = starts_with_ascii(name, prefix) && name.len() > prefix.len();
    (is_extension && !before.contains('\n')).then_some(rest)
}

/// The editor's link scheme from its product.json; None if missing or not a plain, short, lower
/// case scheme, so nothing in it can change the link's meaning.
pub fn url_protocol(product_json: &str) -> Option<String> {
    let root = json::parse(product_json).ok()?;
    let Some(json::Value::Text(Some(scheme))) = root.get("urlProtocol").ok()? else {
        return None;
    };
    let plain = scheme.strip_suffix('\n').unwrap_or(scheme).as_bytes(); // "$" again
    let valid = plain.len() <= 32
        && plain.first().is_some_and(u8::is_ascii_lowercase)
        && plain
            .iter()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'+' | b'.' | b'-'));
    valid.then(|| scheme.clone().into_owned())
}

/// Whether an extension.js registers a link handler whose /open route opens a session's tab.
pub fn has_open_route(extension_js: &str) -> bool {
    let is_quote = |c| matches!(c, '"' | '\'' | '`');
    let opens = |after_case: &str| {
        after_case
            .trim_start()
            .strip_prefix(is_quote)
            .and_then(|rest| rest.strip_prefix("/open"))
            .is_some_and(|rest| rest.starts_with(is_quote))
    };
    extension_js.contains("registerUriHandler")
        && extension_js.split("case").skip(1).any(opens)
        && extension_js.contains("\"claude-vscode.primaryEditor.open\"")
}

/// The installed editor's and extension's files. The route check reads a few MB, so its answer is
/// kept per extension folder; an update installs a new folder.
#[derive(Default)]
pub struct InstalledEditorFiles {
    routes: HashMap<String, bool>,
}

impl EditorFiles for InstalledEditorFiles {
    fn product_json(&mut self, editor_exe: &str) -> Option<String> {
        let path = Path::new(&folder(editor_exe)?).join("resources\\app\\product.json");
        files::read_text(&path).ok()
    }

    fn has_open_route(&mut self, extension_dir: &str) -> bool {
        let key = fold(extension_dir);
        if let Some(&known) = self.routes.get(&key) {
            return known;
        }
        // Unreadable now: try again next time.
        let Ok(js) = files::read_text(&Path::new(extension_dir).join("extension.js")) else {
            return false;
        };
        let has = has_open_route(&js);
        self.routes.insert(key, has);
        has
    }
}

/// How to start the editor with a link. No shell: the link is one argument of a list.
#[derive(Debug, PartialEq, Eq)]
pub struct Launch {
    pub exe: String,
    pub arguments: [String; 3],
    pub folder: String,
}

pub fn launch(tab: &ChatTab) -> Launch {
    Launch {
        exe: tab.editor_exe.clone(),
        arguments: ["--open-url".into(), "--".into(), tab.uri.clone()],
        folder: folder(&tab.editor_exe).unwrap_or_default(),
    }
}

/// Variables the widget inherits from the Claude Code session that started it and the editor must
/// not get: they change how it starts, or hold that session's messaging token.
pub fn is_session_variable(name: &str) -> bool {
    let starts = |prefix: &&str| starts_with_ascii(name, prefix);
    let is = |other: &&str| name.eq_ignore_ascii_case(other);
    ["ELECTRON_", "VSCODE_", "CLAUDE_CODE_", "CLAUDE_AGENT_"]
        .iter()
        .any(starts)
        || ["CLAUDECODE", "CLAUDE_PID"].iter().any(is)
}

/// Lets a key through at most once per interval.
pub struct Debounce {
    interval_ms: i64,
    last: HashMap<String, i64>,
}

impl Debounce {
    pub fn new(interval_ms: i64) -> Self {
        Self {
            interval_ms,
            last: HashMap::new(),
        }
    }

    pub fn try_enter(&mut self, key: &str, now_ms: i64) -> bool {
        self.last.retain(|_, at| now_ms - *at < self.interval_ms);
        if self.last.contains_key(key) {
            return false;
        }
        self.last.insert(key.to_owned(), now_ms);
        true
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn t3_links_need_the_t3_window_and_plain_ids() {
        let exe = "C:\\Users\\me\\AppData\\Local\\Programs\\t3code\\T3 Code (Beta).exe";
        let tab = super::t3_plan("th-1", Some("env-1\r\n"), Some(exe)).unwrap();
        assert_eq!(tab.uri, "t3code://threads/env-1/th-1");
        assert_eq!(tab.editor_exe, exe);
        let plan = |thread, env, owner| super::t3_plan(thread, env, owner).map(|t| t.uri);
        assert_eq!(
            plan("th", Some("env"), Some("C:\\Code\\Code.exe")),
            Err("not-t3")
        );
        assert_eq!(plan("th", None, Some(exe)), Err("no-environment"));
        assert_eq!(plan("a/b?x", Some("env"), Some(exe)), Err("bad-thread"));
        assert_eq!(plan("", Some("env"), Some(exe)), Err("bad-thread"));
        assert_eq!(plan("th", Some("env"), None), Err("no-process"));
    }

    /// The weekly extension-contract workflow points CLAUDE_EXT_JS at the current Marketplace
    /// build's extension.js; without it there is nothing to check.
    #[test]
    fn the_extension_named_by_claude_ext_js_still_has_the_open_route() {
        let Some(path) = std::env::var_os("CLAUDE_EXT_JS") else {
            return;
        };
        let js = std::fs::read_to_string(&path).expect("CLAUDE_EXT_JS points at a missing file");
        assert!(
            super::has_open_route(&js),
            "The Claude Code extension no longer registers /open → claude-vscode.primaryEditor.open"
        );
    }
}
