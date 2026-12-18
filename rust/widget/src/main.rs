#![windows_subsystem = "windows"]
#![deny(unsafe_code)]
//! Claude Status Bar: a pill in the taskbar that shows what Claude Code's sessions are doing.

mod app;
#[allow(unsafe_code)]
mod gfx;
#[allow(unsafe_code)]
mod layer;
mod log;
mod logic;
#[allow(unsafe_code)]
mod menu;
#[cfg(feature = "online")]
#[allow(unsafe_code)]
mod net;
mod opener;
#[allow(unsafe_code)]
mod os;
mod panel;
mod pill;
#[allow(unsafe_code)]
mod sound;
mod tip;
mod toast;

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use app::App;
use layer::Input;
use windows::Win32::Foundation::HWND;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

fn data_folder() -> PathBuf {
    home().join(".claude").join("statusbar")
}

/// Use the app, unless it is in use already: a message Windows delivers in the middle of an
/// update is dropped, and the next tick catches up.
fn with_app<T>(act: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(act))
}

/// Everything a window gets. A panic is logged by the hook and must not reach Windows.
fn on_input(hwnd: HWND, input: Input) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let menu = with_app(|app| app.input(hwnd, input)).flatten();
        // The menu waits for a choice while timers keep the app going, so nothing is held here.
        if let Some((corner, items)) = menu {
            let chosen = menu::show(hwnd, corner, items);
            with_app(|app| app.menu_closed(chosen));
        }
    }));
}

fn main() -> windows::core::Result<()> {
    if !os::only_instance()? {
        return Ok(());
    }
    std::panic::set_hook(Box::new(|panic| log::error(&panic.to_string())));
    os::start_com()?;
    layer::register()?;
    let app = App::new(home(), data_folder())?;
    APP.set(Some(app));
    with_app(App::start);
    layer::run();
    APP.take(); // closes the windows and releases COM objects before the thread ends
    Ok(())
}
