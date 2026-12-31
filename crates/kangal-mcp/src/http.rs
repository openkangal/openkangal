// SPDX-License-Identifier: AGPL-3.0-or-later
//! The MCP Streamable HTTP transport (protocol 2025-06-18), in its simplest
//! conforming form, over a small HTTP/1.1 server on `std::net`.
//!
//! - One endpoint, [`PATH`] (`/mcp`), on 127.0.0.1 only ([`bind`]).
//! - `POST` with one JSON-RPC message (or a batch): a request is answered
//!   with `200` and `Content-Type: application/json`; a message that needs no
//!   answer (notifications, responses) with `202 Accepted` and no body. A
//!   message the handler cannot attribute to a request (not JSON, not a
//!   JSON-RPC object: the error response has `id: null`) is answered `400 Bad
//!   Request` with that JSON-RPC error as the body, as the specification asks
//!   for input the server cannot accept.
//! - A request with a `progressToken` from a client that takes
//!   `text/event-stream` is answered as a stream: its progress, then its
//!   answer (http_stream.rs).
//! - `initialize` is answered with a session (`Mcp-Session-Id`); requests of
//!   one session cancel their own calls only. `DELETE` ends it. A client that
//!   sends none is served all the same.
//! - `GET` (the server says nothing outside a call, so there is no stream to
//!   open) and every other method: `405 Method Not Allowed`, `Allow: POST,
//!   DELETE`; [`SOURCE_PATH`] takes only `GET` (`Allow: GET`).
//! - The token, the rate and the sessions are [`Guard`]'s.
//! - Security: a request whose `Origin` (or `Host`) is not a loopback name is
//!   refused with `403` (DNS rebinding protection). A request
//!   without `Host`, a `POST` without `Content-Type: application/json`, and a
//!   request that repeats a header the checks rely on ([`SINGLE_HEADERS`]) or
//!   gives both `Content-Length` and `Transfer-Encoding` are refused with
//!   `400` / `415`. A `MCP-Protocol-Version`
//!   header that names a version this server does not speak is refused with
//!   `400`; without one the client is taken to speak 2025-03-26 as the
//!   specification says, which needs nothing different here.
//! - A stream is not resumed: a client that lost it asks `get_state`.
//!
//! The transport does not handle messages itself: it calls a [`Dispatch`]
//! with the body text and sends what it returns. Anyone who can connect to
//! the port can drive the program (with a token: anyone who has it); it is
//! opt-in and local only.

use crate::guard::{self, Guard};
use crate::{http_stream, PROTOCOL_VERSIONS};
use kangal_core::name::WORD;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The MCP endpoint.
pub const PATH: &str = "/mcp";
/// Answers a `GET` with the URL of the program's source code.
pub const SOURCE_PATH: &str = "/source";
/// The largest request body accepted (documents travel as text).
pub const MAX_BODY: usize = 32 << 20;
/// The largest request head (request line and headers) accepted.
const MAX_HEAD: usize = 64 << 10;
/// A connection idle this long is closed.
const IDLE: Duration = Duration::from_secs(300);
/// A whole request (its first byte to its last) must arrive within this time,
/// however slowly the client sends it (slowloris).
const REQUEST_DEADLINE: Duration = Duration::from_secs(120);
/// A write that makes no progress this long fails the connection.
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// So long a finished connection waits for the client to close its end.
const LINGER: Duration = Duration::from_secs(1);
/// The most connections served at once; further ones are refused with `503`.
pub const MAX_CONNECTIONS: usize = 64;

/// One message of a client.
pub struct Ask<'a> {
    pub message: &'a str,
    /// Its session, empty without one.
    pub client: &'a str,
    /// The name it gave when it initialized, else [`crate::UNNAMED`].
    pub name: &'a str,
    /// Takes the notifications sent before the answer, or nothing, only to
    /// see whether the client is there; false: it is gone.
    pub tell: Option<&'a mut dyn FnMut(Option<&str>) -> bool>,
}

/// Handles one message: the response, or `None` when there is nothing to
/// answer. May block (it usually waits for the thread that owns the session).
pub type Dispatch = Arc<dyn Fn(Ask<'_>) -> Option<String> + Send + Sync>;

/// A listener on `127.0.0.1:port` (port 0: any free port).
pub fn bind(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port))
}

