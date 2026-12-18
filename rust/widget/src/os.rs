//! Questions to Windows about monitors, processes and windows, and bringing a window forward.

use std::collections::HashMap;

use status_core::windows::{self as sessions, Chain, Process, Window};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleWindow};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::System::Threading::*;
use windows::Win32::System::Time::SystemTimeToFileTime;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{QUNS_ACCEPTS_NOTIFICATIONS, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Owned, PWSTR, Result, w};

use crate::logic::{Monitor, Rect};

/// Whether this is the only widget running. The lock is held until the process ends.
pub fn only_instance() -> Result<bool> {
    // SAFETY: a static name. The handle is kept open on purpose.
    unsafe {
        CreateMutexW(None, true, w!("ClaudeStatusBar.SingleInstance"))?;
        Ok(GetLastError() != ERROR_ALREADY_EXISTS)
    }
}

pub fn start_com() -> Result<()> {
    // SAFETY: called once, on the thread that draws.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }
}

// ----- monitors -----

fn rect(r: RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn add(h: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let (mut dpi, mut dpi_y) = (96, 96);
        // SAFETY: `list` is the Vec passed below, alive and used by nothing else during the call;
        // `info` states its size, and MONITORINFOEXW starts with a MONITORINFO.
        unsafe {
            if GetMonitorInfoW(h, (&raw mut info).cast()).as_bool() {
                let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
                (*(list.0 as *mut Vec<Monitor>)).push(Monitor {
                    device: text(&info.szDevice),
                    primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                    full: rect(info.monitorInfo.rcMonitor),
                    work: rect(info.monitorInfo.rcWork),
                    scale: dpi as f32 / 96.0,
                });
            }
        }
        TRUE
    }
    let mut list: Vec<Monitor> = Vec::new();
    // SAFETY: the callback runs only during this call, with the pointer to `list`.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize));
    }
    list
}

/// Left edge of the tray: the clock and notification icons.
pub fn tray_left() -> Option<i32> {
    let mut tray = RECT::default();
    // SAFETY: read-only queries with static names, writing to a local.
    unsafe {
        let bar = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        let notify = FindWindowExW(Some(bar), None, w!("TrayNotifyWnd"), None).ok()?;
        GetWindowRect(notify, &mut tray).ok()?;
    }
    Some(tray.left)
}

// ----- processes -----

fn open(pid: i32) -> Result<Owned<HANDLE>> {
    // SAFETY: the new handle is owned, and closed on drop.
    unsafe {
        let access = PROCESS_QUERY_LIMITED_INFORMATION;
        Ok(Owned::new(OpenProcess(access, false, pid as u32)?))
    }
}

/// Full path of a process's program.
pub fn image_path(pid: i32) -> Option<String> {
    if pid <= 0 {
        return None;
    }
    let process = open(pid).ok()?;
    let (mut path, mut length) = ([0; 1024], 1024);
    // SAFETY: the buffer is as long as `length` says.
    unsafe {
        let buffer = PWSTR(path.as_mut_ptr());
        QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, buffer, &mut length).ok()?;
    }
    Some(String::from_utf16_lossy(path.get(..length as usize)?))
}

/// Whether a session's process has exited, or its id is another program's now. False when it
/// can't be told.
pub fn is_gone(pid: i32) -> bool {
    let exited = match open(pid) {
        Err(e) => e.code() == ERROR_INVALID_PARAMETER.to_hresult(), // no process has this id
        Ok(process) => {
            let mut code = 0;
            // SAFETY: a live handle and a live local.
            let known = unsafe { GetExitCodeProcess(*process, &mut code) }.is_ok();
            known && code != STILL_ACTIVE.0 as u32
        }
    };
    exited || image_path(pid).is_some_and(|exe| !sessions::is_session_process(&exe))
}

fn processes() -> HashMap<i32, Process> {
    let mut all = HashMap::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the snapshot is closed on drop, and `entry` states its size.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return all;
        };
        let snapshot = Owned::new(snapshot);
        let mut next = Process32FirstW(*snapshot, &mut entry);
        while next.is_ok() {
            let process = Process {
                pid: entry.th32ProcessID as i32,
                parent: entry.th32ParentProcessID as i32,
                exe: text(&entry.szExeFile),
            };
            all.insert(process.pid, process);
            next = Process32NextW(*snapshot, &mut entry);
        }
    }
    all
}

// ----- windows -----

fn owner_pid(hwnd: HWND) -> i32 {
    let mut pid = 0;
    // SAFETY: any handle value is allowed; `pid` is a live local.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid as i32
}

/// Visible, unowned, titled top-level windows, topmost first.
fn windows() -> Vec<Window> {
    unsafe extern "system" fn add(hwnd: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the pair passed below, alive and used by nothing else during the
        // call; the title's buffer is a live slice.
        unsafe {
            let (z, all) = &mut *(list.0 as *mut (i32, Vec<Window>));
            *z += 1;
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
            let length = GetWindowTextLengthW(hwnd);
            if !IsWindowVisible(hwnd).as_bool() || owned || length == 0 {
                return TRUE;
            }
            let mut title = vec![0; length as usize + 1];
            let length = GetWindowTextW(hwnd, &mut title);
            all.push(Window {
                handle: hwnd.0 as isize,
                pid: owner_pid(hwnd),
                title: String::from_utf16_lossy(&title[..length as usize]),
                z: *z,
            });
        }
        TRUE
    }
    let mut found: (i32, Vec<Window>) = (0, Vec::new());
    // SAFETY: the callback runs only during this call, with the pointer to `found`.
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&raw mut found as isize));
    }
    found.1
}

