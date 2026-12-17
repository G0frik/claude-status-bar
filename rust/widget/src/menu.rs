//! The right-click menu: its items, and a native menu to show them.

use status_core::settings::{Settings, Style};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result};

use crate::logic::{self, Monitor};

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Timer,
    Usage,
    Sound,
    ChatTab,
    Notifications,
    NotifyPermission,
    NotifyFinished,
    Style(Style),
    Monitor(Monitor),
    Quit,
}

#[derive(Debug, PartialEq)]
pub enum Item {
    Separator,
    /// Disabled without a command.
    Entry(String, bool, Option<Command>),
    Submenu(&'static str, Vec<Item>),
}

pub fn items(settings: &Settings, monitors: &[Monitor]) -> Vec<Item> {
    let entry = |text: &str, on, command| Item::Entry(text.into(), on, Some(command));
    let label = |text: &str| Item::Entry(text.into(), false, None);
    let s = settings;
    let notify = |text: &str, on, command| {
        Item::Entry(text.into(), on, s.show_notifications.then_some(command))
    };
    let monitor = |(i, m): (usize, &Monitor)| {
        let primary = if m.primary { " (primary)" } else { "" };
        let (w, h) = (m.full.right - m.full.left, m.full.bottom - m.full.top);
        entry(
            &format!("Display {}{primary}  {w}×{h}", i + 1),
            logic::is_chosen(&s.monitors, m),
            Command::Monitor(m.clone()),
        )
    };
    let crab = s.style == Style::CRAB;
    vec![
        entry("Show timer", s.show_timer, Command::Timer),
        entry("Show usage limits", s.show_usage_bars, Command::Usage),
        entry(
            "Play Completion Sound",
            s.play_completion_sound,
            Command::Sound,
        ),
        entry(
            "Switch to the session's chat tab",
            s.open_chat_tab,
            Command::ChatTab,
        ),
        Item::Submenu(
            "Notifications",
            vec![
                entry(
                    "Show notifications",
                    s.show_notifications,
                    Command::Notifications,
                ),
                Item::Separator,
                notify(
                    "When a session needs permission",
                    s.notify_permission,
                    Command::NotifyPermission,
                ),
                notify(
                    "When a turn finishes",
                    s.notify_finished,
                    Command::NotifyFinished,
                ),
            ],
        ),
        Item::Separator,
        label("Animation"),
        entry("Claude Spark", !crab, Command::Style(Style::SPARK)),
        entry("Crab Walking", crab, Command::Style(Style::CRAB)),
        Item::Separator,
        Item::Submenu(
            "Show on",
            monitors.iter().enumerate().map(monitor).collect(),
        ),
        Item::Separator,
        label(concat!("Version ", env!("CARGO_PKG_VERSION"), " · offline")),
        entry("Quit Claude Status Bar", false, Command::Quit),
    ]
}

/// Change the settings as a menu choice says. False when it isn't about a setting.
pub fn apply(command: &Command, settings: &mut Settings, monitors: &[Monitor]) -> bool {
    let s = settings;
    match command {
        Command::Timer => s.show_timer ^= true,
        Command::Usage => s.show_usage_bars ^= true,
        Command::Sound => s.play_completion_sound ^= true,
        Command::ChatTab => s.open_chat_tab ^= true,
        Command::Notifications => s.show_notifications ^= true,
        Command::NotifyPermission => s.notify_permission ^= true,
        Command::NotifyFinished => s.notify_finished ^= true,
        Command::Style(style) => s.style = *style,
        Command::Monitor(m) => s.monitors = logic::toggle(&s.monitors, monitors, m),
        Command::Quit => return false,
    }
    true
}

/// Show the menu with its bottom left corner at this place, and wait for a choice. Timers keep
/// running meanwhile.
pub fn show(owner: HWND, (x, y): (i32, i32), items: Vec<Item>) -> Result<Option<Command>> {
    let mut commands = Vec::new();
    // SAFETY: `owner` is a window of this thread. The menu is owned here and destroyed, with its
    // submenus, after use.
    unsafe {
        let menu = CreatePopupMenu()?;
        let chosen = fill(menu, items, &mut commands).map(|()| {
            // Without the foreground the menu wouldn't close when the user clicks elsewhere; the
            // empty message is the documented way to let it close.
            let _ = SetForegroundWindow(owner);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN | TPM_BOTTOMALIGN;
            let id = TrackPopupMenuEx(menu, flags.0, x, y, owner, None);
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            id.0 as usize
        });
        let _ = DestroyMenu(menu);
        // Ids count from 1; 0 means nothing was chosen.
        let index = chosen?.wrapping_sub(1);
        Ok((index < commands.len()).then(|| commands.swap_remove(index)))
    }
}

/// Add the items to a menu. A command's id is its place in `commands`, from 1.
fn fill(menu: HMENU, items: Vec<Item>, commands: &mut Vec<Command>) -> Result<()> {
    for item in items {
        // SAFETY: `menu` is alive, the strings end in NUL, and a submenu belongs to `menu` once
        // added.
        unsafe {
            match item {
                Item::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, None)?,
                Item::Entry(text, on, command) => {
                    let mut flags = if on { MF_CHECKED } else { MF_UNCHECKED };
                    match command {
                        Some(command) => commands.push(command),
                        None => flags |= MF_GRAYED,
                    }
                    let id = if flags.contains(MF_GRAYED) {
                        0
                    } else {
                        commands.len()
                    };
                    AppendMenuW(menu, flags, id, &HSTRING::from(text))?;
                }
                Item::Submenu(text, items) => {
                    let submenu = CreatePopupMenu()?;
                    let id = submenu.0 as usize;
                    if let Err(e) = AppendMenuW(menu, MF_POPUP, id, &HSTRING::from(text)) {
                        let _ = DestroyMenu(submenu);
                        return Err(e);
                    }
                    fill(submenu, items, commands)?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(items: &[Item]) -> Vec<String> {
        let line = |item: &Item| match item {
            Item::Separator => vec!["-".into()],
            Item::Entry(text, on, command) => {
                let on = if *on { "*" } else { "" };
                let off = if command.is_none() { "!" } else { "" };
                vec![format!("{off}{on}{text}")]
            }
            Item::Submenu(text, items) => {
                let mut lines = vec![format!("{text} >")];
                lines.extend(flat(items).into_iter().map(|l| format!("  {l}")));
                lines
            }
        };
        items.iter().flat_map(line).collect()
    }

    #[test]
    fn has_the_original_items() {
        let monitor = Monitor {
            device: "a".into(),
            primary: true,
            full: logic::Rect {
                left: -1280,
                top: 296,
                right: 0,
                bottom: 1320,
            },
            work: logic::Rect::default(),
            scale: 1.0,
        };
        let mut settings = Settings::default();
        let all = std::slice::from_ref(&monitor);
        let expected = [
            "*Show timer",
            "*Show usage limits",
            "Play Completion Sound",
            "*Switch to the session's chat tab",
            "Notifications >",
            "  *Show notifications",
            "  -",
            "  *When a session needs permission",
            "  *When a turn finishes",
            "-",
            "!Animation",
            "*Claude Spark",
            "Crab Walking",
            "-",
            "Show on >",
            "  *Display 1 (primary)  1280×1024",
            "-",
            "!Version 0.6.0 · offline",
            "Quit Claude Status Bar",
        ];
        assert_eq!(flat(&items(&settings, all)), expected);

        assert!(apply(&Command::Notifications, &mut settings, all));
        assert!(apply(&Command::Style(Style::CRAB), &mut settings, all));
        let lines = flat(&items(&settings, all));
        assert_eq!(lines[7], "  !*When a session needs permission");
        assert_eq!(
            (lines[11].as_str(), lines[12].as_str()),
            ("Claude Spark", "*Crab Walking")
        );
        assert!(!apply(&Command::Quit, &mut settings, all));
    }
}
