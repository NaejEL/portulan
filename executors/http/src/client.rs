//! A minimal HTTP/1.1 client over `rustls` (Q1, option b).
//!
//! One request per connection, `Connection: close`, no body sent, no redirect followed,
//! no proxy, no compression asked or decoded. The response is read with a size cap and
//! deadlines. Bodies framed by `Content-Length`, by chunks or by the end of the
//! connection are understood.

use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::ServerName;
use rustls::{ClientConnection, StreamOwned};

use crate::policy::{StreamCfg, Target, Trust};
use crate::sse;
use crate::tls;

const CHUNK: usize = 16 * 1024;
const MAX_LINE: usize = 8 * 1024;
const MAX_HEAD: usize = 64 * 1024;

/// What to send.
pub struct Request<'a> {
    pub target: &'a Target,
    pub method: &'a str,
    /// The request target: base path, path and query, already encoded.
    pub request_target: &'a str,
    /// The credential header, name and full value.
    pub header: Option<(&'a str, &'a str)>,
    pub max_bytes: usize,
    pub connect_timeout: Duration,
    pub timeout: Duration,
    pub stream: Option<StreamCfg>,
    pub roots: Option<&'a Arc<WebPkiServerVerifier>>,
}

/// What came back.
#[derive(Debug)]
pub enum Outcome {
    Complete {
        status: u16,
        body: Vec<u8>,
    },
    Truncated {
        status: u16,
    },
    TimedOut {
        status: Option<u16>,
    },
    /// A bounded read of an event stream, or `not_a_stream`.
    Sample {
        status: u16,
        items: Vec<Vec<u8>>,
        discarded: usize,
        ended_by: &'static str,
    },
}

/// Why no answer could be read. Each maps to an `error` code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    PinMismatch,
    TlsFailed,
    ConnectFailed,
    BadResponse,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Failure::PinMismatch => "http.pin_mismatch",
            Failure::TlsFailed => "http.tls_failed",
            Failure::ConnectFailed => "http.connect_failed",
            Failure::BadResponse => "http.bad_response",
        }
    }
}

