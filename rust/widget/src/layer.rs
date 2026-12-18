//! The widget's own windows: borderless, layered with per-pixel alpha, above the taskbar, never
//! focused. Also their input, timers and message loop.

use std::time::Instant;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use crate::gfx::{Canvas, Painter, Surface};

const FADE: usize = 1; // timer id; the app's own start at 2
const FADE_MS: f32 = 150.0;

/// What a window tells the app. Places are pixels from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Timer(usize),
    Move(i32, i32),
    Leave,
    LeftDown(i32, i32),
    LeftUp(i32, i32),
    RightUp,
    /// Notches, up is positive.
    Wheel(f32),
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, PartialEq)]
enum Fade {
    In(Instant),
    Out(Instant),
}

/// One window, destroyed on drop.
pub struct Layer {
    hwnd: HWND,
    surface: Option<Surface>,
    at: Area,
    visible: bool,
    fade: Option<Fade>,
}

impl Layer {
    /// `title` is what a screen reader says.
    pub fn new(title: &str) -> Result<Self> {
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        // SAFETY: the class was registered by `register` with a matching window procedure.
        let hwnd = unsafe {
            let module = GetModuleHandleW(None)?;
            CreateWindowExW(
                ex,
                w!("ClaudeStatusBar"),
                &HSTRING::from(title),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module.into()),
                None,
            )?
        };
        Ok(Self {
            hwnd,
            surface: None,
            at: Area::default(),
            visible: false,
            fade: None,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn area(&self) -> Area {
        self.at
    }

    /// Draw the window's content at this place and size.
    pub fn draw(
        &mut self,
        painter: &mut Painter,
        at: Area,
        scale: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        let size = (at.width.max(1), at.height.max(1));
        let surface = match self.surface.take() {
            Some(s) if (s.width, s.height) == size => s,
            _ => Surface::new(size.0, size.1)?,
        };
        painter.paint(&surface, scale, draw)?;
        self.surface = Some(surface);
        self.at = at;
        self.present()
    }

    /// Move without drawing again.
    pub fn move_to(&mut self, x: i32, y: i32) -> Result<()> {
        if (self.at.x, self.at.y) == (x, y) {
            return Ok(());
        }
        (self.at.x, self.at.y) = (x, y);
        self.present()
    }

    fn opacity(&self) -> f32 {
        let part = |since: Instant| (since.elapsed().as_secs_f32() * 1000.0 / FADE_MS).min(1.0);
        match self.fade {
            Some(Fade::In(since)) => part(since),
            Some(Fade::Out(since)) => 1.0 - part(since),
            None => 1.0,
        }
    }

    fn present(&self) -> Result<()> {
        let Some(surface) = &self.surface else {
            return Ok(());
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: (self.opacity() * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let place = POINT {
            x: self.at.x,
            y: self.at.y,
        };
        let size = SIZE {
            cx: surface.width,
            cy: surface.height,
        };
        // SAFETY: the DC holds a bitmap of exactly the size passed; the pointers are to locals.
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&place),
                Some(&size),
                Some(surface.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    /// Show above every ordinary window, without activating it.
    pub fn show(&mut self, fade: bool) {
        if self.visible && !matches!(self.fade, Some(Fade::Out(_))) {
            return;
        }
        self.visible = true;
        if fade {
            self.fade = Some(Fade::In(Instant::now()));
            self.set_timer(FADE, 15);
        }
        let _ = self.present();
        self.place(SWP_SHOWWINDOW);
    }

    pub fn hide(&mut self, fade: bool) {
        if !self.visible || (fade && matches!(self.fade, Some(Fade::Out(_)))) {
            return;
        }
        if fade {
            self.fade = Some(Fade::Out(Instant::now()));
            self.set_timer(FADE, 15);
            return;
        }
        self.visible = false;
        self.fade = None;
        self.surface = None; // drawn again before it shows again
        self.stop_timer(FADE);
        // SAFETY: this thread's own window.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    /// A step of a fade. False for a timer that isn't this one's.
    pub fn fade_tick(&mut self, timer: usize) -> bool {
        if timer != FADE {
            return false;
        }
        match self.fade {
            Some(Fade::Out(since)) if since.elapsed().as_millis() as f32 >= FADE_MS => {
                self.hide(false);
            }
            Some(Fade::In(since)) if since.elapsed().as_millis() as f32 >= FADE_MS => {
                self.fade = None;
                self.stop_timer(FADE);
                let _ = self.present();
            }
            _ => {
                let _ = self.present();
            }
        }
        true
    }

    /// Back above the taskbar; cheap when it already is.
    pub fn raise(&self) {
        if self.visible {
            self.place(SET_WINDOW_POS_FLAGS(0));
        }
    }

    fn place(&self, flags: SET_WINDOW_POS_FLAGS) {
        let flags = flags | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: this thread's own window; no move, resize or activation.
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
    }

    /// Start a repeating timer, or restart it.
    pub fn set_timer(&self, id: usize, ms: u32) {
        // SAFETY: a timer of this thread's own window, without a callback.
        unsafe { SetTimer(Some(self.hwnd), id, ms, None) };
    }

    pub fn stop_timer(&self, id: usize) {
        // SAFETY: as above; stopping one that doesn't run is harmless.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
    }

    /// Keep getting the mouse while a button is held, also outside the window.
    pub fn capture(&self, on: bool) {
        // SAFETY: this thread's own window.
        unsafe {
            if on {
                SetCapture(self.hwnd);
            } else {
                let _ = ReleaseCapture();
            }
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        // SAFETY: this value owns the window, and lives on the thread that made it.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

pub fn set_cursor(hand: bool) {
    // SAFETY: loads a shared system cursor, which is never freed.
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) {
            SetCursor(Some(cursor));
        }
    }
}

pub fn register() -> Result<()> {
    // SAFETY: static strings and a window procedure that lives as long as the program. Without a
    // class cursor Windows leaves the pointer to `set_cursor`.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: w!("ClaudeStatusBar"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
    }
    Ok(())
}

/// Handle messages until [`quit`].
pub fn run() {
    // SAFETY: a standard message loop on the thread that owns the windows.
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
}

pub fn quit() {
    // SAFETY: no preconditions.
    unsafe { PostQuitMessage(0) };
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let (x, y) = (
        i32::from(lparam.0 as i16),
        i32::from((lparam.0 >> 16) as i16),
    );
    let input = match msg {
        WM_TIMER => Input::Timer(wparam.0),
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: `track` is a live value of the size it states.
            let _ = unsafe { TrackMouseEvent(&mut track) };
            Input::Move(x, y)
        }
        WM_MOUSELEAVE => Input::Leave,
        WM_LBUTTONDOWN => Input::LeftDown(x, y),
        WM_LBUTTONUP => Input::LeftUp(x, y),
        WM_RBUTTONUP => Input::RightUp,
        WM_MOUSEWHEEL => Input::Wheel(f32::from((wparam.0 >> 16) as i16) / WHEEL_DELTA as f32),
        WM_CLOSE => Input::Close,
        // SAFETY: forwards the arguments Windows passed in.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    };
    crate::on_input(hwnd, input);
    LRESULT(0)
}
