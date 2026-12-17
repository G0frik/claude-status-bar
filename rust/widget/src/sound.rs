//! The chime for a finished turn, played by Windows' own MP3 player (MCI) from a file in the
//! temp folder. The player lives on its own thread, and only while the chime plays.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::thread;
use std::time::Duration;

use windows::Win32::Media::Multimedia::mciSendStringW;
use windows::core::HSTRING;

use crate::log;

const CHIME: &[u8] = include_bytes!("../../../assets/completion.mp3");

static REQUESTED: AtomicBool = AtomicBool::new(false);
static PLAYING: AtomicBool = AtomicBool::new(false);

/// Play from the start, also when it is still playing.
pub fn chime() {
    REQUESTED.store(true, SeqCst);
    if !PLAYING.swap(true, SeqCst) {
        thread::spawn(|| {
            if let Err(e) = play() {
                REQUESTED.store(false, SeqCst);
                log::error(&format!("chime: {e}"));
            }
            PLAYING.store(false, SeqCst);
        });
    }
}

fn play() -> Result<(), String> {
    let path = std::env::temp_dir().join("ClaudeStatusBar.completion.mp3");
    if !path.exists() {
        std::fs::write(&path, CHIME).map_err(|e| e.to_string())?;
    }
    mci(&format!(
        "open \"{}\" type mpegvideo alias chime",
        path.display()
    ))?;
    let played = (|| {
        mci("setaudio chime volume to 700")?;
        while REQUESTED.swap(false, SeqCst) {
            mci("play chime from 0")?;
            while !REQUESTED.load(SeqCst) && mci("status chime mode")? == "playing" {
                thread::sleep(Duration::from_millis(50));
            }
        }
        Ok(())
    })();
    mci("close chime")?;
    played
}

fn mci(command: &str) -> Result<String, String> {
    let mut answer = [0; 128];
    // SAFETY: the command ends in NUL and the buffer is a live slice; no window is notified.
    let code = unsafe { mciSendStringW(&HSTRING::from(command), Some(&mut answer), None) };
    if code != 0 {
        return Err(format!("{command}: MCI error {code}"));
    }
    let end = answer.iter().position(|&c| c == 0).unwrap_or(0);
    Ok(String::from_utf16_lossy(&answer[..end]))
}