/// The endpoint URL for a listener's address, e.g. `http://127.0.0.1:8765/mcp`.
pub fn url(address: SocketAddr) -> String {
    format!("http://{address}{PATH}")
}

/// Counts the connections being served; at the cap, [`Gate::enter`] refuses.
#[derive(Debug, Clone)]
pub struct Gate {
    open: Arc<AtomicUsize>,
    max: usize,
}

/// One admitted connection; leaves the gate when dropped.
#[derive(Debug)]
pub struct Permit(Arc<AtomicUsize>);

impl Drop for Permit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Gate {
    pub fn new(max: usize) -> Gate {
        Gate {
            open: Arc::new(AtomicUsize::new(0)),
            max,
        }
    }

    /// A permit, or `None` when `max` connections are already open.
    pub fn enter(&self) -> Option<Permit> {
        let mut now = self.open.load(Ordering::SeqCst);
        loop {
            if now >= self.max {
                return None;
            }
            match self
                .open
                .compare_exchange(now, now + 1, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return Some(Permit(self.open.clone())),
                Err(seen) => now = seen,
            }
        }
    }
}

/// Answers a refused connection with `503` and closes it, without ever
/// blocking the accept thread: the short answer is written once without
/// waiting (it fits the socket's send buffer); a client that does not take it
/// at once just sees the connection close.
fn refuse(mut stream: TcpStream) {
    if stream.set_nonblocking(true).is_err() {
        return;
    }
    let _ = write_response(
        &mut stream,
        &Response::text(503, "Service Unavailable: too many connections"),
        true,
    );
}

/// How long the accept loop waits after a failed `accept`, so that an error
/// that repeats at once (too many open files, out of memory) does not spin a
/// core. Errors that belong to one connection that went away cost no wait.
#[derive(Debug, Default)]
pub struct Backoff {
    wait: Option<Duration>,
}

impl Backoff {
    /// The first wait after a lasting error.
    pub const FIRST: Duration = Duration::from_millis(10);
    /// The longest wait.
    pub const MAX: Duration = Duration::from_secs(1);

    /// The wait before the next `accept` after `error`; doubles while the
    /// errors go on, up to [`Backoff::MAX`].
    pub fn failed(&mut self, error: &io::Error) -> Duration {
        use io::ErrorKind::*;
        if matches!(
            error.kind(),
            ConnectionAborted | ConnectionReset | Interrupted | WouldBlock
        ) {
            return Duration::ZERO;
        }
        let wait = self.wait.map_or(Self::FIRST, |w| (w * 2).min(Self::MAX));
        self.wait = Some(wait);
        wait
    }

    /// A connection was accepted: the next error starts again from
    /// [`Backoff::FIRST`].
    pub fn accepted(&mut self) {
        self.wait = None;
    }
}

/// Accepts connections on `listener` until it fails, each served on its own
/// thread by [`serve_connection`]; over [`MAX_CONNECTIONS`] at once, a new one
/// is answered `503`.
pub fn serve(listener: TcpListener, dispatch: Dispatch, guard: Guard) -> io::Result<()> {
    serve_limited(listener, dispatch, guard, MAX_CONNECTIONS)
}

/// [`serve`] with an explicit connection cap.
pub fn serve_limited(
    listener: TcpListener,
    dispatch: Dispatch,
    guard: Guard,
    max: usize,
) -> io::Result<()> {
    let guard = Arc::new(guard);
    let gate = Gate::new(max);
    let mut backoff = Backoff::default();
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(stream) => {
                backoff.accepted();
                stream
            }
            Err(e) => {
                let wait = backoff.failed(&e);
                if !wait.is_zero() {
                    std::thread::sleep(wait);
                }
                continue;
            }
        };
        let Some(permit) = gate.enter() else {
            refuse(stream);
            continue;
        };
        let (dispatch, guard) = (dispatch.clone(), guard.clone());
        let spawned = std::thread::Builder::new()
            .name("mcp-http-connection".into())
            .spawn(move || {
                let _permit = permit;
                let _ = serve_connection(stream, &*dispatch, &guard);
            });
        if let Err(e) = spawned {
            // Out of threads: the permit went with the closure; keep serving.
            eprintln!("{WORD}: MCP HTTP could not start a connection thread: {e}");
        }
    }
    Ok(())
}

