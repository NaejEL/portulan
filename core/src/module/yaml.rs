//! Reads a YAML manifest event by event (ADR 0031) and turns it into the JSON value that
//! the JSON reader would give for the same data. Anchors, aliases, tags, merge keys,
//! duplicate keys and several documents are refused before any content is handled.
//!
//! Plain scalars follow the YAML 1.2 core schema: only `true` and `false` are booleans,
//! so the scalar `no` is the string `"no"`. A quoted scalar is always a string.

use serde_json::{Map, Number, Value};
use yaml_rust2::parser::{Event, EventReceiver, Parser};
use yaml_rust2::scanner::TScalarStyle;

/// The deepest nesting accepted.
const MAX_DEPTH: usize = 32;

enum Frame {
    Seq(Vec<Value>),
    /// The entries so far, and the key that waits for its value.
    Map(Map<String, Value>, Option<String>),
}

#[derive(Default)]
struct Builder {
    stack: Vec<Frame>,
    documents: usize,
    root: Option<Value>,
    error: Option<String>,
}

impl Builder {
    fn fail(&mut self, message: impl Into<String>) {
        if self.error.is_none() {
            self.error = Some(message.into());
        }
    }

    /// Whether the innermost open mapping waits for a key.
    fn in_key_position(&self) -> bool {
        matches!(self.stack.last(), Some(Frame::Map(_, None)))
    }

    /// Adds a finished value to the open collection, or makes it the root.
    fn put(&mut self, value: Value) {
        match self.stack.last_mut() {
            None => self.root = Some(value),
            Some(Frame::Seq(items)) => items.push(value),
            Some(Frame::Map(map, key)) => {
                if let Some(name) = key.take() {
                    map.insert(name, value);
                }
            }
        }
    }

    fn scalar(&mut self, text: String, style: TScalarStyle) {
        if self.in_key_position() {
            if text == "<<" && style == TScalarStyle::Plain {
                self.fail("a merge key is not accepted");
                return;
            }
            if let Some(Frame::Map(map, key)) = self.stack.last_mut() {
                if map.contains_key(&text) {
                    self.error = Some(format!("duplicate key `{text}`"));
                } else {
                    *key = Some(text);
                }
            }
        } else {
            self.put(resolve(&text, style));
        }
    }

    fn open(&mut self, frame: Frame) {
        if self.in_key_position() {
            self.fail("a mapping key is not a scalar");
        } else if self.stack.len() >= MAX_DEPTH {
            self.fail("the nesting is too deep");
        } else {
            self.stack.push(frame);
        }
    }

    fn close(&mut self) {
        let value = match self.stack.pop() {
            Some(Frame::Seq(items)) => Value::Array(items),
            Some(Frame::Map(map, _)) => Value::Object(map),
            None => return,
        };
        self.put(value);
    }
}

fn resolve(text: &str, style: TScalarStyle) -> Value {
    if style != TScalarStyle::Plain {
        return Value::String(text.to_owned());
    }
    match text {
        "" | "~" | "null" | "Null" | "NULL" => return Value::Null,
        "true" | "True" | "TRUE" => return Value::Bool(true),
        "false" | "False" | "FALSE" => return Value::Bool(false),
        _ => {}
    }
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(n) = text.parse::<i64>() {
            return Value::Number(n.into());
        }
        if let Ok(n) = text.parse::<u64>() {
            return Value::Number(n.into());
        }
    }
    let float_like = digits.bytes().any(|b| b.is_ascii_digit())
        && digits.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'-' | b'+'))
        && digits.bytes().next().is_some_and(|b| b.is_ascii_digit() || b == b'.');
    if float_like
        && let Ok(f) = text.parse::<f64>()
        && let Some(n) = Number::from_f64(f)
    {
        return Value::Number(n);
    }
    Value::String(text.to_owned())
}

impl EventReceiver for Builder {
    fn on_event(&mut self, event: Event) {
        if self.error.is_some() {
            return;
        }
        match event {
            Event::Nothing | Event::StreamStart | Event::StreamEnd | Event::DocumentEnd => {}
            Event::DocumentStart => {
                self.documents += 1;
                if self.documents > 1 {
                    self.fail("more than one document");
                }
            }
            Event::Alias(_) => self.fail("an alias is not accepted"),
            Event::Scalar(text, style, anchor, tag) => {
                if anchor != 0 {
                    self.fail("an anchor is not accepted");
                } else if tag.is_some() {
                    self.fail("a tag is not accepted");
                } else {
                    self.scalar(text, style);
                }
            }
            Event::SequenceStart(anchor, tag) => {
                if anchor != 0 {
                    self.fail("an anchor is not accepted");
                } else if tag.is_some() {
                    self.fail("a tag is not accepted");
                } else {
                    self.open(Frame::Seq(Vec::new()));
                }
            }
            Event::MappingStart(anchor, tag) => {
                if anchor != 0 {
                    self.fail("an anchor is not accepted");
                } else if tag.is_some() {
                    self.fail("a tag is not accepted");
                } else {
                    self.open(Frame::Map(Map::new(), None));
                }
            }
            Event::SequenceEnd | Event::MappingEnd => self.close(),
        }
    }
}

/// Reads one YAML document into a JSON value. The error is a short reason.
///
/// The events are pulled one at a time, and the reading stops at the first one the
/// builder refuses, the nesting limit included. The pull parser keeps its nesting in a
/// heap-allocated state stack; the recursive loader of the crate (`Parser::load`) is not
/// used, so no input makes the reader recurse deeper than the limit.
pub fn parse(text: &str) -> Result<Value, String> {
    let mut builder = Builder::default();
    let mut parser = Parser::new_from_str(text);
    loop {
        let (event, _) = parser.next_token().map_err(|e| format!("not valid YAML: {e}"))?;
        let end = event == Event::StreamEnd;
        builder.on_event(event);
        if end || builder.error.is_some() {
            break;
        }
    }
    if let Some(error) = builder.error {
        return Err(error);
    }
    builder.root.ok_or_else(|| "the document is empty".to_owned())
}