/// The window a session runs in, and the processes that led to it (none for a classic console).
pub fn locate(pid: i32, project: &str) -> Option<(isize, Option<Chain>)> {
    let (processes, windows) = (processes(), windows());
    let owned = |pid| windows.iter().filter(|w| w.pid == pid).cloned().collect();
    match sessions::resolve(pid, project, |pid| processes.get(&pid).cloned(), owned) {
        Some(chain) => Some((chain.window.handle, Some(chain))),
        None => {
            let process = processes.get(&pid).filter(|_| pid > 0)?;
            if !sessions::is_session_process(&process.exe) {
                return None;
            }
            console_window(pid).map(|handle| (handle, None))
        }
    }
}

/// A classic console's window belongs to conhost, not to an ancestor of the session, so ask the
/// console itself. Under Windows Terminal it is a hidden stand-in, which is ignored.
fn console_window(pid: i32) -> Option<isize> {
    // SAFETY: this program has no console of its own, and leaves the other one at once.
    unsafe {
        AttachConsole(pid as u32).ok()?;
        let hwnd = GetConsoleWindow();
        let visible = !hwnd.is_invalid() && IsWindowVisible(hwnd).as_bool();
        let _ = FreeConsole();
        visible.then_some(hwnd.0 as isize)
    }
}

/// The window in front, and its process.
pub fn foreground() -> (isize, i32) {
    // SAFETY: no preconditions.
    let hwnd = unsafe { GetForegroundWindow() };
    (hwnd.0 as isize, owner_pid(hwnd))
}

/// Bring a window to the front, restored if minimised; flash it if Windows refuses.
pub fn activate(window: isize) -> bool {
    let hwnd = HWND(window as *mut _);
    let flash = FLASHWINFO {
        cbSize: size_of::<FLASHWINFO>() as u32,
        hwnd,
        dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
        ..Default::default()
    };
    // SAFETY: these take any handle value, and fail on a window that is gone.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        if SetForegroundWindow(hwnd).as_bool() {
            return true;
        }
        let _ = FlashWindowEx(&flash);
    }
    false
}

/// Whether Windows says not to disturb the user now: a fullscreen app, a presentation, quiet hours.
pub fn user_busy() -> bool {
    // SAFETY: no preconditions.
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| state != QUNS_ACCEPTS_NOTIFICATIONS)
}

// ----- time -----

/// The local time as "2026-12-17 22:05:09".
pub fn local_time() -> String {
    // SAFETY: no preconditions.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// The local time as .NET's "O" format writes it: "2026-12-17T22:05:09.1230000+02:00".
pub fn local_time_precise() -> String {
    let ticks = |t: &SYSTEMTIME| {
        let mut file = FILETIME::default();
        // SAFETY: both point at live values of the right type.
        let _ = unsafe { SystemTimeToFileTime(t, &mut file) };
        i64::from(file.dwHighDateTime) << 32 | i64::from(file.dwLowDateTime)
    };
    // SAFETY: no preconditions.
    let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let offset = ((ticks(&local) - ticks(&utc)) as f64 / 600_000_000.0).round() as i64;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}0000{}{:02}:{:02}",
        local.wYear,
        local.wMonth,
        local.wDay,
        local.wHour,
        local.wMinute,
        local.wSecond,
        local.wMilliseconds,
        if offset < 0 { '-' } else { '+' },
        offset.abs() / 60,
        offset.abs() % 60
    )
}

/// Text up to the first NUL.
fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_this_process_and_its_parent() {
        let pid = std::process::id() as i32;
        let all = processes();
        let me = &all[&pid];
        let exe = std::env::current_exe().unwrap();
        assert_eq!(me.exe, exe.file_name().unwrap().to_str().unwrap());
        assert!(all.contains_key(&me.parent));
        assert!(image_path(pid).unwrap().ends_with(&me.exe));
    }

    #[test]
    fn a_process_is_gone_once_it_exits_or_is_not_a_session() {
        let me = std::process::id() as i32;
        assert!(!is_gone(me)); // this program's name starts with "Claude" as well
        let mut other = std::process::Command::new("cmd")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = other.id() as i32;
        let is_running = processes().contains_key(&pid);
        assert!(is_running && is_gone(pid)); // another program
        other.wait().unwrap(); // closes its input first, which ends it
        assert!(is_gone(pid)); // the handle in `other` keeps its id in use
        assert!(!is_gone(4)); // System: running, and its program can't be read
    }

    #[test]
    fn one_monitor_is_primary() {
        let all = monitors();
        assert_eq!(all.iter().filter(|m| m.primary).count(), 1);
        assert!(
            all.iter()
                .all(|m| m.scale >= 1.0 && m.full.right > m.full.left)
        );
    }

    #[test]
    fn precise_time_has_the_dotnet_shape() {
        let t = local_time_precise();
        assert_eq!(t.len(), 33);
        assert_eq!(&t[10..11], "T");
        assert_eq!(&t[30..31], ":");
    }
}