/// Runs [`serve`] on a background thread.
pub fn spawn(listener: TcpListener, dispatch: Dispatch, guard: Guard) -> io::Result<()> {
    std::thread::Builder::new()
        .name("mcp-http".into())
        .spawn(move || {
            if let Err(e) = serve(listener, dispatch, guard) {
                eprintln!("{WORD}: MCP HTTP server stopped: {e}");
            }
        })?;
    Ok(())
}

/// One parsed HTTP request.
#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    pub target: String,
    pub version: String,
    /// Header names in lower case, values trimmed.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// One HTTP response.
#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub content_type: Option<&'static str>,
    /// The methods an `Allow` header names (with `405`).
    pub allow: Option<&'static str>,
    /// Further headers.
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub(crate) fn with(mut self, header: &'static str, value: String) -> Response {
        self.headers.push((header, value));
        self
    }

    fn empty(status: u16) -> Response {
        Response {
            status,
            content_type: None,
            allow: None,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub(crate) fn text(status: u16, text: &str) -> Response {
        Response {
            status,
            content_type: Some("text/plain; charset=utf-8"),
            allow: None,
            headers: Vec::new(),
            body: text.as_bytes().to_vec(),
        }
    }

    fn json(status: u16, json: String) -> Response {
        Response {
            status,
            content_type: Some("application/json"),
            allow: None,
            headers: Vec::new(),
            body: json.into_bytes(),
        }
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        411 => "Length Required",
        408 => "Request Timeout",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

/// Serves HTTP/1.1 requests on one connection (kept alive unless the client
/// asks to close) until it closes, fails or stays idle too long.
pub fn serve_connection(
    stream: TcpStream,
    dispatch: &dyn Fn(Ask<'_>) -> Option<String>,
    guard: &Guard,
) -> io::Result<()> {
    stream.set_read_timeout(Some(IDLE))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let _ = stream.set_nodelay(true);
    let mut reader = BufReader::new(Timed::new(stream.try_clone()?));
    let mut writer = stream;
    let served = serve_requests(&mut reader, &mut writer, dispatch, guard);
    finish(&writer);
    served
}

/// Ends the connection so that the client can read all of the last answer:
/// says that nothing more comes, then takes what the client still sends for
/// a moment. A socket closed with unread input is reset, and the answer is
/// lost with it (RFC 9112 §9.6).
fn finish(mut stream: &TcpStream) {
    if stream.shutdown(Shutdown::Write).is_err() {
        return;
    }
    let until = Instant::now() + LINGER;
    let mut rest = [0u8; 4096];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            return;
        }
        if !matches!(stream.read(&mut rest), Ok(n) if n > 0) {
            return;
        }
    }
}

/// The requests of one connection, one after the other.
fn serve_requests(
    reader: &mut BufReader<Timed>,
    writer: &mut TcpStream,
    dispatch: &dyn Fn(Ask<'_>) -> Option<String>,
    guard: &Guard,
) -> io::Result<()> {
    loop {
        reader.get_mut().restart();
        let request = match read_request(reader) {
            Ok(Some(request)) => request,
            Ok(None) => return Ok(()),
            Err(Bad::Io(e)) => {
                if e.kind() == io::ErrorKind::TimedOut && reader.get_ref().expired() {
                    let _ = write_response(
                        writer,
                        &Response::text(408, "Request Timeout: the request came too slowly"),
                        true,
                    );
                }
                return Err(e);
            }
            Err(Bad::Status(status, text)) => {
                write_response(writer, &Response::text(status, text), true)?;
                return Ok(());
            }
        };
        let connection = request.header("connection").unwrap_or("");
        let close = connection.eq_ignore_ascii_case("close")
            || (request.version == "HTTP/1.0" && !connection.eq_ignore_ascii_case("keep-alive"));
        let response = match check(&request, guard) {
            Ok(message) if http_stream::wanted(&request, message) => {
                let (client, name) = client_of(&request, guard);
                return http_stream::answer(writer, (client, &name), message, dispatch);
            }
            Ok(message) => answer(&request, message, dispatch, guard),
            Err(refused) => refused,
        };
        write_response(writer, &response, close)?;
        if close {
            return Ok(());
        }
    }
}

/// A stream whose reads stop at a deadline that starts with the first byte of
/// a request, so a client cannot hold a thread by sending a request slowly.
struct Timed {
    stream: TcpStream,
    deadline: Option<Instant>,
}

impl Timed {
    fn new(stream: TcpStream) -> Timed {
        Timed {
            stream,
            deadline: None,
        }
    }

    /// Waits for the next request: only the idle timeout applies until its
    /// first byte arrives.
    fn restart(&mut self) {
        self.deadline = None;
        let _ = self.stream.set_read_timeout(Some(IDLE));
    }

    fn expired(&self) -> bool {
        self.deadline.is_some_and(|d| Instant::now() >= d)
    }
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(deadline) = self.deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.stream.set_read_timeout(Some(left.min(IDLE)))?;
        }
        let n = self.stream.read(buf)?;
        if n > 0 && self.deadline.is_none() {
            self.deadline = Some(Instant::now() + REQUEST_DEADLINE);
        }
        Ok(n)
    }
}

enum Bad {
    Io(io::Error),
    Status(u16, &'static str),
}

impl From<io::Error> for Bad {
    fn from(e: io::Error) -> Bad {
        Bad::Io(e)
    }
}

/// Reads one line of the request head (without the line end), counting it
/// against `budget`.
fn head_line(reader: &mut impl BufRead, budget: &mut usize) -> Result<Option<String>, Bad> {
    let mut line = Vec::new();
    let n = reader
        .by_ref()
        .take(*budget as u64 + 1)
        .read_until(b'\n', &mut line)?;
    if n == 0 {
        return Ok(None);
    }
    if n > *budget || !line.ends_with(b"\n") {
        return Err(Bad::Status(431, "request head too large or truncated"));
    }
    *budget -= n;
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
    String::from_utf8(line)
        .map(Some)
        .map_err(|_| Bad::Status(400, "request head is not UTF-8"))
}

/// Headers the server decides on, so each may appear at most once: two
/// values could pass a check with one and be used with the other.
pub const SINGLE_HEADERS: &[&str] = &[
    "host",
    "origin",
    "content-length",
    "transfer-encoding",
    "content-type",
    "mcp-protocol-version",
    "authorization",
    guard::SESSION,
];

/// Reads one request; `None` when the connection closed between requests.
fn read_request(reader: &mut impl BufRead) -> Result<Option<Request>, Bad> {
    let mut budget = MAX_HEAD;
    // Tolerate empty lines before a request line (RFC 9112 §2.2).
    let line = loop {
        match head_line(reader, &mut budget)? {
            None => return Ok(None),
            Some(l) if l.is_empty() => continue,
            Some(l) => break l,
        }
    };
    let mut parts = line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Bad::Status(400, "malformed request line"));
    };
    if !version.starts_with("HTTP/1.") {
        return Err(Bad::Status(400, "only HTTP/1.x is spoken"));
    }
    let mut request = Request {
        method: method.to_owned(),
        target: target.to_owned(),
        version: version.to_owned(),
        ..Request::default()
    };
    loop {
        let Some(line) = head_line(reader, &mut budget)? else {
            return Err(Bad::Status(400, "connection closed in the request head"));
        };
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(Bad::Status(400, "malformed header"));
        };
        let name = name.trim().to_ascii_lowercase();
        if SINGLE_HEADERS.contains(&name.as_str()) && request.header(&name).is_some() {
            return Err(Bad::Status(
                400,
                "a header that may appear once is repeated",
            ));
        }
        request.headers.push((name, value.trim().to_owned()));
    }
    if request.header("transfer-encoding").is_some() && request.header("content-length").is_some() {
        return Err(Bad::Status(
            400,
            "both Content-Length and Transfer-Encoding are given",
        ));
    }
    let chunked = request
        .header("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
    if chunked {
        request.body = read_chunked(reader)?;
    } else if let Some(length) = request.header("content-length") {
        let length: usize = length
            .parse()
            .map_err(|_| Bad::Status(400, "bad Content-Length"))?;
        if length > MAX_BODY {
            return Err(Bad::Status(413, "request body too large"));
        }
        request.body = read_exactly(reader, length)?;
    } else if request.method == "POST" {
        return Err(Bad::Status(411, "a POST needs a Content-Length"));
    }
    Ok(Some(request))
}

