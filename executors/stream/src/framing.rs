//! Cutting a TCP byte stream into messages (SPEC-stream-receiver scope 5). The framer
//! knows two general ways to cut bytes, counted octets and lines (RFC 6587 section 3.4),
//! and nothing about what a message holds.

use crate::policy::Framing;

/// Why a connection must be closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// The bytes do not follow the framing (`framing_error`).
    Format,
    /// A message is longer than the limit (`frame_too_large`).
    TooLarge,
}

/// The longest decimal length of an octet-counted message: 7 digits.
const MAX_DIGITS: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// `lines_or_octet_counted`, before the first octet decides.
    Undecided,
    Lines,
    Octets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Count {
    Idle,
    Length { digits: usize, value: usize },
    Body { remaining: usize },
}

/// The state of one connection.
pub struct Framer {
    mode: Mode,
    max: usize,
    buf: Vec<u8>,
    count: Count,
}

impl Framer {
    /// A framer for a stream framing; `max` is the longest message in octets.
    pub fn new(framing: Framing, max: usize) -> Framer {
        let mode = match framing {
            Framing::Lines => Mode::Lines,
            Framing::OctetCounted => Mode::Octets,
            Framing::LinesOrOctetCounted | Framing::Datagram => Mode::Undecided,
        };
        Framer {
            mode,
            max,
            buf: Vec::new(),
            count: Count::Idle,
        }
    }

    /// Feeds bytes; complete messages are appended to `out`.
    pub fn push(&mut self, data: &[u8], out: &mut Vec<Vec<u8>>) -> Result<(), FrameError> {
        if self.mode == Mode::Undecided {
            let Some(first) = data.first() else {
                return Ok(());
            };
            self.mode = if matches!(first, b'1'..=b'9') {
                Mode::Octets
            } else {
                Mode::Lines
            };
        }
        match self.mode {
            Mode::Lines => self.lines(data, out),
            _ => self.octets(data, out),
        }
    }

    /// True when the connection ended in the middle of a message.
    pub fn incomplete(&self) -> bool {
        match self.mode {
            Mode::Undecided => false,
            Mode::Lines => !self.buf.is_empty(),
            Mode::Octets => self.count != Count::Idle,
        }
    }

    fn lines(&mut self, data: &[u8], out: &mut Vec<Vec<u8>>) -> Result<(), FrameError> {
        for &b in data {
            if b == b'\n' {
                if self.buf.last() == Some(&b'\r') {
                    self.buf.pop();
                }
                if self.buf.len() > self.max {
                    return Err(FrameError::TooLarge);
                }
                // An empty line is not a message.
                if !self.buf.is_empty() {
                    out.push(std::mem::take(&mut self.buf));
                }
            } else {
                self.buf.push(b);
                // One more octet is allowed for the CR before the LF.
                if self.buf.len() > self.max + 1 {
                    return Err(FrameError::TooLarge);
                }
            }
        }
        Ok(())
    }

    fn octets(&mut self, data: &[u8], out: &mut Vec<Vec<u8>>) -> Result<(), FrameError> {
        let mut i = 0;
        while i < data.len() {
            match self.count {
                Count::Idle => {
                    let b = data[i];
                    if !matches!(b, b'1'..=b'9') {
                        return Err(FrameError::Format);
                    }
                    self.count = Count::Length {
                        digits: 1,
                        value: usize::from(b - b'0'),
                    };
                    i += 1;
                }
                Count::Length { digits, value } => {
                    let b = data[i];
                    i += 1;
                    if b.is_ascii_digit() {
                        if digits >= MAX_DIGITS {
                            return Err(FrameError::Format);
                        }
                        self.count = Count::Length {
                            digits: digits + 1,
                            value: value * 10 + usize::from(b - b'0'),
                        };
                    } else if b == b' ' {
                        if value > self.max {
                            return Err(FrameError::TooLarge);
                        }
                        self.buf.clear();
                        self.count = Count::Body { remaining: value };
                    } else {
                        return Err(FrameError::Format);
                    }
                }
                Count::Body { remaining } => {
                    let take = remaining.min(data.len() - i);
                    self.buf.extend_from_slice(&data[i..i + take]);
                    i += take;
                    if take == remaining {
                        out.push(std::mem::take(&mut self.buf));
                        self.count = Count::Idle;
                    } else {
                        self.count = Count::Body {
                            remaining: remaining - take,
                        };
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(framing: Framing, chunks: &[&[u8]]) -> (Vec<Vec<u8>>, Result<(), FrameError>, bool) {
        let mut f = Framer::new(framing, 64);
        let mut out = Vec::new();
        let mut res = Ok(());
        for c in chunks {
            res = f.push(c, &mut out);
            if res.is_err() {
                break;
            }
        }
        (out, res, f.incomplete())
    }

    #[test]
    fn lines() {
        let (out, res, inc) = run(Framing::Lines, &[b"one\ntwo\r\n\nthr", b"ee"]);
        assert_eq!(out, vec![b"one".to_vec(), b"two".to_vec()]);
        assert_eq!(res, Ok(()));
        assert!(inc);
    }

    #[test]
    fn octets() {
        let (out, res, inc) = run(Framing::OctetCounted, &[b"3 one5 two", b"\n2"]);
        assert_eq!(out, vec![b"one".to_vec(), b"two\n2".to_vec()]);
        assert_eq!(res, Ok(()));
        assert!(!inc);
        assert_eq!(run(Framing::OctetCounted, &[b"x"]).1, Err(FrameError::Format));
        assert_eq!(run(Framing::OctetCounted, &[b"0 x"]).1, Err(FrameError::Format));
        assert_eq!(run(Framing::OctetCounted, &[b"12345678 "]).1, Err(FrameError::Format));
        assert_eq!(run(Framing::OctetCounted, &[b"65 "]).1, Err(FrameError::TooLarge));
        assert!(run(Framing::OctetCounted, &[b"4 ab"]).2);
    }

    #[test]
    fn either() {
        let (out, _, _) = run(Framing::LinesOrOctetCounted, &[b"3 one"]);
        assert_eq!(out, vec![b"one".to_vec()]);
        let (out, _, _) = run(Framing::LinesOrOctetCounted, &[b"<1>a\n"]);
        assert_eq!(out, vec![b"<1>a".to_vec()]);
    }

    #[test]
    fn line_limit() {
        let mut long = vec![b'a'; 65];
        long.push(b'\n');
        assert_eq!(run(Framing::Lines, &[&long]).1, Err(FrameError::TooLarge));
        assert_eq!(run(Framing::Lines, &[&[b'a'; 66]]).1, Err(FrameError::TooLarge));
        let mut ok = vec![b'a'; 64];
        ok.extend_from_slice(b"\r\n");
        assert_eq!(run(Framing::Lines, &[&ok]).0.len(), 1);
    }
}
