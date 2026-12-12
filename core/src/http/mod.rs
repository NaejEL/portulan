//! The core's HTTP layer: the login routes of `/api/v1/` and the mount point for the
//! routes of later API specs (ADR 0013, ADR 0029).
//!
//! [`Api`] is a function from a [`Request`] to a [`Response`], with no socket, so that tests
//! drive it directly. `server` puts it behind a hyper server.

mod api;
pub mod server;
mod wire;

pub use api::{Api, Config, HandlerResponse, MAX_BODY_BYTES};

/// A request, as the HTTP layer sees it.
#[derive(Clone, Debug, Default)]
pub struct Request {
    /// The method, in capitals.
    pub method: String,
    /// The path, with no query string.
    pub path: String,
    /// The headers, in the order received.
    pub headers: Vec<(String, String)>,
    /// The body, at most [`MAX_BODY_BYTES`] plus one byte (the server stops reading there).
    pub body: Vec<u8>,
    /// The TCP peer address, without the port. `X-Forwarded-For` is never read (Q13).
    pub remote: String,
}

impl Request {
    /// The first header of this name, compared without regard to case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// Every value of the headers of this name.
    pub fn headers_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.headers.iter().filter(move |(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// A response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// The headers, `Content-Type` included.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// The first header of this name, compared without regard to case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// Every value of the headers of this name.
    pub fn headers_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.headers.iter().filter(move |(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// The body as text.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}
