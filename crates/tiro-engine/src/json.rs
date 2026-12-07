//! JSON read and written by hand: the commands on the worker's stdin, what llama-server and
//! GitHub answer, the release notes kept on disk. A parser of its own keeps `serde` out of the
//! worker's executable (a twelfth of it); the app, which has `serde` through NSH anyway, reads
//! the worker's lines with it (the `serde` feature).

/// A JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

static NULL: Json = Json::Null;

impl Json {
    /// The value `text` holds, and nothing after it.
    pub fn parse(text: &str) -> Result<Json, String> {
        let mut p = Parser { s: text.as_bytes(), at: 0 };
        let value = p.value(0)?;
        p.space();
        if p.at == p.s.len() { Ok(value) } else { Err(p.bad("more after the value")) }
    }

    /// What a map holds under `key`; `Null` when it has none, or is no map.
    pub fn get(&self, key: &str) -> &Json {
        match self {
            Json::Map(m) => m.iter().find(|(k, _)| k == key).map_or(&NULL, |(_, v)| v),
            _ => &NULL,
        }
    }

    /// Item `i` of a list; `Null` when it has none, or is no list.
    pub fn at(&self, i: usize) -> &Json {
        self.list().and_then(|l| l.get(i)).unwrap_or(&NULL)
    }

    pub fn text(&self) -> Option<&str> {
        if let Json::Text(s) = self { Some(s) } else { None }
    }

    pub fn bool(&self) -> Option<bool> {
        if let Json::Bool(b) = self { Some(*b) } else { None }
    }

    /// A whole number that is not negative.
    pub fn u64(&self) -> Option<u64> {
        match self {
            Json::Number(n) if *n >= 0.0 && n.fract() == 0.0 => Some(*n as u64),
            _ => None,
        }
    }

    pub fn list(&self) -> Option<&[Json]> {
        if let Json::List(l) = self { Some(l) } else { None }
    }

    /// A text, or nothing where the value is `null` or missing: an optional field. `Err`
    /// for any other value.
    pub(crate) fn maybe_text(&self) -> Result<Option<String>, ()> {
        match self {
            Json::Null => Ok(None),
            Json::Text(s) => Ok(Some(s.clone())),
            _ => Err(()),
        }
    }
}

/// `s` as JSON writes a text, quotes included.
pub fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    quote(&mut out, s);
    out
}

