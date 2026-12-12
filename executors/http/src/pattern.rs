//! The pattern subset of `docs/protocol/executor-base.md` (EB-31): a POSIX extended
//! regular expression limited to literals, bracket expressions, `.`, `*`, `+`, `?`,
//! `{m,n}` with bounds below 256, `|` and balanced groups. No backslash, no `^` or `$`
//! outside a bracket expression. A pattern always matches the whole value.
//!
//! The matcher works on bytes and backtracks with a step budget: a pathological pattern
//! ends as "no match", never as a hang.

use std::cell::Cell;

const MAX_BOUND: usize = 255;
const BUDGET: u32 = 2_000_000;

#[derive(Debug, Clone)]
enum Node {
    Byte(u8),
    Any,
    Class(Box<[bool; 256]>),
    Group(Vec<Vec<Item>>),
}

#[derive(Debug, Clone)]
struct Item {
    node: Node,
    min: usize,
    max: usize,
}

/// A compiled pattern.
#[derive(Debug, Clone)]
pub struct Pattern {
    alts: Vec<Vec<Item>>,
}

impl Pattern {
    /// Compiles `src`, or `None` when it is outside the subset.
    pub fn compile(src: &str) -> Option<Pattern> {
        let mut p = Compiler {
            b: src.as_bytes(),
            i: 0,
            depth: 0,
        };
        let alts = p.alts()?;
        if p.i != p.b.len() {
            return None;
        }
        Some(Pattern { alts })
    }

    /// True when the whole of `value` matches.
    pub fn is_match(&self, value: &str) -> bool {
        let m = Matcher {
            s: value.as_bytes(),
            fuel: Cell::new(BUDGET),
        };
        let end = value.len();
        m.alts(&self.alts, 0, &mut |p| p == end)
    }
}

struct Compiler<'a> {
    b: &'a [u8],
    i: usize,
    depth: usize,
}

impl Compiler<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn alts(&mut self) -> Option<Vec<Vec<Item>>> {
        let mut alts = vec![self.seq()?];
        while self.peek() == Some(b'|') {
            self.i += 1;
            alts.push(self.seq()?);
        }
        Some(alts)
    }

    fn seq(&mut self) -> Option<Vec<Item>> {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == b'|' || c == b')' {
                break;
            }
            let node = self.atom()?;
            let (min, max) = self.quant()?;
            items.push(Item { node, min, max });
        }
        Some(items)
    }

    fn atom(&mut self) -> Option<Node> {
        let c = self.peek()?;
        self.i += 1;
        match c {
            b'(' => {
                self.depth += 1;
                if self.depth > 16 {
                    return None;
                }
                let alts = self.alts()?;
                if self.peek() != Some(b')') {
                    return None;
                }
                self.i += 1;
                self.depth -= 1;
                Some(Node::Group(alts))
            }
            b'[' => self.bracket(),
            b'.' => Some(Node::Any),
            b'\\' | b'^' | b'$' | b'*' | b'+' | b'?' | b'{' => None,
            c => Some(Node::Byte(c)),
        }
    }

    fn number(&mut self) -> Option<usize> {
        let start = self.i;
        let mut n = 0usize;
        while let Some(c @ b'0'..=b'9') = self.peek() {
            n = n * 10 + usize::from(c - b'0');
            if n > MAX_BOUND {
                return None;
            }
            self.i += 1;
        }
        (self.i > start).then_some(n)
    }

    fn quant(&mut self) -> Option<(usize, usize)> {
        let q = match self.peek() {
            Some(b'*') => (0, usize::MAX),
            Some(b'+') => (1, usize::MAX),
            Some(b'?') => (0, 1),
            Some(b'{') => {
                self.i += 1;
                let lo = self.number()?;
                let hi = if self.peek() == Some(b',') {
                    self.i += 1;
                    if self.peek() == Some(b'}') {
                        usize::MAX
                    } else {
                        self.number()?
                    }
                } else {
                    lo
                };
                if self.peek() != Some(b'}') || hi < lo {
                    return None;
                }
                (lo, hi)
            }
            _ => return Some((1, 1)),
        };
        self.i += 1;
        // A second quantifier on the same atom is outside the subset.
        if matches!(self.peek(), Some(b'*' | b'+' | b'?' | b'{')) {
            return None;
        }
        Some(q)
    }

    fn bracket(&mut self) -> Option<Node> {
        let mut set = Box::new([false; 256]);
        let negate = self.peek() == Some(b'^');
        if negate {
            self.i += 1;
        }
        let mut first = true;
        loop {
            let c = self.peek()?;
            self.i += 1;
            if c == b']' && !first {
                break;
            }
            first = false;
            if c == b'[' && self.peek() == Some(b':') {
                let rest = &self.b[self.i + 1..];
                let end = rest.windows(2).position(|w| w == b":]")?;
                let name = std::str::from_utf8(&rest[..end]).ok()?;
                class_members(name, &mut set)?;
                self.i += 1 + end + 2;
                continue;
            }
            if c == b'\\' {
                return None;
            }
            // A range `a-z`; a `-` first or last is a literal.
            if self.peek() == Some(b'-') && self.b.get(self.i + 1).is_some_and(|n| *n != b']') {
                let hi = *self.b.get(self.i + 1)?;
                if hi < c || hi == b'\\' {
                    return None;
                }
                for x in c..=hi {
                    set[usize::from(x)] = true;
                }
                self.i += 2;
            } else {
                set[usize::from(c)] = true;
            }
        }
        if negate {
            for slot in set.iter_mut() {
                *slot = !*slot;
            }
        }
        Some(Node::Class(set))
    }
}

