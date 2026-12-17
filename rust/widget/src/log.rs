//! usage.log and open.log beside the program, started afresh past a size cap, and errors in the
//! hooks' log when asked for.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;

use crate::os;

const MAX_BYTES: u64 = 512 * 1024;

/// Where the usage bars' numbers come from.
pub fn usage(line: &str) {
    beside_program("usage.log", line);
}

/// One line per click that tried to open a chat tab. Never window titles.
pub fn open(line: &str) {
    beside_program("open.log", line);
}

fn beside_program(name: &str, line: &str) {
    static GATE: Mutex<()> = Mutex::new(());
    let _gate = GATE.lock();
    if let Ok(exe) = std::env::current_exe() {
        let _ = write(&exe.with_file_name(name), line);
    }
}

fn write(path: &Path, line: &str) -> io::Result<()> {
    if fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES) {
        fs::remove_file(path)?;
    }
    append(path, &format!("{}  {line}\r\n", os::local_time()))
}

fn append(path: &Path, text: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(text.as_bytes())
}

/// A failure the widget carries on after. Kept only with CLAUDE_STATUSBAR_DEBUG=1.
pub fn error(error: &str) {
    if std::env::var_os("CLAUDE_STATUSBAR_DEBUG").is_some_and(|v| v == "1") {
        let data = crate::data_folder();
        let _ = fs::create_dir_all(&data);
        let line = format!("{} [app] {error}\n", os::local_time_precise());
        let _ = append(&data.join("hooks.log"), &line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_starts_afresh_past_the_cap() {
        let path = std::env::temp_dir().join(format!("csb-log-{}.log", std::process::id()));
        write(&path, "first").unwrap();
        write(&path, "second").unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(&lines[0][19..], "  first");
        fs::write(&path, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        write(&path, "again").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap().len(), 19 + 7 + 2);
        fs::remove_file(&path).unwrap();
    }
}
