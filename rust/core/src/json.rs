//! JSON read and written the way System.Text.Json does. Not serde_json, which refuses a whole
//! file over one lone surrogate (the original fails only when that string is read), drops how a
//! number was written, and formats and escapes differently.

use std::borrow::Cow;

use crate::Invalid;

const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    Null,
    Bool(bool),
    /// As written: usage.json is compared by its text.
    Number(&'a str),
    /// None when it holds a lone surrogate.
    Text(Option<Cow<'a, str>>),
    Array(Vec<Value<'a>>),
    Object(Vec<(Name<'a>, Value<'a>)>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Name<'a> {
    Good(Cow<'a, str>),
    /// As written, with a lone surrogate in it.
    Broken(&'a str),
}

impl Name<'_> {
    /// Whether this is `key`. A broken name is an error where JsonElement gets to decode it: when
    /// it is the longer one and equals `key` up to its first backslash.
    fn is(&self, key: &str) -> Result<bool, Invalid> {
        match self {
            Name::Good(name) => Ok(name == key),
            Name::Broken(raw) => {
                let plain = raw.split('\\').next().unwrap_or_default();
                let decoded = raw.len() > key.len() && plain.len() < key.len();
                if decoded && key.starts_with(plain) {
                    return Err(Invalid);
                }
                Ok(false)
            }
        }
    }
}

impl<'a> Value<'a> {
    /// A property of an object (the last one when repeated); an error on anything else.
    pub fn get(&self, key: &str) -> Result<Option<&Value<'a>>, Invalid> {
        match self {
            Value::Object(all) => {
                for (name, value) in all.iter().rev() {
                    if name.is(key)? {
                        return Ok(Some(value));
                    }
                }
                Ok(None)
            }
            _ => Err(Invalid),
        }
    }

    /// The text of a string property, "" when it is missing or something else.
    pub fn text(&self, key: &str) -> Result<String, Invalid> {
        match self.get(key)? {
            Some(Value::Text(text)) => text.as_deref().map(str::to_owned).ok_or(Invalid),
            _ => Ok(String::new()),
        }
    }

    /// A number property, None when it is missing or something else.
    pub fn number(&self, key: &str) -> Result<Option<f64>, Invalid> {
        Ok(self.get(key)?.and_then(Value::as_f64))
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(raw) => raw.parse().ok(),
            _ => None,
        }
    }

    pub fn write(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Number(raw) => out.push_str(raw),
            Value::Text(text) => out.push_str(&quote(text.as_deref().unwrap_or("\u{FFFD}"))),
            Value::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Value::Object(all) => {
                out.push('{');
                for (i, (name, value)) in all.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&match name {
                        Name::Good(name) => quote(name),
                        Name::Broken(raw) => quote(raw),
                    });
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

/// `text` as a JSON string; everything outside plain ASCII, and what HTML gives meaning to, is
/// escaped.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ' '..='~' if !"\"&'+<>`".contains(c) => out.push(c),
            _ => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{unit:04X}"));
                }
            }
        }
    }
    out.push('"');
    out
}