/// Adds `s` to `out` as JSON writes a text, quotes included.
pub fn quote(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Nested deeper than this, a text is not one of ours.
const DEEPEST: usize = 64;

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn bad(&self, what: &str) -> String {
        format!("not JSON: {what} at byte {}", self.at)
    }

    fn space(&mut self) {
        while matches!(self.s.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    /// Passes `word` when it comes next.
    fn eat(&mut self, word: &str) -> bool {
        let there = self.s[self.at..].starts_with(word.as_bytes());
        if there {
            self.at += word.len();
        }
        there
    }

    fn value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > DEEPEST {
            return Err(self.bad("nested too deep"));
        }
        self.space();
        match self.s.get(self.at) {
            Some(b'{') => self.items(depth, b'}').map(Json::Map),
            Some(b'[') => self
                .items(depth, b']')
                .map(|items| Json::List(items.into_iter().map(|(_, v)| v).collect())),
            Some(b'"') => self.text().map(Json::Text),
            _ if self.eat("null") => Ok(Json::Null),
            _ if self.eat("true") => Ok(Json::Bool(true)),
            _ if self.eat("false") => Ok(Json::Bool(false)),
            _ => {
                let from = self.at;
                while matches!(self.s.get(self.at), Some(b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
                    self.at += 1;
                }
                // Only ASCII was passed: it is a text of its own.
                std::str::from_utf8(&self.s[from..self.at])
                    .ok()
                    .and_then(|n| n.parse().ok())
                    .map(Json::Number)
                    .ok_or_else(|| self.bad("no value"))
            }
        }
    }

    /// What a map (to `}`) or a list (to `]`) holds; a list's items have no key.
    fn items(&mut self, depth: usize, end: u8) -> Result<Vec<(String, Json)>, String> {
        self.at += 1;
        let mut items = Vec::new();
        loop {
            self.space();
            if self.s.get(self.at) == Some(&end) && items.is_empty() {
                break;
            }
            let key = if end == b'}' {
                let key = self.text()?;
                self.space();
                if !self.eat(":") {
                    return Err(self.bad("no ':' after a key"));
                }
                key
            } else {
                String::new()
            };
            items.push((key, self.value(depth + 1)?));
            self.space();
            if self.s.get(self.at) == Some(&end) {
                break;
            }
            if !self.eat(",") {
                return Err(self.bad("no ',' between two items"));
            }
        }
        self.at += 1;
        Ok(items)
    }

    fn text(&mut self) -> Result<String, String> {
        if !self.eat("\"") {
            return Err(self.bad("no text"));
        }
        let mut out = Vec::new();
        loop {
            let Some(&b) = self.s.get(self.at) else {
                return Err(self.bad("a text without its end"));
            };
            self.at += 1;
            match b {
                // The bytes came from a `str` and were cut only at ASCII.
                b'"' => return String::from_utf8(out).map_err(|_| self.bad("a broken text")),
                b'\\' => {
                    let escaped = self.s.get(self.at).copied();
                    self.at += 1;
                    let c = match escaped {
                        Some(b'"') => '"',
                        Some(b'\\') => '\\',
                        Some(b'/') => '/',
                        Some(b'b') => '\u{8}',
                        Some(b'f') => '\u{c}',
                        Some(b'n') => '\n',
                        Some(b'r') => '\r',
                        Some(b't') => '\t',
                        Some(b'u') => {
                            let mut code = self.hex()?;
                            // A character beyond 16 bits comes as two halves.
                            if (0xD800..0xDC00).contains(&code) && self.eat("\\u") {
                                let low = self.hex()?;
                                if !(0xDC00..0xE000).contains(&low) {
                                    return Err(self.bad("half a character"));
                                }
                                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            }
                            char::from_u32(code).ok_or_else(|| self.bad("no such character"))?
                        }
                        _ => return Err(self.bad("no such escape")),
                    };
                    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                0..=0x1F => return Err(self.bad("a control character in a text")),
                b => out.push(b),
            }
        }
    }

    /// The four hexadecimal digits of a `\u` escape.
    fn hex(&mut self) -> Result<u32, String> {
        let digits = self.s.get(self.at..self.at + 4).and_then(|d| std::str::from_utf8(d).ok());
        let code = digits.and_then(|d| u32::from_str_radix(d, 16).ok()).ok_or_else(|| self.bad("no such escape"))?;
        self.at += 4;
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_serde_writes() {
        let value = serde_json::json!({
            "a": [1, -2.5, 1e-7, 18014398509481984u64, true, false, null],
            "text": "él dijo \"hola\"\n\t\\ \u{1} \u{1F600} /",
            "empty": {"list": [], "map": {}},
        });
        for written in [value.to_string(), serde_json::to_string_pretty(&value).unwrap()] {
            let read = Json::parse(&written).unwrap();
            assert_eq!(read.get("a").at(1), &Json::Number(-2.5));
            assert_eq!(read.get("a").at(3).u64(), Some(18014398509481984));
            assert_eq!(read.get("a").at(1).u64(), None);
            assert_eq!(read.get("a").at(4).bool(), Some(true));
            assert_eq!(read.get("a").at(6), &Json::Null);
            assert_eq!(read.get("text").text(), value["text"].as_str());
            assert_eq!(read.get("empty").get("list").list(), Some(&[][..]));
            assert_eq!(read.get("empty").get("map"), &Json::Map(vec![]));
            assert_eq!(read.get("none").get("deeper").at(3), &Json::Null);
        }
        assert_eq!(Json::parse(r#""\ud83d\ude00 \u00e9""#).unwrap().text(), Some("\u{1F600} é"));
    }

    #[test]
    fn serde_reads_the_texts_it_writes() {
        for text in ["", "él dijo \"hola\"\n\t\\ / \r", "\u{0}\u{1}\u{1f}\u{7f}", "\u{1F600} \u{2028}"] {
            assert_eq!(serde_json::from_str::<String>(&quoted(text)).unwrap(), text);
        }
    }

    #[test]
    fn refuses_what_is_not_json() {
        for text in ["", "nonsense", "{", "[1,]", "{\"a\":1,}", "{\"a\" 1}", "[1 2]", "\"open", "\"\\x\"", "1 2", "{\"a\":1}x", "\"\\ud800\""] {
            assert!(Json::parse(text).is_err(), "{text}");
        }
        assert!(Json::parse(&"[".repeat(DEEPEST + 2)).is_err());
    }
}
