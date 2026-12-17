//! Text rules of .NET that differ from Rust's.

/// For comparing like StringComparer.OrdinalIgnoreCase: each character upper-cased on its own,
/// never into several, and none turned into an ASCII letter.
pub fn fold(text: &str) -> String {
    text.chars().map(upper).collect()
}

fn upper(c: char) -> char {
    let shifted = |by| char::from_u32(u32::from(c) + by).unwrap_or(c);
    match c {
        '\u{131}' | '\u{17F}' => c,
        // Rust only has the two-character upper case of these.
        '\u{1F80}'..='\u{1F87}' | '\u{1F90}'..='\u{1F97}' | '\u{1FA0}'..='\u{1FA7}' => shifted(8),
        '\u{1FB3}' | '\u{1FC3}' | '\u{1FF3}' => shifted(9),
        _ => {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(one), None) => one,
                _ => c,
            }
        }
    }
}

/// Whether `text` has the ASCII `needle`, in any letter case.
pub fn contains_ascii(text: &str, needle: &str) -> bool {
    rfind_ascii(text, needle).is_some()
}

/// Where the ASCII `needle` last is in `text`, in any letter case.
pub fn rfind_ascii(text: &str, needle: &str) -> Option<usize> {
    text.as_bytes()
        .windows(needle.len())
        .rposition(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

pub fn starts_with_ascii(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

/// `text` without the ASCII `suffix`, matched in any letter case.
pub fn strip_end_ascii<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let at = text.len().checked_sub(suffix.len())?;
    let end = text.get(at..)?;
    end.eq_ignore_ascii_case(suffix).then(|| &text[..at])
}

/// Text from a file's bytes: UTF-8 unless a byte order mark says UTF-16, bad sequences replaced.
pub fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let (pairs, cut) = bytes.as_chunks::<2>();
    char::decode_utf16(pairs.iter().map(|pair| unit(*pair)))
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .chain((!cut.is_empty()).then_some(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// A file name without its folder: what follows the last separator, or the drive of "C:name".
pub fn file_name(path: &str) -> &str {
    if let Some(at) = path.rfind(['\\', '/']) {
        return &path[at + 1..];
    }
    match path.as_bytes() {
        [drive, b':', ..] if drive.is_ascii_alphabetic() => &path[2..],
        _ => path,
    }
}

/// The folder of a path, with "\" separators; None for a drive's root.
/// shortcut: the root of a share counts as a folder, handle "\\server\share" if an editor ever
/// runs right there.
pub fn folder(path: &str) -> Option<String> {
    let path = path.replace('/', "\\");
    let root = match path.as_bytes() {
        [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic() => 3,
        [drive, b':', ..] if drive.is_ascii_alphabetic() => 2,
        [b'\\', ..] => 1,
        _ => 0,
    };
    if path.len() <= root {
        return None;
    }
    let end = path.rfind('\\').unwrap_or(0).max(root);
    Some(path[..root].to_owned() + path[root..end].trim_end_matches('\\'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letter_case_is_folded_per_character() {
        for (a, b, same) in [
            ("ςσ", "ΣΣ", true),
            ("ᾳᾇ", "ᾼᾏ", true),
            ("їжак", "ЇЖАК", true),
            ("ß", "SS", false),
            ("ſ", "s", false),
            ("ı", "I", false),
            ("\u{212A}", "k", false),
        ] {
            assert_eq!(fold(a) == fold(b), same, "{a} {b}");
        }
    }

    #[test]
    fn folders_and_names() {
        assert_eq!(folder("C:/a/b/Code.exe").as_deref(), Some("C:\\a\\b"));
        assert_eq!(folder("C:\\Code.exe").as_deref(), Some("C:\\"));
        assert_eq!(folder("Code.exe").as_deref(), Some(""));
        assert_eq!(folder("C:\\"), None);
        assert_eq!(file_name("x:node.exe"), "node.exe");
        assert_eq!(file_name("c:/x/node.exe"), "node.exe");
    }
}
