//! The text rules and the four extractors of `docs/protocol/executor-base.md`
//! (EB-40 to EB-48, ADR 0025, ADR 0036 point 9).

/// Applies the text rules to raw bytes: a NUL becomes U+0001 (EB-46) and each byte
/// that is not part of a valid UTF-8 sequence becomes one U+FFFD (EB-47).
pub fn sanitize(bytes: &[u8]) -> String {
    let cleaned: Vec<u8> = bytes
        .iter()
        .map(|&b| if b == 0 { 1 } else { b })
        .collect();
    let mut out = String::with_capacity(cleaned.len());
    let mut rest: &[u8] = &cleaned;
    loop {
        match std::str::from_utf8(rest) {
            Ok(s) => {
                out.push_str(s);
                return out;
            }
            Err(e) => {
                let (good, bad) = rest.split_at(e.valid_up_to());
                // `good` is valid by `valid_up_to`.
                out.push_str(std::str::from_utf8(good).unwrap_or(""));
                // `error_len` is None for a sequence cut by the end of the input:
                // each remaining byte is then one invalid byte.
                let n = e.error_len().unwrap_or(bad.len()).max(1);
                for _ in 0..n {
                    out.push('\u{FFFD}');
                }
                rest = &bad[n..];
            }
        }
    }
}

/// A field separator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sep {
    Whitespace,
    Literal(String),
}

/// One of the four extractors of ADR 0025.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Extractor {
    Whole,
    Line { n: usize, skip: usize },
    Field { sep: Sep, n: usize, skip: usize },
    KeyValue { sep: Sep, key: String },
}

fn trim_blank(s: &str) -> &str {
    s.trim_matches([' ', '\t'])
}

/// Lines split on LF only; a final LF does not start another line (EB-45).
fn lines(text: &str) -> Vec<&str> {
    let mut v: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') || text.is_empty() {
        v.pop();
    }
    v
}

fn fields<'a>(line: &'a str, sep: &Sep) -> Vec<&'a str> {
    match sep {
        Sep::Whitespace => line.split([' ', '\t']).filter(|f| !f.is_empty()).collect(),
        Sep::Literal(s) => line.split(s.as_str()).collect(),
    }
}

impl Extractor {
    /// The values extracted from `text` (already sanitized).
    pub fn apply(&self, text: &str) -> Vec<String> {
        match self {
            Extractor::Whole => {
                let mut v = text.to_string();
                if !v.ends_with('\n') {
                    v.push('\n');
                }
                vec![v]
            }
            Extractor::Line { n, skip } => lines(text)
                .into_iter()
                .skip(*skip)
                .nth(n - 1)
                .map(str::to_string)
                .into_iter()
                .collect(),
            Extractor::Field { sep, n, skip } => lines(text)
                .into_iter()
                .skip(*skip)
                .filter_map(|l| fields(l, sep).get(n - 1).map(|f| (*f).to_string()))
                .collect(),
            Extractor::KeyValue { sep, key } => {
                for line in lines(text) {
                    match sep {
                        Sep::Whitespace => {
                            let t = trim_blank(line);
                            let end = t.find([' ', '\t']).unwrap_or(t.len());
                            if &t[..end] == key {
                                return vec![trim_blank(&t[end..]).to_string()];
                            }
                        }
                        Sep::Literal(s) => {
                            if let Some((k, v)) = line.split_once(s.as_str())
                                && trim_blank(k) == key
                            {
                                return vec![trim_blank(v).to_string()];
                            }
                        }
                    }
                }
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_rules() {
        assert_eq!(sanitize(b"a\0b\xffc"), "a\u{1}b\u{FFFD}c");
        assert_eq!(sanitize("é😀".as_bytes()), "é😀");
        // A 3-byte sequence cut by the end: each of its bytes is one invalid byte.
        assert_eq!(sanitize(&[0xe2, 0x82]), "\u{FFFD}\u{FFFD}");
        assert_eq!(sanitize(&[0xe2, 0x82, b'x']), "\u{FFFD}\u{FFFD}x");
    }

    #[test]
    fn whole_adds_one_lf() {
        assert_eq!(Extractor::Whole.apply("{\"a\":1}"), vec!["{\"a\":1}\n"]);
        assert_eq!(Extractor::Whole.apply("x\n"), vec!["x\n"]);
        assert_eq!(Extractor::Whole.apply(""), vec!["\n"]);
    }

    #[test]
    fn line_field_key_value() {
        let t = "h1 h2\nroot 5 x\nuser 7 y\n";
        assert_eq!(Extractor::Line { n: 2, skip: 1 }.apply(t), vec!["user 7 y"]);
        assert!(Extractor::Line { n: 9, skip: 0 }.apply(t).is_empty());
        let f = Extractor::Field { sep: Sep::Whitespace, n: 2, skip: 1 };
        assert_eq!(f.apply(t), vec!["5", "7"]);
        let kv = Extractor::KeyValue { sep: Sep::Literal("=".into()), key: "b".into() };
        assert_eq!(kv.apply("a=1\n b = two \nc=3\n"), vec!["two"]);
        let kw = Extractor::KeyValue { sep: Sep::Whitespace, key: "MemTotal".into() };
        assert_eq!(kw.apply("MemTotal:  1\nMemTotal 42 kB\n"), vec!["42 kB"]);
    }
}
