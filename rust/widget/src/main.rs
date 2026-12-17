#![windows_subsystem = "windows"]
//! Phase 2 prototype: the pill with its icon, label and timer on the primary monitor. No menu,
//! clicks, dots, usage bars, panel, notifications or exit of its own; stop the process to close it.

mod gfx;

use gfx::{Icon, Painter, Scene};
use status_core::sessions::{self, SessionStore};
use status_core::settings::{Settings, Style};
use status_core::state::Session;
use status_core::verbs;
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

const POLL: usize = 1;
const ANIMATE: usize = 2;

struct App {
    hwnd: HWND,
    sessions: SessionStore,
    painter: Painter,
    crab: bool,
    session: Session,
    animating: bool,
    frame: usize,
    verb: usize,
    verb_since: Option<Instant>,
    shown: Option<Scene>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

impl App {
    fn poll(&mut self) {
        // The prototype can't tell yet whether a session's process is gone, so it removes no files.
        let all = self.sessions.poll(unix_now(), |_| false);
        self.session = sessions::focus(&all, Some(&self.session.id))
            .cloned()
            .unwrap_or_default();
        let working = matches!(self.session.state.as_str(), "thinking" | "tool");
        if self.session.state != "thinking" {
            self.verb_since = None;
        } else if self.verb_since.is_none_or(|t| t.elapsed().as_secs() >= 4) {
            self.verb_since = Some(Instant::now());
            self.verb = (self.verb + 8 + unix_now() as usize % 89) % verbs::ALL.len();
        }
        if working != self.animating {
            self.animating = working;
            self.frame = 0;
            // SAFETY: timers of this thread's own window.
            unsafe {
                if working {
                    SetTimer(
                        Some(self.hwnd),
                        ANIMATE,
                        if self.crab { 80 } else { 111 },
                        None,
                    );
                } else {
                    let _ = KillTimer(Some(self.hwnd), ANIMATE);
                }
            }
        }
        // SAFETY: this thread's own window; no move, resize or activation.
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
        self.redraw();
    }

    fn next_frame(&mut self) {
        let frames = if self.crab {
            gfx::CRAB_FRAMES
        } else {
            gfx::SPARK_FRAMES
        };
        self.frame = (self.frame + 1) % frames;
        self.redraw();
    }

    fn redraw(&mut self) {
        let Some((x, y, height, scale)) = place() else {
            return;
        };
        let resting = if self.crab { Icon::Crab(0) } else { Icon::Logo };
        let working = if self.crab {
            Icon::Crab(self.frame)
        } else {
            Icon::Spark(self.frame)
        };
        let s = &self.session;
        let or = |fallback: &str| {
            if s.label.is_empty() {
                fallback.into()
            } else {
                s.label.clone()
            }
        };
        let (label, icon, timed) = match s.state.as_str() {
            "thinking" => (format!("{}…", verbs::ALL[self.verb]), working, true),
            "tool" => (or("Working…"), working, true),
            "permission" => ("Awaiting permission".into(), Icon::Dot(gfx::AMBER), false),
            "background" => (or("Background tasks"), Icon::Dot(gfx::BLUE), true),
            _ => ("Claude".into(), resting, false),
        };
        let timer = if timed && s.started_at > 0.0 {
            sessions::duration(unix_now() - s.started_at)
        } else {
            String::new()
        };
        let scene = Scene {
            x,
            y,
            height,
            scale,
            label,
            timer,
            icon,
        };
        if self.shown.as_ref() != Some(&scene) && self.painter.show(self.hwnd, &scene).is_ok() {
            self.shown = Some(scene);
        }
    }
}

fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs() as f64)
}

/// Left, top, height and scale, in pixels, inside the primary monitor's horizontal taskbar.
fn place() -> Option<(i32, i32, i32, f32)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut dpi_y) = (96, 96);
    let mut tray = RECT::default();
    // SAFETY: read-only queries writing to locals of the right size.
    let has_tray = unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        FindWindowW(w!("Shell_TrayWnd"), None)
            .and_then(|bar| FindWindowExW(Some(bar), None, w!("TrayNotifyWnd"), None))
            .and_then(|notify| GetWindowRect(notify, &mut tray))
            .is_ok()
    };
    let (full, work) = (info.rcMonitor, info.rcWork);
    let (top, height) = if work.bottom < full.bottom {
        (work.bottom, full.bottom - work.bottom)
    } else if work.top > full.top {
        (full.top, work.top - full.top)
    } else {
        return None;
    };
    let scale = dpi as f32 / 96.0;
    let px = |dip: f32| (dip * scale).round() as i32;
    let right = if has_tray {
        tray.left - px(8.0)
    } else {
        full.right - px(220.0)
    };
    Some((right - px(gfx::WINDOW_WIDTH), top, height, scale))
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            // A message sent while the app is already being updated is dropped; the next tick
            // catches up. A panic must not cross this boundary.
            let _ = std::panic::catch_unwind(|| {
                APP.with(|app| {
                    if let Ok(mut app) = app.try_borrow_mut()
                        && let Some(app) = app.as_mut()
                    {
                        if wparam.0 == ANIMATE {
                            app.next_frame()
                        } else {
                            app.poll()
                        }
                    }
                });
            });
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: no preconditions.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: forwards the arguments Windows passed in.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn main() -> Result<()> {
    // SAFETY: startup calls with static strings. The mutex handle is kept until the process ends.
    let hwnd = unsafe {
        let _instance = CreateMutexW(None, true, w!("ClaudeStatusBar.SingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(None)?.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("ClaudeStatusBar"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class.lpszClassName,
            w!("Claude Status Bar"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(class.hInstance),
            None,
        )?
    };
    let data = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
        .join(".claude")
        .join("statusbar");
    let crab = Settings::load(&data).style == Style::CRAB;
    let mut app = App {
        hwnd,
        sessions: SessionStore::new(&data),
        painter: Painter::new(crab)?,
        crab,
        session: Session::default(),
        animating: false,
        frame: 0,
        verb: 0,
        verb_since: None,
        shown: None,
    };
    app.poll();
    APP.set(Some(app));
    // SAFETY: a standard message loop on the thread that owns the window.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), POLL, 400, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
    APP.set(None); // release COM objects before the thread ends
    Ok(())
}