/// The shortest text that reads back as `x`, with an exponent only from 1E+17 up and below 0.0001.
pub fn number(x: f64) -> String {
    let scientific = format!("{x:e}");
    let Some((digits, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    match exponent.parse::<i32>() {
        Ok(e) if e >= 17 => format!("{digits}E+{e:02}"),
        Ok(e) if e < -4 => format!("{digits}E-{:02}", -e),
        _ => format!("{x}"),
    }
}

pub fn parse(text: &str) -> Result<Value<'_>, Invalid> {
    let mut p = Parser {
        text,
        at: 0,
        depth: 0,
    };
    let value = p.value()?;
    p.space();
    if p.at == text.len() {
        Ok(value)
    } else {
        Err(Invalid)
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn next(&mut self) -> Result<u8, Invalid> {
        let b = self.peek().ok_or(Invalid)?;
        self.at += 1;
        Ok(b)
    }

    fn eat(&mut self, b: u8) -> bool {
        let found = self.peek() == Some(b);
        self.at += usize::from(found);
        found
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    fn value(&mut self) -> Result<Value<'a>, Invalid> {
        self.space();
        match self.peek().ok_or(Invalid)? {
            b'{' => self.nested(b'}', Self::property).map(Value::Object),
            b'[' => self.nested(b']', Self::value).map(Value::Array),
            b'"' => Ok(Value::Text(self.string()?)),
            b't' => self.word("true", Value::Bool(true)),
            b'f' => self.word("false", Value::Bool(false)),
            b'n' => self.word("null", Value::Null),
            _ => self.number(),
        }
    }

    fn property(&mut self) -> Result<(Name<'a>, Value<'a>), Invalid> {
        self.space();
        let start = self.at + 1;
        let name = match self.string()? {
            Some(name) => Name::Good(name),
            None => Name::Broken(&self.text[start..self.at - 1]),
        };
        self.space();
        if !self.eat(b':') {
            return Err(Invalid);
        }
        Ok((name, self.value()?))
    }

    fn nested<T>(
        &mut self,
        end: u8,
        item: fn(&mut Self) -> Result<T, Invalid>,
    ) -> Result<Vec<T>, Invalid> {
        self.at += 1;
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Invalid);
        }
        let mut all = Vec::new();
        self.space();
        if !self.eat(end) {
            loop {
                all.push(item(self)?);
                self.space();
                if self.eat(end) {
                    break;
                }
                if !self.eat(b',') {
                    return Err(Invalid);
                }
            }
        }
        self.depth -= 1;
        Ok(all)
    }

    fn word(&mut self, word: &str, value: Value<'a>) -> Result<Value<'a>, Invalid> {
        if !self.text[self.at..].starts_with(word) {
            return Err(Invalid);
        }
        self.at += word.len();
        Ok(value)
    }

    fn digits(&mut self) -> Result<(), Invalid> {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        if self.at > start {
            Ok(())
        } else {
            Err(Invalid)
        }
    }

    fn number(&mut self) -> Result<Value<'a>, Invalid> {
        let start = self.at;
        self.eat(b'-');
        if !self.eat(b'0') {
            self.digits()?;
        }
        if self.eat(b'.') {
            self.digits()?;
        }
        if self.eat(b'e') || self.eat(b'E') {
            if !self.eat(b'+') {
                self.eat(b'-');
            }
            self.digits()?;
        }
        Ok(Value::Number(&self.text[start..self.at]))
    }

    /// None for a string with a lone surrogate.
    fn string(&mut self) -> Result<Option<Cow<'a, str>>, Invalid> {
        if !self.eat(b'"') {
            return Err(Invalid);
        }
        let mut start = self.at;
        let mut built = String::new();
        let mut lone = false;
        loop {
            match self.next()? {
                b'"' => {
                    let rest = &self.text[start..self.at - 1];
                    if lone {
                        return Ok(None);
                    }
                    if built.is_empty() {
                        return Ok(Some(Cow::Borrowed(rest)));
                    }
                    built.push_str(rest);
                    return Ok(Some(Cow::Owned(built)));
                }
                b'\\' => {
                    built.push_str(&self.text[start..self.at - 1]);
                    match self.escape()? {
                        Some(c) => built.push(c),
                        None => lone = true,
                    }
                    start = self.at;
                }
                0..0x20 => return Err(Invalid),
                _ => {}
            }
        }
    }

    /// The character after a backslash; None for a lone surrogate.
    fn escape(&mut self) -> Result<Option<char>, Invalid> {
        Ok(Some(match self.next()? {
            c @ (b'"' | b'\\' | b'/') => char::from(c),
            b'b' => '\u{8}',
            b'f' => '\u{C}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let first = self.hex()?;
                if !(0xD800..0xDC00).contains(&first) {
                    return Ok(char::from_u32(first));
                }
                let after = self.at;
                if self.eat(b'\\') && self.eat(b'u') {
                    let second = self.hex()?;
                    if (0xDC00..0xE000).contains(&second) {
                        let c = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                        return Ok(char::from_u32(c));
                    }
                }
                self.at = after;
                return Ok(None);
            }
            _ => return Err(Invalid),
        }))
    }

    fn hex(&mut self) -> Result<u32, Invalid> {
        (0..4).try_fold(0, |value, _| {
            let digit = char::from(self.next()?).to_digit(16).ok_or(Invalid)?;
            Ok(value * 16 + digit)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // What .NET 9 printed for the same doubles.
    #[test]
    fn numbers_print_as_in_dotnet() {
        for (x, expected) in [
            (-0.0, "-0"),
            (0.0001, "0.0001"),
            (0.00012, "0.00012"),
            (0.00001, "1E-05"),
            (5e-324, "5E-324"),
            (1e16, "10000000000000000"),
            (12345678901234567.0, "12345678901234568"),
            (1e17, "1E+17"),
            (-1e17, "-1E+17"),
            (123456789012345678.0, "1.2345678901234568E+17"),
            (f64::MAX, "1.7976931348623157E+308"),
        ] {
            assert_eq!(number(x), expected);
        }
    }

    #[test]
    fn a_lone_surrogate_fails_only_when_read() {
        let doc = parse(r#"{"bad":"\ud83d","good":"\ud83d\ude00","n":1.50}"#).unwrap();
        assert_eq!(doc.text("bad"), Err(Invalid));
        assert_eq!(doc.text("good").as_deref(), Ok("😀"));
        assert_eq!(doc.get("n"), Ok(Some(&Value::Number("1.50"))));
        assert_eq!(parse("[]").unwrap().get("x"), Err(Invalid));

        let doc = parse(r#"{"ts":1,"s\ud83d":2}"#).unwrap();
        assert_eq!(doc.get("state"), Err(Invalid));
        assert_eq!(doc.number("ts"), Ok(Some(1.0)));
    }
}
