//! After a click brought a session's window to the front, switches that window to the session's
//! chat tab when that is safe. See src/ChatTabOpener.cs for why each check is there. Anything else
//! leaves things as they are: the window in front.

use std::ffi::OsString;
use std::io;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use std::path::Path;

use status_core::chat_tab::{self, ChatTab, Debounce, InstalledEditorFiles};
use status_core::files;
use status_core::state::Session;
use status_core::windows::Chain;

use crate::{log, os};

// A window being restored comes to the front a little after SetForegroundWindow returns.
const FOREGROUND_WAIT: Duration = Duration::from_millis(500);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct Opener {
    start: Instant,
    recent: Debounce,
    files: Arc<Mutex<InstalledEditorFiles>>,
}

impl Opener {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            // A double click starts the editor once.
            recent: Debounce::new(2000),
            files: Arc::default(),
        }
    }

    /// `activated`: whether Windows let the session's window come to the front.
    pub fn open(&mut self, session: &Session, chain: Option<Chain>, activated: bool) {
        let id = session.id.clone();
        let skip = |reason: &str| log::open(&format!("{id} skip:{reason}"));
        let thread = session.t3_thread.clone();
        // A T3 Code thread can be shown before its first message; an editor's tab can't.
        if thread.is_empty() && session.has_conversation() != Some(true) {
            return skip("no-conversation");
        }
        let Some(chain) = chain else {
            return skip("no-chain");
        };
        if !activated {
            return skip("not-in-front (refused)");
        }
        let now = self.start.elapsed().as_millis() as i64;
        if !self.recent.try_enter(&id, now) {
            return skip("repeat");
        }
        let files = Arc::clone(&self.files);
        // Waiting, reading extension.js and starting a process stay off the window's thread.
        thread::spawn(move || {
            log::open(&format!("{id} {}", switch(&id, &thread, &chain, &files)));
        });
    }
}

/// What was done, for the log.
fn switch(id: &str, thread: &str, chain: &Chain, files: &Mutex<InstalledEditorFiles>) -> String {
    let start = Instant::now();
    let ms = || start.elapsed().as_millis();
    while os::foreground().0 != chain.window.handle && start.elapsed() < FOREGROUND_WAIT {
        thread::sleep(Duration::from_millis(25));
    }
    let (front, front_pid) = os::foreground();
    if front != chain.window.handle {
        let who = if front_pid == chain.window.pid {
            "another window of the editor"
        } else {
            "another app"
        };
        return format!("skip:not-in-front ({who} after {} ms)", ms());
    }
    let waited = ms();
    let [session, parent, owner] =
        [chain.session, chain.parent, chain.window.pid].map(os::image_path);
    let plan = if thread.is_empty() {
        chat_tab::plan(
            id,
            session.as_deref(),
            parent.as_deref(),
            owner.as_deref(),
            &mut *files.lock().unwrap_or_else(PoisonError::into_inner),
        )
    } else {
        // shortcut: assumes T3 Code's default home (~\.t3); a custom home makes this skip.
        let environment = std::env::var_os("USERPROFILE")
            .map(|home| Path::new(&home).join(".t3\\userdata\\environment-id"))
            .and_then(|path| files::read_text(&path).ok());
        chat_tab::t3_plan(thread, environment.as_deref(), owner.as_deref())
    };
    match plan {
        Err(reason) => format!("skip:{reason} ({} ms)", ms()),
        Ok(tab) => match start_editor(&tab) {
            Ok(()) => {
                let scheme = tab.uri.split(':').next().unwrap_or_default();
                let extension = &tab.extension;
                let ms = ms();
                format!("launched {scheme} {extension} ({ms} ms, {waited} ms for the foreground)")
            }
            Err(e) => format!("failed: {:?}: {e}", e.kind()),
        },
    }
}

/// Hand the link to the program that runs the session's window. It passes the link on to the
/// running editor and exits.
fn start_editor(tab: &ChatTab) -> io::Result<()> {
    let variables = std::env::vars_os().map(|(name, _)| name);
    command(tab, variables).spawn().map(drop)
}

fn command(tab: &ChatTab, inherited: impl Iterator<Item = OsString>) -> Command {
    let launch = chat_tab::launch(tab);
    // T3 Code takes the link alone, as its registered link handler passes it.
    let skip = if tab.uri.starts_with("t3code:") { 2 } else { 0 };
    let mut command = Command::new(&launch.exe);
    command
        .args(&launch.arguments[skip..])
        .current_dir(&launch.folder)
        .creation_flags(CREATE_NO_WINDOW);
    for name in inherited {
        if name.to_str().is_some_and(chat_tab::is_session_variable) {
            command.env_remove(name);
        }
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editor_gets_the_link_as_one_argument_and_no_session_variables() {
        let tab = ChatTab {
            editor_exe: "C:\\Editor\\Code.exe".into(),
            uri: "vscode://anthropic.claude-code/open?session=1".into(),
            extension: String::new(),
        };
        let inherited = ["ELECTRON_RUN_AS_NODE", "PATH"].map(OsString::from);
        let command = command(&tab, inherited.into_iter());
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["--open-url", "--", tab.uri.as_str()]);
        let removed: Vec<_> = command.get_envs().collect();
        assert_eq!(removed, [("ELECTRON_RUN_AS_NODE".as_ref(), None)]);
    }

    #[test]
    fn t3_code_gets_only_the_link() {
        let tab = ChatTab {
            editor_exe: "C:\\T3\\T3 Code (Beta).exe".into(),
            uri: "t3code://threads/env/th".into(),
            extension: "t3code".into(),
        };
        let command = command(&tab, std::iter::empty());
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, [tab.uri.as_str()]);
    }
}