/// Exactly `length` bytes, the buffer growing as they arrive (a client that
/// announces a large body and sends none costs no memory).
fn read_exactly(reader: &mut impl Read, length: usize) -> Result<Vec<u8>, Bad> {
    let mut data = Vec::new();
    let n = reader.take(length as u64).read_to_end(&mut data)?;
    if n < length {
        return Err(Bad::Io(io::ErrorKind::UnexpectedEof.into()));
    }
    Ok(data)
}

/// A chunked request body (RFC 9112 §7.1); trailers are skipped.
fn read_chunked(reader: &mut impl BufRead) -> Result<Vec<u8>, Bad> {
    let mut body = Vec::new();
    let mut budget = MAX_HEAD;
    loop {
        let Some(line) = head_line(reader, &mut budget)? else {
            return Err(Bad::Status(400, "truncated chunked body"));
        };
        let size = line.split(';').next().unwrap_or("").trim();
        let size =
            usize::from_str_radix(size, 16).map_err(|_| Bad::Status(400, "bad chunk size"))?;
        if size == 0 {
            // Trailers up to the empty line.
            while let Some(line) = head_line(reader, &mut budget)? {
                if line.is_empty() {
                    break;
                }
            }
            return Ok(body);
        }
        match body.len().checked_add(size) {
            Some(total) if total <= MAX_BODY => {}
            _ => return Err(Bad::Status(413, "request body too large")),
        }
        body.extend(read_exactly(reader, size)?);
        let mut end = [0u8; 2];
        reader.read_exact(&mut end)?;
        if &end != b"\r\n" {
            return Err(Bad::Status(400, "bad chunk end"));
        }
    }
}

