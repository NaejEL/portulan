//! The part of the server-sent events format that the bounded read uses (scope 7a; the
//! WHATWG HTML standard, section "Server-sent events"): lines end with LF, CR LF or CR;
//! an event ends at an empty line; the data of an event is the values of its `data`
//! lines (one leading space dropped) joined by LF; comment lines and the fields `event`,
//! `id` and `retry` are ignored; an event with no `data` line is not an event.

/// An incremental parser. Feed it bytes as they arrive.
#[derive(Default)]
pub struct Parser {
    line: Vec<u8>,
    data: Vec<u8>,
    has_data: bool,
    after_cr: bool,
}

impl Parser {
    pub fn new() -> Parser {
        Parser::default()
    }

    /// Adds `bytes`; the data of each event completed by them is pushed to `events`.
    pub fn feed(&mut self, bytes: &[u8], events: &mut Vec<Vec<u8>>) {
        for &b in bytes {
            if self.after_cr {
                self.after_cr = false;
                if b == b'\n' {
                    continue;
                }
            }
            match b {
                b'\r' => {
                    self.end_line(events);
                    self.after_cr = true;
                }
                b'\n' => self.end_line(events),
                _ => self.line.push(b),
            }
        }
    }

    fn end_line(&mut self, events: &mut Vec<Vec<u8>>) {
        let line = std::mem::take(&mut self.line);
        if line.is_empty() {
            if self.has_data {
                events.push(std::mem::take(&mut self.data));
                self.has_data = false;
            }
            return;
        }
        if line[0] == b':' {
            return;
        }
        let (field, value): (&[u8], &[u8]) = match line.iter().position(|&c| c == b':') {
            Some(i) => {
                let v = &line[i + 1..];
                (&line[..i], v.strip_prefix(b" ").unwrap_or(v))
            }
            None => (&line, b""),
        };
        if field == b"data" {
            if self.has_data {
                self.data.push(b'\n');
            }
            self.data.extend_from_slice(value);
            self.has_data = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(chunks: &[&[u8]]) -> Vec<String> {
        let mut p = Parser::new();
        let mut ev = Vec::new();
        for c in chunks {
            p.feed(c, &mut ev);
        }
        ev.into_iter()
            .map(|e| String::from_utf8_lossy(&e).into_owned())
            .collect()
    }

    #[test]
    fn parses_events() {
        assert_eq!(run(&[b"data:x\n\ndata: y\r\n\r\n"]), vec!["x", "y"]);
        assert_eq!(run(&[b"data: a\ndata: b\n\n"]), vec!["a\nb"]);
        assert_eq!(run(&[b": keep\nevent: m\nid: 1\nretry: 5\ndata: z\n\n"]), vec!["z"]);
        assert!(run(&[b"event: m\n\n"]).is_empty());
        assert!(run(&[b"data: unfinished\n"]).is_empty());
        assert_eq!(run(&[b"data: a\r", b"\n\r", b"\n"]), vec!["a"]);
        assert_eq!(run(&[b"data: a\r\rdata: b\r\r"]), vec!["a", "b"]);
        assert_eq!(run(&[b"data\n\n"]), vec![""]);
    }
}
