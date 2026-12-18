//! The online build's only network code: one GET to Anthropic's usage endpoint (the one behind
//! Claude Code's /usage), over WinHTTP with the system proxy. Host, port and path are constants
//! and redirects are off, so the sign-in token can go nowhere else. The token is read just before
//! the request, set on that request only, and never stored, logged or written anywhere.

use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};

use status_core::files;
use status_core::usage::{Reply, access_token};
use windows::Win32::Networking::WinHttp::*;
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

const MAX_RESPONSE_BYTES: usize = 64 * 1024; // the real response is about 2 KB
const TIMEOUT_MS: i32 = 15_000;

/// Ask the endpoint once, with the token in Claude Code's credentials file. Blocks up to about
/// 15 s per step, so run it off the window thread.
pub fn fetch(credentials: &Path, now_ms: f64) -> Reply {
    let token = files::read_text(credentials)
        .ok()
        .and_then(|text| access_token(&text, now_ms));
    let Some(token) = token else {
        return Reply::NoToken;
    };
    request(&token).unwrap_or_else(|e| {
        let message = e.message();
        Reply::Failed(if message.is_empty() {
            format!("WinHTTP error {}", e.code().0 & 0xFFFF)
        } else {
            message
        })
    })
}

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Result<Self> {
        if raw.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from WinHTTP, is not null, and is closed only here.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn request(token: &str) -> Result<Reply> {
    let agent = HSTRING::from(concat!("ClaudeStatusBar/", env!("CARGO_PKG_VERSION")));
    let headers: Vec<u16> =
        format!("Authorization: Bearer {token}\r\nanthropic-beta: oauth-2025-04-20")
            .encode_utf16()
            .collect();
    // SAFETY: every handle is checked for null and closed by `Handle` after its children (locals
    // drop in reverse order); the strings live through the calls that read them; the buffers
    // passed to WinHTTP are at least as long as the lengths given with them.
    unsafe {
        let none = PCWSTR::null();
        let session = Handle::new(WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            none,
            none,
            0,
        ))?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)?;
        let connect = Handle::new(WinHttpConnect(session.0, w!("api.anthropic.com"), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            w!("/api/oauth/usage"),
            none,
            none,
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let off = (WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES).to_ne_bytes();
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&off))?;
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, null_mut())?;

        let status = number(&request, WINHTTP_QUERY_STATUS_CODE)?;
        if !(200..300).contains(&status) {
            // A date instead of seconds isn't a number, and counts as no Retry-After.
            let retry_after = number(&request, WINHTTP_QUERY_RETRY_AFTER).ok();
            return Ok(Reply::Refused(status as u16, retry_after.map(f64::from)));
        }
        let mut body = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let mut read = 0u32;
            let into = chunk.as_mut_ptr().cast();
            WinHttpReadData(request.0, into, chunk.len() as u32, &mut read)?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > MAX_RESPONSE_BYTES {
                return Ok(Reply::Failed("the response is over 64 KB".into()));
            }
        }
        Ok(Reply::Body(String::from_utf8_lossy(&body).into_owned()))
    }
}

/// A response header as a number.
fn number(request: &Handle, header: u32) -> Result<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let into: *mut u32 = &mut value;
    // SAFETY: `into` points to a u32 and `size` says so; no header name or index is passed.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            header | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(into.cast()),
            &mut size,
            null_mut(),
        )?;
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Sends the real sign-in token to the real endpoint: run by hand with --ignored.
    #[test]
    #[ignore]
    fn asks_the_real_endpoint() {
        let credentials = std::env::home_dir()
            .unwrap()
            .join(".claude/.credentials.json");
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as f64;
        match fetch(&credentials, now_ms) {
            Reply::Body(body) => {
                let root = status_core::json::parse(&body).unwrap();
                let windows = status_core::usage::parse_response(&root).unwrap();
                assert!(windows.is_some(), "unrecognized: {} bytes", body.len());
            }
            other => println!("no body: {other:?}"),
        }
    }
}
