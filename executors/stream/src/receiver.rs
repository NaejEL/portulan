//! The listeners, the sender check, the buffers and the hand-over (SPEC-stream-receiver
//! scopes 3 to 8). The receiver listens, checks the source address, cuts the bytes into
//! messages by the framing words and buffers them. It reads nothing inside a message and
//! it never sends anything.

use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::net::{IpAddr, TcpListener, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::audit::Log;
use crate::framing::{FrameError, Framer};
use crate::json::Value;
use crate::policy::{self, Limits, ListenStep, ListenerCfg, Policy, SenderCfg, Transport};
use crate::text;
use crate::util;

/// Distinct refused addresses that are counted one by one.
pub const MAX_TRACKED_REFUSALS: usize = 256;
/// Refused addresses listed in an answer.
pub const MAX_LISTED_REFUSALS: usize = 16;

/// Refused source addresses: counted per address for the first 256 distinct ones, and in
/// one overflow counter beyond.
#[derive(Debug, Default, Clone)]
pub struct Refusals {
    by_ip: HashMap<IpAddr, u64>,
    overflow: u64,
}

impl Refusals {
    pub fn note(&mut self, ip: IpAddr) {
        if let Some(n) = self.by_ip.get_mut(&ip) {
            *n += 1;
        } else if self.by_ip.len() < MAX_TRACKED_REFUSALS {
            self.by_ip.insert(ip, 1);
        } else {
            self.overflow += 1;
        }
    }

    /// Addresses counted one by one.
    pub fn tracked(&self) -> usize {
        self.by_ip.len()
    }

    /// Refusals beyond the first 256 distinct addresses.
    pub fn overflow(&self) -> u64 {
        self.overflow
    }

    /// Every refusal.
    pub fn total(&self) -> u64 {
        self.by_ip.values().sum::<u64>() + self.overflow
    }

    pub fn count_of(&self, ip: &IpAddr) -> u64 {
        self.by_ip.get(ip).copied().unwrap_or(0)
    }
}

/// One message as received: octets, source and time.
struct Msg {
    listener: usize,
    sender_ip: IpAddr,
    received_at: String,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Buffer {
    next_seq: u64,
    msgs: VecDeque<(u64, Arc<Msg>)>,
    bytes: usize,
    received: u64,
    buffer_full: u64,
}

#[derive(Default)]
struct ListenerStats {
    refusals: Refusals,
    frame_too_large: u64,
    framing_error: u64,
    incomplete_message: u64,
    connections_refused: u64,
    connections: usize,
    open: bool,
}

struct Inner {
    /// `buffers[capability][position in the step's senders]`; empty for a base capability.
    buffers: Vec<Vec<Buffer>>,
    listeners: Vec<ListenerStats>,
}

/// What a `collect` on a `listen` capability returns.
pub struct Batch {
    /// Each item is one message as JSON text.
    pub items: Vec<String>,
    /// The `stream` object of the answer.
    pub stream: Value,
}

pub struct Receiver {
    /// A string made once at start (start time in nanoseconds and process id).
    pub epoch: String,
    since: String,
    limits: Limits,
    listeners: Vec<ListenerCfg>,
    senders: Vec<SenderCfg>,
    /// The `listen` step of each capability, by capability index.
    steps: Vec<Option<ListenStep>>,
    log: Option<Arc<Log>>,
    inner: Mutex<Inner>,
}

fn sorted_ips(map: &HashMap<IpAddr, u64>) -> Vec<(IpAddr, u64)> {
    let mut v: Vec<(IpAddr, u64)> = map.iter().map(|(k, n)| (*k, *n)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

fn num(n: u64) -> Value {
    Value::int(i64::try_from(n).unwrap_or(i64::MAX))
}

impl Receiver {
    /// The state of a receiver, with no socket open.
    pub fn new(policy: &Policy, log: Option<Arc<Log>>) -> Receiver {
        let steps: Vec<Option<ListenStep>> = policy
            .capabilities
            .iter()
            .map(|c| match &c.step {
                policy::Step::Listen(l) => Some(l.clone()),
                _ => None,
            })
            .collect();
        let buffers = steps
            .iter()
            .map(|s| {
                s.as_ref()
                    .map_or_else(Vec::new, |l| l.senders.iter().map(|_| Buffer::default()).collect())
            })
            .collect();
        let listeners = policy.listeners.iter().map(|_| ListenerStats::default()).collect();
        Receiver {
            epoch: format!("{}-{}", util::unix_nanos(), std::process::id()),
            since: util::rfc3339_now_ms(),
            limits: policy.limits,
            listeners: policy.listeners.clone(),
            senders: policy.senders.clone(),
            steps,
            log,
            inner: Mutex::new(Inner { buffers, listeners }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Opens exactly the listeners of the policy, each on its own thread. A listener
    /// that cannot open is reported and left closed.
    pub fn open(self: &Arc<Self>) {
        for (idx, cfg) in self.listeners.iter().enumerate() {
            let addr = std::net::SocketAddr::new(cfg.bind, cfg.port);
            match cfg.transport {
                Transport::Udp => match UdpSocket::bind(addr) {
                    Ok(sock) => {
                        self.mark_open(idx);
                        let rx = Arc::clone(self);
                        std::thread::spawn(move || rx.udp_loop(idx, &sock));
                    }
                    Err(_) => self.fail(idx),
                },
                Transport::Tcp => match TcpListener::bind(addr) {
                    Ok(sock) => {
                        self.mark_open(idx);
                        let rx = Arc::clone(self);
                        std::thread::spawn(move || rx.accept_loop(idx, &sock));
                    }
                    Err(_) => self.fail(idx),
                },
            }
        }
    }

    /// Logs the close of every open listener (the sockets close with the process).
    pub fn close(&self) {
        let names: Vec<usize> = {
            let g = self.lock();
            (0..self.listeners.len()).filter(|i| g.listeners[*i].open).collect()
        };
        for i in names {
            self.lock().listeners[i].open = false;
            if let Some(l) = &self.log {
                l.listener("listener_closed", &self.listeners[i].name);
            }
        }
    }

    fn mark_open(&self, idx: usize) {
        self.lock().listeners[idx].open = true;
        if let Some(l) = &self.log {
            l.listener("listener_open", &self.listeners[idx].name);
        }
    }

    fn fail(&self, idx: usize) {
        self.lock().listeners[idx].open = false;
        if let Some(l) = &self.log {
            l.listener("listener_failed", &self.listeners[idx].name);
        }
    }

    /// True when every listener of the capability is open.
    pub fn listening(&self, cap: usize) -> bool {
        let g = self.lock();
        self.steps[cap]
            .as_ref()
            .is_some_and(|s| s.listeners.iter().all(|l| g.listeners[*l].open))
    }

    /// The sender check (ADR 0041): the index of the sender entry that holds the source
    /// address, IPv4-mapped IPv6 addresses unmapped. An address in no entry is counted as
    /// refused and gets `None`; nothing of it is kept.
    pub fn admit(&self, listener: usize, ip: IpAddr) -> Option<usize> {
        let ip = policy::unmap(ip);
        let found = self.senders.iter().position(|s| s.addresses.contains(&ip));
        if found.is_none() {
            self.lock().listeners[listener].refusals.note(ip);
        }
        found
    }

    /// The refusals counted on a listener.
    pub fn refusals(&self, listener: usize) -> Refusals {
        self.lock().listeners[listener].refusals.clone()
    }

    /// Appends one message to every buffer that takes it.
    pub fn deliver(&self, listener: usize, sender: usize, ip: IpAddr, bytes: Vec<u8>) {
        let msg = Arc::new(Msg {
            listener,
            sender_ip: policy::unmap(ip),
            received_at: util::rfc3339_now_ms(),
            bytes,
        });
        let mut g = self.lock();
        for (c, step) in self.steps.iter().enumerate() {
            let Some(step) = step else { continue };
            if !step.listeners.contains(&listener) {
                continue;
            }
            let Some(pos) = step.senders.iter().position(|s| *s == sender) else {
                continue;
            };
            let buf = &mut g.buffers[c][pos];
            buf.received += 1;
            if buf.msgs.len() >= self.limits.max_buffer_messages
                || buf.bytes + msg.bytes.len() > self.limits.max_buffer_bytes
            {
                buf.buffer_full += 1;
                continue;
            }
            buf.next_seq += 1;
            buf.bytes += msg.bytes.len();
            buf.msgs.push_back((buf.next_seq, Arc::clone(&msg)));
        }
    }

    fn format(&self, m: &Msg, base64: bool) -> String {
        let l = &self.listeners[m.listener];
        let payload = if base64 {
            ("data", Value::string(util::base64(&m.bytes)))
        } else {
            ("text", Value::string(text::sanitize(&m.bytes)))
        };
        Value::object(vec![
            payload,
            ("listener", Value::string(l.name.as_str())),
            ("transport", Value::string(l.transport.as_str())),
            ("sender", Value::string(m.sender_ip.to_string())),
            ("received_at", Value::string(m.received_at.as_str())),
        ])
        .encode()
    }

    /// Frees what the caller acknowledges, then returns the next messages of one buffer
    /// (scope 7). `sender_pos` is the position of the sender in the capability's list.
    /// `acknowledges` is true when the caller's epoch is the receiver's.
    pub fn collect(&self, cap: usize, sender_pos: usize, acknowledges: bool, after: u64) -> Batch {
        let step = self.steps[cap].as_ref().expect("a listen capability");
        let mut g = self.lock();
        let threshold = if acknowledges { after } else { 0 };
        {
            let buf = &mut g.buffers[cap][sender_pos];
            while let Some((seq, _)) = buf.msgs.front() {
                if *seq > threshold {
                    break;
                }
                if let Some((_, m)) = buf.msgs.pop_front() {
                    buf.bytes -= m.bytes.len();
                }
            }
        }
        let buf = &g.buffers[cap][sender_pos];
        let mut items: Vec<String> = Vec::new();
        let (mut first, mut last, mut size) = (0u64, 0u64, 0usize);
        let mut more = false;
        for (seq, m) in &buf.msgs {
            if items.len() >= self.limits.max_items {
                more = true;
                break;
            }
            let text = self.format(m, step.base64);
            // The size counted is that of the item value as it is written in the answer,
            // that is as a JSON string with its escapes. The first item is returned even
            // above the limit, so that a message larger than `max_answer_bytes` cannot
            // block its buffer for ever (open point for the maintainer).
            let written = Value::string(text.as_str()).encode().len();
            if !items.is_empty() && size + written > self.limits.max_answer_bytes {
                more = true;
                break;
            }
            size += written;
            if items.is_empty() {
                first = *seq;
            }
            last = *seq;
            items.push(text);
        }

        let mut counters = vec![
            ("received", num(buf.received)),
            ("buffer_full", num(buf.buffer_full)),
        ];
        let (mut refused, mut too_large, mut framing, mut incomplete, mut conns) = (0, 0, 0, 0, 0);
        let mut by_ip: HashMap<IpAddr, u64> = HashMap::new();
        let mut listening = true;
        for l in &step.listeners {
            let st = &g.listeners[*l];
            listening &= st.open;
            refused += st.refusals.total();
            too_large += st.frame_too_large;
            framing += st.framing_error;
            incomplete += st.incomplete_message;
            conns += st.connections_refused;
            for (ip, n) in &st.refusals.by_ip {
                *by_ip.entry(*ip).or_insert(0) += n;
            }
        }
        counters.extend([
            ("refused_sender", num(refused)),
            ("frame_too_large", num(too_large)),
            ("framing_error", num(framing)),
            ("incomplete_message", num(incomplete)),
            ("connections_refused", num(conns)),
        ]);
        let listed: Vec<Value> = sorted_ips(&by_ip)
            .into_iter()
            .take(MAX_LISTED_REFUSALS)
            .map(|(ip, n)| {
                Value::object(vec![
                    ("address", Value::string(ip.to_string())),
                    ("count", num(n)),
                ])
            })
            .collect();
        let stream = Value::object(vec![
            ("epoch", Value::string(self.epoch.as_str())),
            ("first", num(first)),
            ("last", num(last)),
            ("more", Value::Bool(more)),
            ("listening", Value::Bool(listening)),
            ("since", Value::string(self.since.as_str())),
            ("counters", Value::object(counters)),
            ("refused_senders", Value::Arr(listed)),
        ]);
        Batch { items, stream }
    }

    // ------------------------------------------------------------ socket threads

    fn udp_loop(&self, idx: usize, sock: &UdpSocket) {
        let mut buf = vec![0u8; 65_536];
        loop {
            match sock.recv_from(&mut buf) {
                Ok((n, from)) => {
                    if let Some(s) = self.admit(idx, from.ip()) {
                        self.deliver(idx, s, from.ip(), buf[..n].to_vec());
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::Interrupted
                            | std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => {
                    self.fail(idx);
                    return;
                }
            }
        }
    }

    fn accept_loop(self: &Arc<Self>, idx: usize, sock: &TcpListener) {
        let mut errors = 0u32;
        loop {
            match sock.accept() {
                Ok((stream, peer)) => {
                    errors = 0;
                    let Some(sender) = self.admit(idx, peer.ip()) else {
                        drop(stream);
                        continue;
                    };
                    {
                        let mut g = self.lock();
                        let st = &mut g.listeners[idx];
                        if st.connections >= self.limits.max_connections {
                            st.connections_refused += 1;
                            drop(g);
                            drop(stream);
                            continue;
                        }
                        st.connections += 1;
                    }
                    let rx = Arc::clone(self);
                    let ip = peer.ip();
                    std::thread::spawn(move || {
                        rx.serve_connection(idx, sender, ip, stream);
                        rx.lock().listeners[idx].connections -= 1;
                    });
                }
                Err(_) => {
                    errors += 1;
                    if errors > 1000 {
                        self.fail(idx);
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
    }

    fn serve_connection(&self, idx: usize, sender: usize, ip: IpAddr, mut stream: std::net::TcpStream) {
        let cfg = &self.listeners[idx];
        let _ = stream.set_read_timeout(Some(Duration::from_secs(self.limits.idle_timeout_s)));
        let mut framer = Framer::new(cfg.framing, self.limits.max_message_bytes);
        let mut chunk = vec![0u8; 8192];
        let mut out: Vec<Vec<u8>> = Vec::new();
        loop {
            // A read that fails, times out or ends closes the connection.
            let n = match stream.read(&mut chunk) {
                Ok(n) if n > 0 => n,
                _ => {
                    if framer.incomplete() {
                        self.lock().listeners[idx].incomplete_message += 1;
                    }
                    return;
                }
            };
            out.clear();
            let res = framer.push(&chunk[..n], &mut out);
            for m in out.drain(..) {
                self.deliver(idx, sender, ip, m);
            }
            if let Err(e) = res {
                let mut g = self.lock();
                let st = &mut g.listeners[idx];
                match e {
                    FrameError::Format => st.framing_error += 1,
                    FrameError::TooLarge => st.frame_too_large += 1,
                }
                return;
            }
        }
    }
}
