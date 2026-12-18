//! Files the hooks, Claude Code and the widget share; see src/SharedFile.cs for why writers retry.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, io, thread};

/// A file's text. Rust opens files with read, write and delete sharing, so a hook deleting the
/// file meanwhile is not blocked.
pub fn read_text(path: &Path) -> io::Result<String> {
    Ok(crate::text::decode(&fs::read(path)?))
}

/// When a file was last written; None when there is no such file.
pub fn written(path: &Path) -> Option<SystemTime> {
    let info = fs::metadata(path).ok()?;
    if info.is_dir() {
        return None;
    }
    info.modified().ok()
}

/// The files, not folders, in a folder; none when it can't be read.
pub fn files_in(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

/// Move `source` over `target`, retrying for up to about a second while another process holds
/// the target open.
fn replace(source: &Path, target: &Path) -> io::Result<()> {
    for attempt in 1..20 {
        if fs::rename(source, target).is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(5 * attempt));
    }
    fs::rename(source, target)
}

/// Replace a file's content so that a reader sees the old text or the new one, never a part.
pub fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    fs::write(&tmp, text)?;
    replace(Path::new(&tmp), path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readers_never_see_a_partial_file() {
        let dir = std::env::temp_dir().join(format!("status-core-{}", std::process::id()));
        let path = dir.join("shared.json");
        let text = |i: usize| format!("{i}:{}", "x".repeat(4096));
        write_atomically(&path, &text(0)).unwrap();
        thread::scope(|s| {
            let writer =
                s.spawn(|| (1..200).for_each(|i| write_atomically(&path, &text(i)).unwrap()));
            let mut reads = 0;
            while !writer.is_finished() {
                // A read can fail while the file is being swapped; it must not be cut short.
                if let Ok(seen) = read_text(&path) {
                    let i = seen.split(':').next().unwrap().parse().unwrap();
                    assert_eq!(seen, text(i));
                    reads += 1;
                }
            }
            assert!(reads > 0);
        });
        assert_eq!(read_text(&path).unwrap(), text(199));
        assert_eq!(files_in(&dir).len(), 1, "a temporary file was left");
        fs::remove_dir_all(&dir).unwrap();
    }
}
