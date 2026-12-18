//! Short weekday names from Windows' own ICU library, where .NET takes them from. The older
//! Windows functions give other ones ("Пт" for "пт"). The library is loaded for one call and let
//! go again, so it doesn't stay in the widget's memory.

use std::ffi::{CString, c_char, c_void};
use std::mem::transmute;
use std::ptr::null;

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{HSTRING, s, w};

type Open = unsafe extern "C" fn(
    time_style: i32,
    date_style: i32,
    locale: *const c_char,
    zone: *const u16,
    zone_length: i32,
    pattern: *const u16,
    pattern_length: i32,
    status: *mut i32,
) -> *mut c_void;
type Symbols = unsafe extern "C" fn(*const c_void, i32, i32, *mut u16, i32, *mut i32) -> i32;
type Close = unsafe extern "C" fn(*mut c_void);

const UDAT_DEFAULT: i32 = 2;
const UDAT_STANDALONE_SHORT_WEEKDAYS: i32 = 14;

struct Library(HMODULE);

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: loaded by `weekdays`, and nothing from it outlives this value.
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

/// Sunday first; None on a Windows without ICU (before 10 version 1903).
pub fn weekdays(locale: &HSTRING) -> Option<[String; 7]> {
    let locale = CString::new(String::from_utf16_lossy(locale)).ok()?;
    // SAFETY: the name is a literal ending in NUL; only the system folder is searched.
    let library =
        Library(unsafe { LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()? });
    let find = |name| {
        // SAFETY: the name ends in NUL and the library is loaded.
        unsafe { GetProcAddress(library.0, name) }
    };
    // SAFETY: the types are those of udat.h, whose functions are stable C API.
    let open: Open = unsafe { transmute(find(s!("udat_open"))?) };
    // SAFETY: as above.
    let symbols: Symbols = unsafe { transmute(find(s!("udat_getSymbols"))?) };
    // SAFETY: as above.
    let close: Close = unsafe { transmute(find(s!("udat_close"))?) };
    let mut status = 0; // above 0 is an error, below a warning
    // SAFETY: the locale ends in NUL; null with length 0 means the default zone and no pattern.
    let format = unsafe {
        let style = UDAT_DEFAULT;
        open(
            style,
            style,
            locale.as_ptr(),
            null(),
            0,
            null(),
            0,
            &mut status,
        )
    };
    if format.is_null() || status > 0 {
        return None;
    }
    let names = std::array::from_fn(|day| {
        let mut name = [0; 80];
        // SAFETY: `format` is open, and the buffer has the length given. Days count from 1.
        let length = unsafe {
            let kind = UDAT_STANDALONE_SHORT_WEEKDAYS;
            symbols(
                format,
                kind,
                day as i32 + 1,
                name.as_mut_ptr(),
                80,
                &mut status,
            )
        };
        let length = usize::try_from(length).unwrap_or(0).min(name.len());
        String::from_utf16_lossy(&name[..length])
    });
    // SAFETY: opened above, and closed once.
    unsafe { close(format) };
    (status <= 0).then_some(names)
}