fn write_response(writer: &mut impl Write, response: &Response, close: bool) -> io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n",
        response.status,
        reason(response.status),
        response.body.len()
    );
    if let Some(content_type) = response.content_type {
        head.push_str(&format!("Content-Type: {content_type}\r\n"));
    }
    if let Some(allow) = response.allow {
        head.push_str(&format!("Allow: {allow}\r\n"));
    }
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(if close {
        "Connection: close\r\n\r\n"
    } else {
        "Connection: keep-alive\r\n\r\n"
    });
    writer.write_all(head.as_bytes())?;
    writer.write_all(&response.body)?;
    writer.flush()
}

/// Whether `host` (a `Host` header value or the host part of an origin,
/// optionally with a port) names this machine's loopback interface.
fn is_loopback_host(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        match rest.split_once(']') {
            Some((inner, "")) => inner,
            Some((inner, port)) if port.strip_prefix(':').is_some_and(is_port) => inner,
            _ => return false,
        }
    } else {
        match host.rsplit_once(':') {
            Some((name, port)) if is_port(port) => name,
            Some(_) => return false,
            None => host,
        }
    };
    let name = name.to_ascii_lowercase();
    name == "localhost" || name == "127.0.0.1" || name == "::1"
}

/// Whether `digits` is a port number (1 to 5 digits).
fn is_port(digits: &str) -> bool {
    (1..=5).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Whether an `Origin` header value is a page on this machine.
fn is_loopback_origin(origin: &str) -> bool {
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    rest.is_some_and(|r| !r.contains('/') && is_loopback_host(r))
}

/// Whether an `Accept` header value allows a JSON response.
fn accepts_json(accept: &str) -> bool {
    accept.split(',').any(|range| {
        let media = range
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        matches!(media.as_str(), "application/json" | "application/*" | "*/*")
    })
}

/// Whether `reply` is an error response with `id: null` (the input could
/// not be attributed to a request).
fn is_unattributed_error(reply: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(reply).is_ok_and(|v| {
        v.get("error").is_some() && v.get("id").is_some_and(serde_json::Value::is_null)
    })
}

/// The response to one request: checks, then `dispatch` for a POST to the
/// endpoint.
pub fn respond(
    request: &Request,
    dispatch: &dyn Fn(Ask<'_>) -> Option<String>,
    guard: &Guard,
) -> Response {
    match check(request, guard) {
        Ok(message) => answer(request, message, dispatch, guard),
        Err(refused) => refused,
    }
}

/// The message `request` brings, or the response that needs none.
fn check<'a>(request: &'a Request, guard: &Guard) -> Result<&'a str, Response> {
    // Also checked while reading (where it matters for the body's framing);
    // again here for requests built another way.
    let repeated = SINGLE_HEADERS.iter().any(|single| {
        request
            .headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(single))
            .count()
            > 1
    });
    if repeated {
        return Err(Response::text(
            400,
            "Bad Request: a header that may appear once is repeated",
        ));
    }
    // HTTP/1.1 requires Host (RFC 9112 section 3.2); without it the DNS
    // rebinding check below would have nothing to look at, so 1.0 needs it too.
    if request.header("host").is_none() {
        return Err(Response::text(
            400,
            "Bad Request: the Host header is missing",
        ));
    }
    if let Some(origin) = request.header("origin") {
        if !is_loopback_origin(origin) {
            return Err(Response::text(
                403,
                "Forbidden: the Origin is not on this machine",
            ));
        }
    }
    if let Some(host) = request.header("host") {
        if !is_loopback_host(host) {
            return Err(Response::text(
                403,
                "Forbidden: the Host is not this machine",
            ));
        }
    }
    let path = request.target.split('?').next().unwrap_or("");
    let now = Instant::now();
    if path != PATH {
        if let Some(refused) = guard.refuse_stranger(now) {
            return Err(refused);
        }
    }
    // AGPL-3.0 section 13: whoever talks to the server can find the source.
    if path == SOURCE_PATH {
        if request.method == "GET" {
            return Err(Response::text(200, &format!("{}\n", crate::SOURCE_URL)));
        }
        let mut response = Response::text(405, "Method Not Allowed: GET /source");
        response.allow = Some("GET");
        return Err(response);
    }
    if path != PATH {
        return Err(Response::text(404, "Not Found: the MCP endpoint is /mcp"));
    }
    if let Some(refused) = guard.refuse(request, now) {
        return Err(refused);
    }
    if request.method == "DELETE" {
        let session = request.header(guard::SESSION);
        return Err(match session.map(|s| guard.end(s)) {
            Some(true) => Response::empty(204),
            Some(false) => Response::text(404, "Not Found: no such session"),
            None => Response::text(400, "Bad Request: DELETE ends a session; name it"),
        });
    }
    if request.method != "POST" {
        let mut response = Response::text(
            405,
            "Method Not Allowed: POST JSON-RPC messages (no event stream outside a call)",
        );
        response.allow = Some("POST, DELETE");
        return Err(response);
    }
    if let Some(version) = request.header("mcp-protocol-version") {
        if !PROTOCOL_VERSIONS.contains(&version) {
            return Err(Response::text(
                400,
                "Bad Request: unsupported MCP-Protocol-Version",
            ));
        }
    }
    if let Some(accept) = request.header("accept") {
        if !accepts_json(accept) {
            return Err(Response::text(
                406,
                "Not Acceptable: responses are application/json",
            ));
        }
    }
    let media = request
        .header("content-type")
        .map(|t| t.split(';').next().unwrap_or("").trim());
    if !media.is_some_and(|m| m.eq_ignore_ascii_case("application/json")) {
        return Err(Response::text(
            415,
            "Unsupported Media Type: send Content-Type: application/json",
        ));
    }
    let Ok(text) = std::str::from_utf8(&request.body) else {
        return Err(Response::json(
            400,
            serde_json::json!({"jsonrpc": "2.0", "id": null, "error": {"code": crate::code::PARSE_ERROR, "message": "Parse error: the body is not UTF-8"}}).to_string(),
        ));
    };
    Ok(text)
}

