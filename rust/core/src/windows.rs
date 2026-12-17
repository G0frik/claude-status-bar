//! Which window a session runs in: from its process up through its parents to the first one that
//! owns a window. The live tables are the widget's; this part only decides.

use crate::text::{file_name, fold, starts_with_ascii};

const MAX_DEPTH: usize = 8;

/// Walking stops at the shell and system processes: their windows are never a session's.
const STOP_AT: [&str; 10] = [
    "explorer.exe",
    "sihost.exe",
    "svchost.exe",
    "services.exe",
    "wininit.exe",
    "winlogon.exe",
    "userinit.exe",
    "smss.exe",
    "csrss.exe",
    "System",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub pid: i32,
    pub parent: i32,
    pub exe: String,
}

/// A visible, unowned, titled top-level window. A lower `z` is closer to the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub handle: isize,
    pub pid: i32,
    pub title: String,
    pub z: i32,
}

/// A session's process, its parent, and the window the walk up from it reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    pub session: i32,
    pub parent: i32,
    pub window: Window,
}

/// Whether a recorded process id still belongs to a Claude Code session. An id can be reused by
/// an unrelated program, which must never open a random window.
pub fn is_session_process(exe: &str) -> bool {
    let name = file_name(exe);
    let name = name.rfind('.').map_or(name, |dot| &name[..dot]);
    starts_with_ascii(name, "claude") || name.eq_ignore_ascii_case("node")
}

/// `windows_of`: a process's windows. When it owns several, the one naming the project wins.
pub fn resolve(
    pid: i32,
    project: &str,
    process: impl Fn(i32) -> Option<Process>,
    windows_of: impl Fn(i32) -> Vec<Window>,
) -> Option<Chain> {
    if pid <= 0 {
        return None;
    }
    let mut current = process(pid).filter(|p| is_session_process(&p.exe))?;
    let parent = current.parent;
    let mut seen = Vec::new();
    while seen.len() < MAX_DEPTH && !seen.contains(&current.pid) {
        seen.push(current.pid);
        if STOP_AT.iter().any(|s| s.eq_ignore_ascii_case(&current.exe)) {
            return None;
        }
        if let Some(window) = choose(windows_of(current.pid), project) {
            return Some(Chain {
                session: pid,
                parent,
                window,
            });
        }
        if current.parent <= 0 {
            return None;
        }
        current = process(current.parent)?;
    }
    None
}

fn choose(windows: Vec<Window>, project: &str) -> Option<Window> {
    let project = fold(project);
    let named = windows
        .iter()
        .filter(|w| !project.trim().is_empty() && fold(&w.title).contains(&project))
        .min_by_key(|w| w.z)
        .cloned();
    named.or_else(|| windows.into_iter().min_by_key(|w| w.z))
}
