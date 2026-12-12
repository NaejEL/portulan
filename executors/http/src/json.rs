//! The strict JSON profile of `docs/protocol/executor-base.md` (EB-10 to EB-16) and
//! a small encoder. No dependency.
//!
//! The parser rejects: duplicate keys, trailing data, anything but one object, `\u0000`
//! and raw control characters in strings, lone surrogate escapes, nesting deeper than
//! 20 levels, object names outside `[A-Za-z0-9_-]+` and invalid UTF-8.

use std::collections::HashSet;

/// Deepest nesting allowed; the outermost object is level 1 (EB-14).
pub const MAX_DEPTH: usize = 20;

/// A JSON value. Numbers keep their text, so that integers stay exact.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

/// The only parse error: the text breaks the strict profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Malformed;

impl Value {
    /// The member `key` of an object.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Obj(m) => Some(m),
            _ => None,
        }
    }

    /// A number written as a plain integer (no fraction, no exponent, no sign
    /// other than a leading minus).
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Num(t) if !t.contains(['.', 'e', 'E']) => t.parse().ok(),
            _ => None,
        }
    }

    /// A non-negative plain integer.
    pub fn as_u64(&self) -> Option<u64> {
        self.as_i64().and_then(|n| u64::try_from(n).ok())
    }

    pub fn string(s: impl Into<String>) -> Value {
        Value::Str(s.into())
    }

    pub fn int(n: i64) -> Value {
        Value::Num(n.to_string())
    }

    /// An object from a list of members, in order.
    pub fn object(members: Vec<(&str, Value)>) -> Value {
        Value::Obj(members.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    /// Compact JSON text (no whitespace, no LF).
    pub fn encode(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(true) => out.push_str("true"),
            Value::Bool(false) => out.push_str("false"),
            Value::Num(t) => out.push_str(t),
            Value::Str(s) => write_string(s, out),
            Value::Arr(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write(out);
                }
                out.push(']');
            }
            Value::Obj(m) => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_string(k, out);
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if u32::from(c) < 0x20 || c == '\u{7f}' => {
                out.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Parses one line under the strict profile. The text must be one JSON object, with
/// optional white space around it.
pub fn parse(input: &[u8]) -> Result<Value, Malformed> {
    let text = std::str::from_utf8(input).map_err(|_| Malformed)?;
    let mut p = Parser {
        b: text.as_bytes(),
        i: 0,
    };
    p.ws();
    if p.peek() != Some(b'{') {
        return Err(Malformed);
    }
    let v = p.value(0)?;
    p.ws();
    if p.i != p.b.len() {
        return Err(Malformed);
    }
    Ok(v)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> Result<(), Malformed> {
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(Malformed)
        }
    }

    fn literal(&mut self, word: &[u8]) -> Result<(), Malformed> {
        if self.b[self.i..].starts_with(word) {
            self.i += word.len();
            Ok(())
        } else {
            Err(Malformed)
        }
    }

    /// `level` is the nesting level of the container that holds this value.
    fn value(&mut self, level: usize) -> Result<Value, Malformed> {
        self.ws();
        match self.peek().ok_or(Malformed)? {
            b'{' => self.object(level + 1),
            b'[' => self.array(level + 1),
            b'"' => Ok(Value::Str(self.string()?)),
            b't' => self.literal(b"true").map(|()| Value::Bool(true)),
            b'f' => self.literal(b"false").map(|()| Value::Bool(false)),
            b'n' => self.literal(b"null").map(|()| Value::Null),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(Malformed),
        }
    }

    fn object(&mut self, level: usize) -> Result<Value, Malformed> {
        if level > MAX_DEPTH {
            return Err(Malformed);
        }
        self.eat(b'{')?;
        let mut members: Vec<(String, Value)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        self.ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(Value::Obj(members));
        }
        loop {
            self.ws();
            if self.peek() != Some(b'"') {
                return Err(Malformed);
            }
            let key = self.string()?;
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
            {
                return Err(Malformed);
            }
            if !seen.insert(key.clone()) {
                return Err(Malformed);
            }
            self.ws();
            self.eat(b':')?;
            let v = self.value(level)?;
            members.push((key, v));
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(Value::Obj(members));
                }
                _ => return Err(Malformed),
            }
        }
    }

    fn array(&mut self, level: usize) -> Result<Value, Malformed> {
        if level > MAX_DEPTH {
            return Err(Malformed);
        }
        self.eat(b'[')?;
        let mut items = Vec::new();
        self.ws();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok(Value::Arr(items));
        }
        loop {
            items.push(self.value(level)?);
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Ok(Value::Arr(items));
                }
                _ => return Err(Malformed),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, Malformed> {
        let mut n = 0u32;
        for _ in 0..4 {
            let c = self.peek().ok_or(Malformed)?;
            let d = char::from(c).to_digit(16).ok_or(Malformed)?;
            n = n * 16 + d;
            self.i += 1;
        }
        Ok(n)
    }

    fn string(&mut self) -> Result<String, Malformed> {
        self.eat(b'"')?;
        let mut out = String::new();
        loop {
            let start = self.i;
            while let Some(c) = self.peek() {
                if c == b'"' || c == b'\\' || c < 0x20 {
                    break;
                }
                self.i += 1;
            }
            // The input is valid UTF-8 and the run stops at an ASCII byte, so the
            // slice is valid too.
            out.push_str(std::str::from_utf8(&self.b[start..self.i]).map_err(|_| Malformed)?);
            match self.peek().ok_or(Malformed)? {
                b'"' => {
                    self.i += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.i += 1;
                    let e = self.peek().ok_or(Malformed)?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let first = self.hex4()?;
                            let cp = if (0xD800..0xDC00).contains(&first) {
                                self.eat(b'\\')?;
                                self.eat(b'u')?;
                                let second = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&second) {
                                    return Err(Malformed);
                                }
                                0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                            } else {
                                first
                            };
                            if cp == 0 {
                                return Err(Malformed);
                            }
                            // A lone low surrogate has no char: refused.
                            out.push(char::from_u32(cp).ok_or(Malformed)?);
                        }
                        _ => return Err(Malformed),
                    }
                }
                _ => return Err(Malformed),
            }
        }
    }

    fn number(&mut self) -> Result<Value, Malformed> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        match self.peek() {
            Some(b'0') => self.i += 1,
            Some(b'1'..=b'9') => self.digits(),
            _ => return Err(Malformed),
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(Malformed);
            }
            self.digits();
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(Malformed);
            }
            self.digits();
        }
        let text = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| Malformed)?;
        Ok(Value::Num(text.to_string()))
    }

    fn digits(&mut self) {
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(s: &str) -> Value {
        parse(s.as_bytes()).expect("valid")
    }

    fn bad(s: &str) {
        assert!(parse(s.as_bytes()).is_err(), "should be rejected: {s}");
    }

    #[test]
    fn accepts_plain_objects() {
        let v = ok(r#"{"a":1,"b":[true,null,"x\né"],"c":{"d":-2.5e3}}"#);
        assert_eq!(v.get("a").and_then(Value::as_u64), Some(1));
        assert_eq!(
            v.get("b").and_then(Value::as_array).map(<[Value]>::len),
            Some(3)
        );
        assert_eq!(ok("  {}\r").encode(), "{}");
    }

    #[test]
    fn rejects_the_profile_violations() {
        bad(r#"{"a":1,"a":2}"#);
        bad(r#"{"a":1} x"#);
        bad(r#"{"a":1}{"b":2}"#);
        bad(r#"{"a":"\u0000"}"#);
        bad("{\"a\":\"\u{1}\"}");
        bad(r#"{"a.b":1}"#);
        bad(r#"{"":1}"#);
        bad(r#"[1]"#);
        bad("");
        bad(r#"{"a":tru}"#);
        bad(r#"{"a":NaN}"#);
        bad(r#"{"a":01}"#);
        bad(r#"{"a":1,}"#);
        bad(r#"{"a":"\ud800"}"#);
        bad(r#"{"a":"\q"}"#);
        assert!(parse(&[b'{', b'"', 0xff, b'"', b':', b'1', b'}']).is_err());
    }

    #[test]
    fn depth_limit_is_twenty() {
        let nest = |n: usize| format!("{}{}{}", r#"{"a":"#.repeat(n), "1", "}".repeat(n));
        assert!(parse(nest(20).as_bytes()).is_ok());
        assert!(parse(nest(21).as_bytes()).is_err());
        let arr = |n: usize| format!(r#"{{"a":{}{}}}"#, "[".repeat(n), "]".repeat(n));
        assert!(parse(arr(19).as_bytes()).is_ok());
        assert!(parse(arr(20).as_bytes()).is_err());
    }

    #[test]
    fn encoder_escapes() {
        let v = Value::object(vec![("k", Value::string("a\"b\\c\n\u{1}é"))]);
        assert_eq!(v.encode(), r#"{"k":"a\"b\\c\n\u0001é"}"#);
        assert_eq!(parse(v.encode().as_bytes()), Ok(v));
    }
}