fn class_members(name: &str, set: &mut [bool; 256]) -> Option<()> {
    let f: fn(u8) -> bool = match name {
        "alpha" => |c| c.is_ascii_alphabetic(),
        "digit" => |c| c.is_ascii_digit(),
        "alnum" => |c| c.is_ascii_alphanumeric(),
        "upper" => |c| c.is_ascii_uppercase(),
        "lower" => |c| c.is_ascii_lowercase(),
        "space" => |c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c),
        "punct" => |c| c.is_ascii_punctuation(),
        "xdigit" => |c| c.is_ascii_hexdigit(),
        _ => return None,
    };
    for x in 0..=255u8 {
        if f(x) {
            set[usize::from(x)] = true;
        }
    }
    Some(())
}

struct Matcher<'a> {
    s: &'a [u8],
    fuel: Cell<u32>,
}

type Cont<'k> = &'k mut dyn FnMut(usize) -> bool;

impl Matcher<'_> {
    fn spend(&self) -> bool {
        let f = self.fuel.get();
        if f == 0 {
            return false;
        }
        self.fuel.set(f - 1);
        true
    }

    fn alts(&self, alts: &[Vec<Item>], pos: usize, k: Cont<'_>) -> bool {
        for seq in alts {
            if self.seq(seq, pos, k) {
                return true;
            }
        }
        false
    }

    fn seq(&self, items: &[Item], pos: usize, k: Cont<'_>) -> bool {
        match items.split_first() {
            None => k(pos),
            Some((item, rest)) => self.rep(item, rest, 0, pos, k),
        }
    }

    fn rep(&self, item: &Item, rest: &[Item], count: usize, pos: usize, k: Cont<'_>) -> bool {
        if !self.spend() {
            return false;
        }
        if count < item.max {
            let matched = self.one(&item.node, pos, &mut |p| {
                // A repetition that consumed nothing cannot make progress.
                if p == pos && count >= item.min {
                    return false;
                }
                self.rep(item, rest, count + 1, p, k)
            });
            if matched {
                return true;
            }
        }
        count >= item.min && self.seq(rest, pos, k)
    }

    fn one(&self, node: &Node, pos: usize, k: Cont<'_>) -> bool {
        match node {
            Node::Byte(c) => self.s.get(pos) == Some(c) && k(pos + 1),
            Node::Any => pos < self.s.len() && k(pos + 1),
            Node::Class(set) => {
                self.s.get(pos).is_some_and(|c| set[usize::from(*c)]) && k(pos + 1)
            }
            Node::Group(alts) => self.alts(alts, pos, k),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(p: &str, v: &str) -> bool {
        Pattern::compile(p).expect("compiles").is_match(v)
    }

    #[test]
    fn whole_value_matching() {
        assert!(m("[A-Za-z0-9._-]{1,16}", "pve-01.example"));
        assert!(!m("[A-Za-z0-9._-]{1,16}", "pve 01"));
        assert!(!m("[a-z]+", "abc1"));
        assert!(m("a|bc", "bc"));
        assert!(!m("a|bc", "abc"));
        assert!(m("(ab)+c?", "ababc"));
        assert!(m("[^0-9]*", "abc"));
        assert!(m("[[:digit:]]{2,}", "123"));
        assert!(m("[]a]+", "]a]"));
        assert!(m("[a-]+", "a-a"));
        assert!(m(".{3}", "xyz"));
        assert!(!m(".{3}", "xy"));
    }

    #[test]
    fn outside_the_subset() {
        for p in ["a\\.b", "^a", "a$", "a{256}", "a{2,1}", "(a", "a)", "[a", "*a", "a**", "[a\\]"] {
            assert!(Pattern::compile(p).is_none(), "{p}");
        }
    }

    #[test]
    fn pathological_pattern_ends() {
        let p = Pattern::compile("(a*)*b").expect("compiles");
        assert!(!p.is_match(&"a".repeat(200)));
    }
}