/// The session `request` names, empty without one, and the name of its
/// client.
fn client_of<'a>(request: &'a Request, guard: &Guard) -> (&'a str, String) {
    let session = request.header(guard::SESSION).unwrap_or("");
    let name = guard.name_of(session);
    (session, name.unwrap_or_else(|| crate::UNNAMED.to_owned()))
}

/// The answer of `dispatch` to `message`; a client that initialized gets a
/// session with it.
fn answer(
    request: &Request,
    message: &str,
    dispatch: &dyn Fn(Ask<'_>) -> Option<String>,
    guard: &Guard,
) -> Response {
    let (client, name) = client_of(request, guard);
    let ask = Ask {
        message,
        client,
        name: &name,
        tell: None,
    };
    let Some(reply) = dispatch(ask) else {
        return Response::empty(202);
    };
    if is_unattributed_error(&reply) {
        return Response::json(400, reply);
    }
    let read = |text: &str| serde_json::from_str::<serde_json::Value>(text).ok();
    let begins = message
        .contains("\"initialize\"")
        .then(|| read(message).filter(|m| m["method"] == "initialize"))
        .flatten()
        .filter(|_| read(&reply).is_some_and(|r| r.get("result").is_some()));
    let response = Response::json(200, reply);
    match begins {
        Some(m) => {
            let name = m["params"]["clientInfo"]["name"].as_str();
            response.with("Mcp-Session-Id", guard.begin(name))
        }
        None => response,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_names_only() {
        for ok in [
            "localhost",
            "LOCALHOST:8765",
            "127.0.0.1",
            "127.0.0.1:1",
            "[::1]",
            "[::1]:8765",
        ] {
            assert!(is_loopback_host(ok), "{ok}");
        }
        for bad in [
            "evil.com",
            "evil.com:8765",
            "127.0.0.2",
            "localhost.evil.com",
            "[::2]:1",
            "localhost:x",
            "",
        ] {
            assert!(!is_loopback_host(bad), "{bad}");
        }
        assert!(is_loopback_origin("http://localhost:3000"));
        assert!(is_loopback_origin("https://127.0.0.1"));
        for bad in [
            "null",
            "http://evil.com",
            "file://",
            "http://localhost/x",
            "ftp://localhost",
        ] {
            assert!(!is_loopback_origin(bad), "{bad}");
        }
    }

    #[test]
    fn accept_headers() {
        assert!(accepts_json("application/json, text/event-stream"));
        assert!(accepts_json(
            "text/event-stream;q=0.9, application/json;q=1"
        ));
        assert!(accepts_json("*/*"));
        assert!(!accepts_json("text/event-stream"));
        assert!(!accepts_json("text/html"));
    }

    #[test]
    fn chunked_bodies_are_joined() {
        let raw = b"POST /mcp HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n5;x=y\r\npedia\r\n0\r\nTrailer: 1\r\n\r\n";
        let request = read_request(&mut &raw[..]).ok().flatten().unwrap();
        assert_eq!(request.body, b"Wikipedia");
        assert_eq!(request.header("Transfer-Encoding"), Some("chunked"));
    }

    fn read_raw(raw: &[u8]) -> Result<Option<Request>, Bad> {
        read_request(&mut &raw[..])
    }

    #[test]
    fn chunk_sizes_that_overflow_are_refused() {
        let raw = b"POST /mcp HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nA\r\nffffffffffffffff\r\n";
        assert!(matches!(read_raw(raw), Err(Bad::Status(413, _))));
        let raw =
            b"POST /mcp HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n10000000000000000000\r\n";
        assert!(matches!(read_raw(raw), Err(Bad::Status(400, _))));
        // Over the limit without overflow.
        let raw = b"POST /mcp HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n4000000\r\n";
        assert!(matches!(read_raw(raw), Err(Bad::Status(413, _))));
    }

    #[test]
    fn an_announced_body_that_never_comes_costs_no_buffer() {
        let raw = b"POST /mcp HTTP/1.1\r\nContent-Length: 33554432\r\n\r\nabc";
        assert!(matches!(read_raw(raw), Err(Bad::Io(_))));
        let raw = b"POST /mcp HTTP/1.1\r\nContent-Length: 3\r\n\r\nabc";
        assert_eq!(read_raw(raw).ok().flatten().unwrap().body, b"abc");
        let raw = b"POST /mcp HTTP/1.1\r\nContent-Length: 33554433\r\n\r\n";
        assert!(matches!(read_raw(raw), Err(Bad::Status(413, _))));
    }

    #[test]
    fn the_gate_caps_open_connections() {
        let gate = Gate::new(2);
        let a = gate.enter().unwrap();
        let _b = gate.enter().unwrap();
        assert!(gate.enter().is_none());
        drop(a);
        assert!(gate.enter().is_some());
    }

    #[test]
    fn the_source_is_served_at_source() {
        let get = |method: &str, target: &str| {
            let request = Request {
                method: method.into(),
                target: target.into(),
                version: "HTTP/1.1".into(),
                headers: vec![("host".into(), "127.0.0.1".into())],
                ..Request::default()
            };
            respond(&request, &|_| None, &Guard::open())
        };
        let r = get("GET", "/source");
        assert_eq!(r.status, 200);
        assert!(String::from_utf8(r.body)
            .unwrap()
            .contains(crate::SOURCE_URL));
        let r = get("POST", "/source");
        assert_eq!(r.status, 405);
        assert_eq!(r.allow, Some("GET"), "/source takes GET only");
        assert_eq!(get("GET", "/mcp").allow, Some("POST, DELETE"));
        assert_eq!(get("GET", "/elsewhere").status, 404);
    }

    fn request(version: &str, headers: &[(&str, &str)]) -> Request {
        Request {
            method: "POST".into(),
            target: "/mcp".into(),
            version: version.into(),
            headers: headers
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
            body: b"{}".to_vec(),
        }
    }

    #[test]
    fn repeated_missing_and_odd_headers_are_refused() {
        let echo = |_: Ask<'_>| Some("{}".to_owned());
        let ok = [("host", "127.0.0.1"), ("content-type", "application/json")];
        assert_eq!(
            respond(&request("HTTP/1.1", &ok), &echo, &Guard::open()).status,
            200
        );
        // Host is required, whatever the version.
        let no_host = [("content-type", "application/json")];
        for (version, headers, status) in [
            ("HTTP/1.1", &no_host[..], 400),
            ("HTTP/1.0", &no_host[..], 400),
            ("HTTP/1.0", &ok[..], 200),
        ] {
            let r = respond(&request(version, headers), &echo, &Guard::open());
            assert_eq!(r.status, status, "{version}");
        }
        // A POST without a Content-Type.
        let no_type = [("host", "127.0.0.1")];
        assert_eq!(
            respond(&request("HTTP/1.1", &no_type), &echo, &Guard::open()).status,
            415
        );
        // Repeated headers the checks rely on, even when each value is fine.
        for (name, value) in [
            ("host", "127.0.0.1"),
            ("origin", "http://localhost"),
            ("content-type", "application/json"),
            ("mcp-protocol-version", "2025-06-18"),
        ] {
            let mut twice = ok.to_vec();
            twice.push((name, value));
            twice.push((name, value));
            assert_eq!(
                respond(&request("HTTP/1.1", &twice), &echo, &Guard::open()).status,
                400,
                "{name}"
            );
        }
        // While reading: a second Host or Content-Length, or both framings.
        for raw in [
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nHost: evil.com\r\nContent-Length: 2\r\n\r\n{}",
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\ncontent-length: 7\r\n\r\n{}",
            "POST /mcp HTTP/1.1\r\nOrigin: http://localhost\r\nORIGIN: http://evil.com\r\nContent-Length: 2\r\n\r\n{}",
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
        ] {
            assert!(
                matches!(read_raw(raw.as_bytes()), Err(Bad::Status(400, _))),
                "{raw}"
            );
        }
    }

    #[test]
    fn a_bracketed_host_needs_a_numeric_port() {
        for bad in [
            "[::1]:garbage",
            "[::1]:",
            "[::1]x",
            "localhost:",
            "127.0.0.1:123456",
        ] {
            assert!(!is_loopback_host(bad), "{bad}");
        }
        assert!(is_loopback_host("[::1]:8765"));
        assert!(!is_loopback_origin("http://[::1]:garbage"));
    }

    #[test]
    fn a_failing_accept_backs_off_instead_of_spinning() {
        let lasting = io::Error::other("too many open files");
        let mut backoff = Backoff::default();
        let mut waits = Vec::new();
        for _ in 0..10 {
            waits.push(backoff.failed(&lasting));
        }
        assert_eq!(waits[0], Backoff::FIRST);
        assert!(waits.iter().all(|w| !w.is_zero()));
        assert!(waits.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(*waits.last().unwrap(), Backoff::MAX);
        // One client that went away costs nothing and keeps the wait.
        let aborted = io::Error::from(io::ErrorKind::ConnectionAborted);
        assert!(backoff.failed(&aborted).is_zero());
        backoff.accepted();
        assert_eq!(backoff.failed(&lasting), Backoff::FIRST);
    }

    #[test]
    fn a_connection_over_the_cap_gets_503() {
        let listener = bind(0).unwrap();
        let address = listener.local_addr().unwrap();
        let dispatch: Dispatch = Arc::new(|_| None);
        std::thread::spawn(move || serve_limited(listener, dispatch, Guard::open(), 1));
        // The first connection holds the only slot (it sends nothing).
        let _held = TcpStream::connect(address).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let mut second = TcpStream::connect(address).unwrap();
        let mut text = String::new();
        second.read_to_string(&mut text).unwrap();
        assert!(text.starts_with("HTTP/1.1 503"), "{text}");
    }
}
