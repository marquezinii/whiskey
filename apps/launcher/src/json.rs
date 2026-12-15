//! Just enough JSON to read what GitHub answers (releases and their files) and to keep the
//! launcher's own small records: a value read from text, looked into by key and index, and
//! written back as text.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Map(BTreeMap<String, Json>),
}

/// What a missing key or a value of another kind reads as.
static NULL: Json = Json::Null;

impl Json {
    /// The value in `text`; none if it is not JSON.
    pub fn parse(text: &str) -> Option<Json> {
        let mut reader = Reader { bytes: text.as_bytes(), at: 0, depth: 0 };
        let value = reader.value()?;
        reader.space();
        (reader.at == reader.bytes.len()).then_some(value)
    }

    /// The value under `key` of a map; `Null` otherwise.
    pub fn get(&self, key: &str) -> &Json {
        match self {
            Json::Map(map) => map.get(key).unwrap_or(&NULL),
            _ => &NULL,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Json::Text(s) => Some(s),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Json::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// A list's values; none for anything else.
    pub fn list(&self) -> &[Json] {
        match self {
            Json::List(values) => values,
            _ => &[],
        }
    }

    pub fn map(&self) -> Option<&BTreeMap<String, Json>> {
        match self {
            Json::Map(map) => Some(map),
            _ => None,
        }
    }

    /// A map of `pairs`.
    pub fn object(pairs: impl IntoIterator<Item = (&'static str, Json)>) -> Json {
        Json::Map(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }

    /// The value as text, a map's keys each on a line of its own.
    pub fn write(&self) -> String {
        let mut out = String::new();
        self.write_into(&mut out, 0);
        out.push('\n');
        out
    }

    fn write_into(&self, out: &mut String, depth: usize) {
        let indent = |out: &mut String, depth: usize| out.push_str(&"  ".repeat(depth));
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Number(n) if n.fract() == 0.0 && n.abs() < 9e15 => out.push_str(&format!("{}", *n as i64)),
            Json::Number(n) => out.push_str(&n.to_string()),
            Json::Text(s) => quote(s, out),
            Json::List(values) if values.is_empty() => out.push_str("[]"),
            Json::List(values) => {
                out.push_str("[\n");
                for (i, value) in values.iter().enumerate() {
                    indent(out, depth + 1);
                    value.write_into(out, depth + 1);
                    out.push_str(if i + 1 < values.len() { ",\n" } else { "\n" });
                }
                indent(out, depth);
                out.push(']');
            }
            Json::Map(map) if map.is_empty() => out.push_str("{}"),
            Json::Map(map) => {
                out.push_str("{\n");
                for (i, (key, value)) in map.iter().enumerate() {
                    indent(out, depth + 1);
                    quote(key, out);
                    out.push_str(": ");
                    value.write_into(out, depth + 1);
                    out.push_str(if i + 1 < map.len() { ",\n" } else { "\n" });
                }
                indent(out, depth);
                out.push('}');
            }
        }
    }
}

fn quote(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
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

/// Values nested deeper than this are refused: an answer is never that deep, and a file made to
/// be would otherwise use up the stack.
const DEEPEST: u32 = 64;

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    depth: u32,
}

impl Reader<'_> {
    fn space(&mut self) {
        while self.bytes.get(self.at).is_some_and(|b| b.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    fn take(&mut self, word: &str) -> Option<()> {
        self.bytes[self.at..].starts_with(word.as_bytes()).then(|| self.at += word.len())
    }

    fn value(&mut self) -> Option<Json> {
        self.space();
        match *self.bytes.get(self.at)? {
            b'n' => self.take("null").map(|()| Json::Null),
            b't' => self.take("true").map(|()| Json::Bool(true)),
            b'f' => self.take("false").map(|()| Json::Bool(false)),
            b'"' => self.string().map(Json::Text),
            b'[' => {
                self.nest()?;
                self.at += 1;
                let mut values = Vec::new();
                loop {
                    self.space();
                    if self.bytes.get(self.at) == Some(&b']') {
                        break;
                    }
                    if !values.is_empty() {
                        self.take(",")?;
                    }
                    values.push(self.value()?);
                }
                self.at += 1;
                self.depth -= 1;
                Some(Json::List(values))
            }
            b'{' => {
                self.nest()?;
                self.at += 1;
                let mut map = BTreeMap::new();
                loop {
                    self.space();
                    if self.bytes.get(self.at) == Some(&b'}') {
                        break;
                    }
                    if !map.is_empty() {
                        self.take(",")?;
                        self.space();
                    }
                    let key = self.string()?;
                    self.space();
                    self.take(":")?;
                    map.insert(key, self.value()?);
                }
                self.at += 1;
                self.depth -= 1;
                Some(Json::Map(map))
            }
            _ => {
                let start = self.at;
                while self.bytes.get(self.at).is_some_and(|b| matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
                    self.at += 1;
                }
                std::str::from_utf8(&self.bytes[start..self.at]).ok()?.parse().ok().map(Json::Number)
            }
        }
    }

    fn nest(&mut self) -> Option<()> {
        self.depth += 1;
        (self.depth <= DEEPEST).then_some(())
    }

    fn hex4(&mut self) -> Option<u32> {
        let digits = std::str::from_utf8(self.bytes.get(self.at..self.at + 4)?).ok()?;
        self.at += 4;
        u32::from_str_radix(digits, 16).ok()
    }

    fn string(&mut self) -> Option<String> {
        if self.bytes.get(self.at) != Some(&b'"') {
            return None;
        }
        self.at += 1;
        let mut out = Vec::new();
        loop {
            let b = *self.bytes.get(self.at)?;
            self.at += 1;
            match b {
                b'"' => break,
                b'\\' => {
                    let escaped = *self.bytes.get(self.at)?;
                    self.at += 1;
                    let c = match escaped {
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let mut code = self.hex4()?;
                            // Two halves of one character beyond the first 65,536.
                            if (0xD800..0xDC00).contains(&code) && self.bytes[self.at..].starts_with(b"\\u") {
                                self.at += 2;
                                let low = self.hex4()?;
                                code = 0x10000 + ((code - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            char::from_u32(code).unwrap_or('\u{fffd}')
                        }
                        other => other as char,
                    };
                    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                b => out.push(b),
            }
        }
        String::from_utf8(out).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_and_looked_into() {
        let text = r#" {"tag_name": "v1.2.0", "prerelease": false, "assets": [
            {"name": "a.zip", "size": 1234, "browser_download_url": "https:\/\/x\/a.zip"},
            {"name": "café 🍺.txt", "size": 2.5e3}], "body": "line\n\"two\"", "none": null} "#;
        let json = Json::parse(text).expect("JSON");
        assert_eq!(json.get("tag_name").text(), Some("v1.2.0"));
        assert_eq!(json.get("prerelease").bool(), Some(false));
        let assets = json.get("assets").list();
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[0].get("browser_download_url").text(), Some("https://x/a.zip"));
        assert_eq!(assets[0].get("size").number(), Some(1234.0));
        assert_eq!(assets[1].get("name").text(), Some("café 🍺.txt"));
        assert_eq!(assets[1].get("size").number(), Some(2500.0));
        assert_eq!(json.get("body").text(), Some("line\n\"two\""));
        assert_eq!(json.get("none"), &Json::Null);
        assert_eq!(json.get("absent").get("deeper").text(), None);
    }

    #[test]
    fn what_is_not_json_is_refused() {
        for bad in ["", "{", "[1,]x", "{\"a\" 1}", "nul", "\"open", "[1] 2", "{\"a\":1,}x"] {
            assert_eq!(Json::parse(bad), None, "{bad}");
        }
        assert_eq!(Json::parse(&"[".repeat(1000)), None, "too deep");
    }

    #[test]
    fn a_record_written_is_read_back() {
        let record = Json::object([
            ("name", Json::Text("a \"mod\"\\\n".to_owned())),
            ("files", Json::List(vec![Json::Text("bin\\x.dll".to_owned()), Json::Number(3.0)])),
            ("on", Json::Bool(true)),
            ("empty", Json::List(Vec::new())),
        ]);
        let text = record.write();
        assert_eq!(Json::parse(&text), Some(record));
        assert!(text.contains("\"on\": true"));
    }
}
