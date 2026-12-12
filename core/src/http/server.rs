//! The hyper server (Q1): HTTP/1.1 over TCP, on tokio. Plain HTTP only: TLS is terminated
//! in front of the core (Q9). A request is read with a size cap, handed to [`Api`] on a
//! blocking thread (the store is synchronous), and its response written back.

use super::{Api, MAX_BODY_BYTES, Request, Response};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use std::convert::Infallible;
use std::io;
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::time::Duration;

/// How long a client may take to send the headers of a request.
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);

fn plain(status: u16, text: &str) -> hyper::Response<Full<Bytes>> {
    let mut response = hyper::Response::new(Full::new(Bytes::from(text.to_owned())));
    *response.status_mut() = hyper::StatusCode::from_u16(status).unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    response
}

fn into_hyper(response: Response) -> hyper::Response<Full<Bytes>> {
    let mut out = hyper::Response::new(Full::new(Bytes::from(response.body)));
    *out.status_mut() = hyper::StatusCode::from_u16(response.status).unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    for (name, value) in response.headers {
        if let (Ok(name), Ok(value)) =
            (hyper::header::HeaderName::from_bytes(name.as_bytes()), hyper::header::HeaderValue::from_str(&value))
        {
            out.headers_mut().append(name, value);
        }
    }
    out
}

async fn answer(api: Arc<Api>, peer: SocketAddr, req: hyper::Request<Incoming>) -> Result<hyper::Response<Full<Bytes>>, Infallible> {
    let (parts, body) = req.into_parts();
    let headers = parts
        .headers
        .iter()
        .filter_map(|(name, value)| value.to_str().ok().map(|v| (name.as_str().to_owned(), v.to_owned())))
        .collect();
    // One byte more than the cap, so that the API sees an oversized body and answers 413.
    // An error here is an oversized body (the only error `Limited` adds) or a broken
    // connection: the API is handed a body over the cap and answers 413. It runs on a
    // blocking thread like every other call, because the store may block on its own runtime.
    let body = match Limited::new(body, MAX_BODY_BYTES + 1).collect().await {
        Ok(collected) => collected.to_bytes().to_vec(),
        Err(_) => vec![0u8; MAX_BODY_BYTES + 1],
    };
    let request = Request {
        method: parts.method.as_str().to_owned(),
        path: parts.uri.path().to_owned(),
        headers,
        body,
        remote: peer.ip().to_string(),
    };
    match tokio::task::spawn_blocking(move || api.handle(&request)).await {
        Ok(response) => Ok(into_hyper(response)),
        Err(_) => Ok(plain(500, "internal error")),
    }
}

/// Serves the API on a bound listener. It returns only on an error of the listener.
pub fn serve(listener: TcpListener, api: Arc<Api>) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::from_std(listener)?;
        loop {
            let (stream, peer) = listener.accept().await?;
            let api = Arc::clone(&api);
            tokio::spawn(async move {
                let service = service_fn(move |req| answer(Arc::clone(&api), peer, req));
                let _ = http1::Builder::new()
                    .timer(TokioTimer::new())
                    .header_read_timeout(HEADER_TIMEOUT)
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            });
        }
    })
}