enum Conn {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Conn {
    fn sock(&self) -> &TcpStream {
        match self {
            Conn::Plain(s) => s,
            Conn::Tls(t) => &t.sock,
        }
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Conn::Plain(s) => s.read(buf),
            Conn::Tls(t) => t.read(buf),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Conn::Plain(s) => s.write(buf),
            Conn::Tls(t) => t.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Conn::Plain(s) => s.flush(),
            Conn::Tls(t) => t.flush(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RErr {
    Timeout,
    Eof,
    Proto,
    Tls,
    Io,
}

fn classify(e: &io::Error) -> RErr {
    match e.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => RErr::Timeout,
        io::ErrorKind::UnexpectedEof => RErr::Eof,
        _ => {
            if e.get_ref().is_some_and(|i| i.is::<rustls::Error>()) {
                RErr::Tls
            } else {
                RErr::Io
            }
        }
    }
}

fn left(deadline: Instant) -> Option<Duration> {
    let now = Instant::now();
    (deadline > now).then(|| (deadline - now).max(Duration::from_millis(1)))
}

/// A connection with a read buffer.
struct Rd {
    conn: Conn,
    buf: Vec<u8>,
    pos: usize,
}

impl Rd {
    /// Reads more bytes; `Ok(0)` is the end of the connection.
    fn fill(&mut self, deadline: Instant) -> Result<usize, RErr> {
        let rem = left(deadline).ok_or(RErr::Timeout)?;
        self.conn
            .sock()
            .set_read_timeout(Some(rem))
            .map_err(|_| RErr::Io)?;
        if self.pos > 0 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
        let mut tmp = [0u8; 8192];
        loop {
            match self.conn.read(&mut tmp) {
                Ok(n) => {
                    self.buf.extend_from_slice(&tmp[..n]);
                    return Ok(n);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => {
                    return match classify(&e) {
                        // A close without close_notify ends the body like a close.
                        RErr::Eof => Ok(0),
                        other => Err(other),
                    };
                }
            }
        }
    }

    /// One line, without its CR LF or LF.
    fn line(&mut self, max: usize, deadline: Instant) -> Result<Vec<u8>, RErr> {
        loop {
            if let Some(i) = self.buf[self.pos..].iter().position(|&b| b == b'\n') {
                let mut line = self.buf[self.pos..self.pos + i].to_vec();
                self.pos += i + 1;
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Ok(line);
            }
            if self.buf.len() - self.pos > max {
                return Err(RErr::Proto);
            }
            if self.fill(deadline)? == 0 {
                return Err(RErr::Eof);
            }
        }
    }

    /// Up to `max` bytes. An empty result is the end of the connection.
    fn take(&mut self, max: usize, deadline: Instant) -> Result<Vec<u8>, RErr> {
        if self.pos >= self.buf.len() && self.fill(deadline)? == 0 {
            return Ok(Vec::new());
        }
        let n = max.min(self.buf.len() - self.pos);
        let out = self.buf[self.pos..self.pos + n].to_vec();
        self.pos += n;
        Ok(out)
    }
}

struct Head {
    status: u16,
    content_length: Option<u64>,
    chunked: bool,
    content_type: Option<String>,
}

fn read_head(rd: &mut Rd, method: &str, deadline: Instant) -> Result<(Head, Framing), RErr> {
    let mut interim = 0;
    loop {
        let mut total = 0usize;
        let line = rd.line(MAX_LINE, deadline)?;
        total += line.len();
        let status = parse_status(&line)?;
        let mut head = Head {
            status,
            content_length: None,
            chunked: false,
            content_type: None,
        };
        loop {
            let l = rd.line(MAX_LINE, deadline)?;
            total += l.len() + 2;
            if total > MAX_HEAD {
                return Err(RErr::Proto);
            }
            if l.is_empty() {
                break;
            }
            if l[0] == b' ' || l[0] == b'\t' {
                return Err(RErr::Proto);
            }
            let colon = l.iter().position(|&c| c == b':').ok_or(RErr::Proto)?;
            let name = String::from_utf8_lossy(&l[..colon]).to_ascii_lowercase();
            let value = String::from_utf8_lossy(&l[colon + 1..]).trim().to_string();
            match name.as_str() {
                "content-length" => {
                    if value.is_empty() || !value.bytes().all(|c| c.is_ascii_digit()) {
                        return Err(RErr::Proto);
                    }
                    let n: u64 = value.parse().map_err(|_| RErr::Proto)?;
                    if head.content_length.is_some_and(|old| old != n) {
                        return Err(RErr::Proto);
                    }
                    head.content_length = Some(n);
                }
                "transfer-encoding" => {
                    let last = value.rsplit(',').next().unwrap_or("").trim();
                    if !last.eq_ignore_ascii_case("chunked") {
                        return Err(RErr::Proto);
                    }
                    head.chunked = true;
                }
                "content-type" => head.content_type = Some(value),
                _ => {}
            }
        }
        if (100..200).contains(&status) && status != 101 {
            interim += 1;
            if interim > 5 {
                return Err(RErr::Proto);
            }
            continue;
        }
        let framing = if method == "HEAD" || status == 204 || status == 304 || status < 200 {
            Framing::Empty
        } else if head.chunked {
            Framing::Chunked
        } else if let Some(n) = head.content_length {
            Framing::Length(n)
        } else {
            Framing::Close
        };
        return Ok((head, framing));
    }
}

fn parse_status(line: &[u8]) -> Result<u16, RErr> {
    if line.len() < 12 || !line.starts_with(b"HTTP/1.") || line[8] != b' ' {
        return Err(RErr::Proto);
    }
    let digits = &line[9..12];
    if !digits.iter().all(u8::is_ascii_digit) || (line.len() > 12 && line[12] != b' ') {
        return Err(RErr::Proto);
    }
    let n = digits
        .iter()
        .fold(0u16, |a, d| a * 10 + u16::from(d - b'0'));
    if !(100..=599).contains(&n) {
        return Err(RErr::Proto);
    }
    Ok(n)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Framing {
    Empty,
    Length(u64),
    Chunked,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChunkState {
    Size,
    Data,
    DataEnd,
    Trailer,
    Done,
}

/// Decodes the framing of a body, one piece at a time.
struct Body {
    framing: Framing,
    left: u64,
    state: ChunkState,
}

impl Body {
    fn new(framing: Framing) -> Body {
        Body {
            framing,
            left: match framing {
                Framing::Length(n) => n,
                _ => 0,
            },
            state: ChunkState::Size,
        }
    }

    fn piece(&self, want: u64) -> usize {
        usize::try_from(want.min(CHUNK as u64)).unwrap_or(CHUNK)
    }

    /// The next decoded piece, or `None` at the end of the body.
    fn next(&mut self, rd: &mut Rd, deadline: Instant) -> Result<Option<Vec<u8>>, RErr> {
        match self.framing {
            Framing::Empty => Ok(None),
            Framing::Close => {
                let c = rd.take(CHUNK, deadline)?;
                Ok((!c.is_empty()).then_some(c))
            }
            Framing::Length(_) => {
                if self.left == 0 {
                    return Ok(None);
                }
                let c = rd.take(self.piece(self.left), deadline)?;
                if c.is_empty() {
                    return Err(RErr::Eof);
                }
                self.left -= c.len() as u64;
                Ok(Some(c))
            }
            Framing::Chunked => loop {
                match self.state {
                    ChunkState::Size => {
                        let l = rd.line(1024, deadline)?;
                        let hex = l.split(|&c| c == b';').next().unwrap_or(&[]);
                        let hex = std::str::from_utf8(hex).map_err(|_| RErr::Proto)?.trim();
                        if hex.is_empty() || hex.len() > 15 {
                            return Err(RErr::Proto);
                        }
                        let n = u64::from_str_radix(hex, 16).map_err(|_| RErr::Proto)?;
                        if n == 0 {
                            self.state = ChunkState::Trailer;
                        } else {
                            self.left = n;
                            self.state = ChunkState::Data;
                        }
                    }
                    ChunkState::Data => {
                        let c = rd.take(self.piece(self.left), deadline)?;
                        if c.is_empty() {
                            return Err(RErr::Eof);
                        }
                        self.left -= c.len() as u64;
                        if self.left == 0 {
                            self.state = ChunkState::DataEnd;
                        }
                        return Ok(Some(c));
                    }
                    ChunkState::DataEnd => {
                        if !rd.line(8, deadline)?.is_empty() {
                            return Err(RErr::Proto);
                        }
                        self.state = ChunkState::Size;
                    }
                    ChunkState::Trailer => {
                        for _ in 0..100 {
                            if rd.line(MAX_LINE, deadline)?.is_empty() {
                                self.state = ChunkState::Done;
                                return Ok(None);
                            }
                        }
                        return Err(RErr::Proto);
                    }
                    ChunkState::Done => return Ok(None),
                }
            },
        }
    }
}

fn resolve(host: &str, port: u16, timeout: Duration) -> Vec<SocketAddr> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return vec![SocketAddr::new(ip, port)];
    }
    let (tx, rx) = mpsc::channel();
    let name = host.to_string();
    std::thread::spawn(move || {
        let r = (name.as_str(), port)
            .to_socket_addrs()
            .map(Iterator::collect::<Vec<_>>);
        let _ = tx.send(r);
    });
    match rx.recv_timeout(timeout) {
        Ok(Ok(v)) => v,
        _ => Vec::new(),
    }
}

fn connect(target: &Target, timeout: Duration) -> Result<TcpStream, Failure> {
    for addr in resolve(&target.host, target.port, timeout) {
        if let Ok(s) = TcpStream::connect_timeout(&addr, timeout) {
            let _ = s.set_nodelay(true);
            return Ok(s);
        }
    }
    Err(Failure::ConnectFailed)
}

/// Sends the request and reads the answer. On failure, the flag tells whether the
/// request was sent (or its sending was attempted) before the failure.
/// On success, the flag tells whether the request was sent: a time-out during the
/// TLS handshake ends the exchange before any request byte.
pub fn perform(req: &Request<'_>) -> Result<(Outcome, bool), (Failure, bool)> {
    let mut sent = false;
    match perform_inner(req, &mut sent) {
        Ok(o) => Ok((o, sent)),
        Err(f) => Err((f, sent)),
    }
}

fn perform_inner(req: &Request<'_>, sent: &mut bool) -> Result<Outcome, Failure> {
    let total_deadline = Instant::now() + req.timeout;
    let connect_limit = req
        .connect_timeout
        .min(left(total_deadline).unwrap_or(Duration::from_millis(1)));
    let tcp = connect(req.target, connect_limit)?;

    let conn = match &req.target.trust {
        Trust::Clear => Conn::Plain(tcp),
        trust => {
            let mismatch = Arc::new(AtomicBool::new(false));
            let config = match (trust, req.roots) {
                (Trust::Pin(pin), _) => tls::pin_config(*pin, Arc::clone(&mismatch)),
                (_, Some(v)) => tls::roots_config(Arc::clone(v)),
                (_, None) => Err("no root verifier".to_string()),
            }
            .map_err(|_| Failure::TlsFailed)?;
            let name = ServerName::try_from(req.target.host.clone())
                .map_err(|_| Failure::TlsFailed)?;
            let mut c = ClientConnection::new(config, name).map_err(|_| Failure::TlsFailed)?;
            let mut tcp = tcp;
            while c.is_handshaking() {
                let Some(rem) = left(total_deadline) else {
                    return Ok(Outcome::TimedOut { status: None });
                };
                let _ = tcp.set_read_timeout(Some(rem));
                let _ = tcp.set_write_timeout(Some(rem));
                if let Err(e) = c.complete_io(&mut tcp) {
                    if mismatch.load(Ordering::SeqCst) {
                        return Err(Failure::PinMismatch);
                    }
                    return match classify(&e) {
                        RErr::Timeout => Ok(Outcome::TimedOut { status: None }),
                        RErr::Tls => Err(Failure::TlsFailed),
                        _ => Err(Failure::ConnectFailed),
                    };
                }
            }
            if mismatch.load(Ordering::SeqCst) {
                return Err(Failure::PinMismatch);
            }
            Conn::Tls(Box::new(StreamOwned::new(c, tcp)))
        }
    };

    let mut rd = Rd {
        conn,
        buf: Vec::new(),
        pos: 0,
    };
    *sent = true;
    send(&mut rd.conn, req, total_deadline)?;
    let (head, framing) = match read_head(&mut rd, req.method, total_deadline) {
        Ok(h) => h,
        Err(RErr::Timeout) => return Ok(Outcome::TimedOut { status: None }),
        Err(e) => return Err(failure(e)),
    };

    match req.stream {
        Some(cfg) => read_stream(&mut rd, &head, framing, req.max_bytes, cfg),
        None => read_plain(&mut rd, &head, framing, req.max_bytes, total_deadline),
    }
}

fn failure(e: RErr) -> Failure {
    match e {
        RErr::Proto => Failure::BadResponse,
        RErr::Tls => Failure::TlsFailed,
        RErr::Timeout | RErr::Eof | RErr::Io => Failure::ConnectFailed,
    }
}

fn send(conn: &mut Conn, req: &Request<'_>, deadline: Instant) -> Result<(), Failure> {
    let mut text = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\n",
        req.method,
        req.request_target,
        req.target.host_header()
    );
    if let Some((name, value)) = req.header {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    if req.method != "GET" && req.method != "HEAD" {
        text.push_str("Content-Length: 0\r\n");
    }
    text.push_str("Connection: close\r\n\r\n");
    let rem = left(deadline).ok_or(Failure::ConnectFailed)?;
    let _ = conn.sock().set_write_timeout(Some(rem));
    conn.write_all(text.as_bytes())
        .and_then(|()| conn.flush())
        .map_err(|e| failure(classify(&e)))
}

fn read_plain(
    rd: &mut Rd,
    head: &Head,
    framing: Framing,
    cap: usize,
    deadline: Instant,
) -> Result<Outcome, Failure> {
    let status = head.status;
    if let Framing::Length(n) = framing
        && n > cap as u64
    {
        return Ok(Outcome::Truncated { status });
    }
    let mut body = Body::new(framing);
    let mut out: Vec<u8> = Vec::new();
    loop {
        match body.next(rd, deadline) {
            Ok(Some(piece)) => {
                if out.len() + piece.len() > cap {
                    return Ok(Outcome::Truncated { status });
                }
                out.extend_from_slice(&piece);
            }
            Ok(None) => return Ok(Outcome::Complete { status, body: out }),
            Err(RErr::Timeout) => {
                return Ok(Outcome::TimedOut {
                    status: Some(status),
                });
            }
            Err(e) => return Err(failure(e)),
        }
    }
}

/// The media type is `text/event-stream`, whatever its parameters and letter case.
fn is_event_stream(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|ct| {
        ct.split(';')
            .next()
            .is_some_and(|m| m.trim().eq_ignore_ascii_case("text/event-stream"))
    })
}

fn read_stream(
    rd: &mut Rd,
    head: &Head,
    framing: Framing,
    cap: usize,
    cfg: StreamCfg,
) -> Result<Outcome, Failure> {
    let status = head.status;
    let sample = |items: Vec<Vec<u8>>, discarded: usize, ended_by: &'static str| {
        Ok(Outcome::Sample {
            status,
            items,
            discarded,
            ended_by,
        })
    };
    if !is_event_stream(head.content_type.as_deref()) {
        return sample(Vec::new(), 0, "not_a_stream");
    }
    let deadline = Instant::now() + Duration::from_secs(cfg.within_seconds);
    let mut body = Body::new(framing);
    let mut parser = sse::Parser::new();
    let mut kept: Vec<Vec<u8>> = Vec::new();
    let mut discarded = 0usize;
    let mut total = 0usize;
    loop {
        match body.next(rd, deadline) {
            Ok(Some(piece)) => {
                let room = cap.saturating_sub(total);
                let over = piece.len() > room;
                let used = &piece[..piece.len().min(room)];
                total += used.len();
                let mut events = Vec::new();
                parser.feed(used, &mut events);
                for e in events {
                    if discarded < cfg.discard {
                        discarded += 1;
                    } else {
                        kept.push(e);
                        if kept.len() >= cfg.events {
                            return sample(kept, discarded, "count");
                        }
                    }
                }
                if over {
                    return Ok(Outcome::Truncated { status });
                }
            }
            Ok(None) => return sample(kept, discarded, "closed"),
            Err(RErr::Timeout) => return sample(kept, discarded, "duration"),
            Err(RErr::Proto) => return Err(Failure::BadResponse),
            // The server broke the connection: what was read stays a valid sample.
            Err(_) => return sample(kept, discarded, "closed"),
        }
    }
}
