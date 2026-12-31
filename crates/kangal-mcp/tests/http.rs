// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Streamable HTTP transport over a real localhost socket.

use kangal_mcp::guard::Guard;
use kangal_mcp::{code, http, mailbox, Server};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

kangal_commands::install_for_tests!();

/// A server on an ephemeral port, its session owned by a thread of its own
/// (as the binary and the GUI do).
fn start() -> SocketAddr {
    start_with(Guard::open())
}

fn start_with(guard: Guard) -> SocketAddr {
    let listener = http::bind(0).unwrap();
    let address = listener.local_addr().unwrap();
    let (mailbox, inbox) = mailbox::mailbox();
    std::thread::spawn(move || {
        let mut server = Server::new();
        for call in inbox {
            server.answer(call);
        }
    });
    let dispatch: http::Dispatch =
        std::sync::Arc::new(move |a| mailbox.ask(a, Duration::from_secs(30)));
    http::spawn(listener, dispatch, guard).unwrap();
    address
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Value {
        assert_eq!(self.header("content-type"), Some("application/json"));
        serde_json::from_str(&self.body).expect("the body is JSON")
    }
}

/// Reads one response from a connection.
fn read_reply(reader: &mut impl BufRead) -> Reply {
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let status = line
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("bad status line {line:?}"));
    assert!(line.starts_with("HTTP/1.1 "));
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let (n, v) = line.split_once(':').unwrap();
        headers.push((n.trim().to_owned(), v.trim().to_owned()));
    }
    let length: usize = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .map(|(_, v)| v.parse().unwrap())
        .expect("every response has a Content-Length");
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    Reply {
        status,
        headers,
        body: String::from_utf8(body).unwrap(),
    }
}

/// A raw request on a new connection (closed after the response).
fn raw(address: SocketAddr, head: &str, body: &str) -> Reply {
    let mut stream = TcpStream::connect(address).unwrap();
    write!(
        stream,
        "{head}\r\nHost: {address}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    read_reply(&mut BufReader::new(stream))
}

/// A POST of `body` to /mcp as a conforming client sends it, with extra headers.
fn post_with(address: SocketAddr, extra: &str, body: &str) -> Reply {
    raw(
        address,
        &format!(
            "POST /mcp HTTP/1.1\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream{extra}"
        ),
        body,
    )
}

fn post(address: SocketAddr, body: &Value) -> Reply {
    post_with(
        address,
        "\r\nMCP-Protocol-Version: 2025-06-18",
        &body.to_string(),
    )
}

fn call(id: i64, name: &str, args: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}})
}

#[test]
fn initialize_list_and_call_over_http() {
    let a = start();
    let r = post_with(
        a,
        "",
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}}).to_string(),
    );
    assert_eq!(r.status, 200);
    let v = r.json();
    assert_eq!(v["id"], 1);
    assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(v["result"]["serverInfo"]["name"], "openkangal");

    // The initialized notification: accepted, no body.
    let r = post(
        a,
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    );
    assert_eq!(r.status, 202);
    assert!(r.body.is_empty());
    assert_eq!(r.header("content-type"), None);

    let r = post(
        a,
        &json!({"jsonrpc": "2.0", "id": "list", "method": "tools/list"}),
    );
    assert_eq!(r.status, 200);
    let tools = r.json()["result"]["tools"].as_array().unwrap().clone();
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(names.contains(&"run_command"));
    assert!(names.contains(&"render_shaded"));
    // Headless: no window, so no screenshot tool; calling it says why.
    assert!(!names.contains(&"screenshot"));
    let r = post(a, &call(2, "screenshot", json!({})));
    assert_eq!(r.status, 200);
    let v = r.json();
    assert_eq!(v["result"]["isError"], true);
    assert!(v["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("use render"));

    // A part, call by call, on the same server (state persists across POSTs).
    for (id, name, args) in [
        (3, "run_command", json!({"command": "sketch"})),
        (4, "click_feature", json!({"feature": "xy plane"})),
        (5, "run_command", json!({"command": "rectangle"})),
        (6, "sketch_point", json!({"x": 0, "y": 0})),
        (7, "sketch_point", json!({"x": 40, "y": 20})),
        (8, "run_command", json!({"command": "exit_sketch"})),
        (9, "run_command", json!({"command": "pad"})),
        (10, "ok", json!({})),
    ] {
        let v = post(a, &call(id, name, args)).json();
        assert_eq!(v["id"], id);
        assert_eq!(v["result"]["isError"], false, "{name}: {v}");
    }
    let v = post(a, &call(11, "get_state", json!({}))).json();
    let state: Value =
        serde_json::from_str(v["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(state.to_string().contains("Pad.1"));
}

#[test]
fn a_connection_is_kept_alive_for_several_requests() {
    let a = start();
    let stream = TcpStream::connect(a).unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    for id in 1..=3 {
        let body = json!({"jsonrpc": "2.0", "id": id, "method": "ping"}).to_string();
        write!(
            writer,
            "POST /mcp HTTP/1.1\r\nHost: localhost:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            a.port(),
            body.len()
        )
        .unwrap();
        let r = read_reply(&mut reader);
        assert_eq!(r.status, 200);
        assert_eq!(r.header("connection"), Some("keep-alive"));
        assert_eq!(r.json()["id"], id);
    }
    // A chunked body works too.
    let body = json!({"jsonrpc": "2.0", "id": 9, "method": "ping"}).to_string();
    let (x, y) = body.split_at(10);
    write!(
        writer,
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{x}\r\n{:x}\r\n{y}\r\n0\r\n\r\n",
        x.len(),
        y.len()
    )
    .unwrap();
    assert_eq!(read_reply(&mut reader).json()["id"], 9);
}

#[test]
fn wrong_paths_methods_and_headers_get_http_errors() {
    let a = start();
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string();

    assert_eq!(raw(a, "POST /other HTTP/1.1", &ping).status, 404);
    assert_eq!(raw(a, "POST / HTTP/1.1", &ping).status, 404);
    // A query string is not part of the path.
    let r = raw(
        a,
        "POST /mcp?x=1 HTTP/1.1\r\nContent-Type: application/json",
        &ping,
    );
    assert_eq!(r.status, 200);
    // Without a Content-Type a POST is refused.
    assert_eq!(raw(a, "POST /mcp HTTP/1.1", &ping).status, 415);
    for method in ["GET", "PUT", "OPTIONS"] {
        let r = raw(a, &format!("{method} /mcp HTTP/1.1"), "");
        assert_eq!(r.status, 405, "{method}");
        assert_eq!(r.header("allow"), Some("POST, DELETE"));
    }
    let r = post_with(a, "\r\nMCP-Protocol-Version: 1999-01-01", &ping);
    assert_eq!(r.status, 400);
    for version in kangal_mcp::PROTOCOL_VERSIONS {
        let r = post_with(a, &format!("\r\nMCP-Protocol-Version: {version}"), &ping);
        assert_eq!(r.status, 200);
    }
    let r = raw(a, "POST /mcp HTTP/1.1\r\nContent-Type: text/plain", &ping);
    assert_eq!(r.status, 415);
    let r = raw(a, "POST /mcp HTTP/1.1\r\nAccept: text/event-stream", &ping);
    assert_eq!(r.status, 406);
    // No length: refused.
    let mut stream = TcpStream::connect(a).unwrap();
    write!(stream, "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
    assert_eq!(read_reply(&mut BufReader::new(stream)).status, 411);
    // Too large: refused before the body is read.
    let mut stream = TcpStream::connect(a).unwrap();
    write!(
        stream,
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n",
        http::MAX_BODY + 1
    )
    .unwrap();
    assert_eq!(read_reply(&mut BufReader::new(stream)).status, 413);
    // Not HTTP at all.
    let mut stream = TcpStream::connect(a).unwrap();
    write!(stream, "hello\r\n\r\n").unwrap();
    assert_eq!(read_reply(&mut BufReader::new(stream)).status, 400);
}

#[test]
fn foreign_origins_and_hosts_are_refused() {
    let a = start();
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string();
    for origin in [
        "http://evil.example",
        "null",
        "http://localhost.evil.example",
    ] {
        let r = post_with(a, &format!("\r\nOrigin: {origin}"), &ping);
        assert_eq!(r.status, 403, "{origin}");
    }
    for origin in [
        "http://localhost:5173",
        "http://127.0.0.1",
        "https://[::1]:8443",
    ] {
        let r = post_with(a, &format!("\r\nOrigin: {origin}"), &ping);
        assert_eq!(r.status, 200, "{origin}");
    }
    // DNS rebinding: a foreign Host name pointing at 127.0.0.1.
    let mut stream = TcpStream::connect(a).unwrap();
    write!(
        stream,
        "POST /mcp HTTP/1.1\r\nHost: evil.example:{}\r\nContent-Length: {}\r\n\r\n{ping}",
        a.port(),
        ping.len()
    )
    .unwrap();
    assert_eq!(read_reply(&mut BufReader::new(stream)).status, 403);
}

#[test]
fn malformed_bodies_get_a_json_rpc_parse_error_with_400() {
    let a = start();
    // Not JSON: the input cannot be attributed to a request, so the HTTP status
    // is 400 and the body the JSON-RPC parse error (id null).
    let r = post_with(a, "", "{this is not json");
    assert_eq!(r.status, 400);
    let v = r.json();
    assert_eq!(v["error"]["code"], code::PARSE_ERROR);
    assert!(v["id"].is_null());
    // Not a JSON-RPC object: invalid request, also 400.
    let r = post_with(a, "", "42");
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"]["code"], code::INVALID_REQUEST);
    // An error for a request that has an id is a normal JSON-RPC answer: 200.
    let r = post(a, &json!({"jsonrpc": "2.0", "id": 5, "method": "no/such"}));
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["error"]["code"], code::METHOD_NOT_FOUND);
    // A client's response to us: accepted, nothing to answer.
    let r = post(a, &json!({"jsonrpc": "2.0", "id": 5, "result": {}}));
    assert_eq!(r.status, 202);
}

#[test]
fn the_binary_serves_http_on_the_port_it_prints() {
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_openkangal-mcp"))
        .args(["--http", "0"])
        .env(
            "OPENKANGAL_RECOVERY_DIR",
            std::env::temp_dir().join(format!("openkangal-mcp-http-test-{}", std::process::id())),
        )
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("the binary starts");
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let url = line.trim();
    let address: SocketAddr = url
        .strip_prefix("http://")
        .and_then(|r| r.strip_suffix("/mcp"))
        .unwrap_or_else(|| panic!("unexpected URL line {url:?}"))
        .parse()
        .unwrap();
    assert!(address.ip().is_loopback());
    let r = post(
        address,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}}),
    );
    assert_eq!(r.json()["result"]["serverInfo"]["name"], "openkangal");
    let _ = child.kill();
    let _ = child.wait();
}

/// AGPL-3.0 section 13: `GET /source` answers with the repository URL.
#[test]
fn the_source_url_is_served_at_source() {
    let a = start();
    let r = raw(a, "GET /source HTTP/1.1", "");
    assert_eq!(r.status, 200);
    assert!(r.body.contains(kangal_mcp::SOURCE_URL), "{}", r.body);
    // Any other method is refused, naming the one it takes.
    let r = raw(a, "POST /source HTTP/1.1", "");
    assert_eq!(r.status, 405);
    assert_eq!(r.header("allow"), Some("GET"));
}

/// A second Host (a DNS-rebinding name after a loopback one) and a request
/// without Host are refused, and the server keeps serving.
#[test]
fn repeated_and_missing_hosts_are_refused() {
    let a = start();
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string();
    for head in [
        format!("POST /mcp HTTP/1.1\r\nHost: {a}\r\nHost: evil.example\r\nContent-Type: application/json"),
        "POST /mcp HTTP/1.1\r\nContent-Type: application/json".to_owned(),
    ] {
        let mut stream = TcpStream::connect(a).unwrap();
        write!(
            stream,
            "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ping}",
            ping.len()
        )
        .unwrap();
        assert_eq!(read_reply(&mut BufReader::new(stream)).status, 400, "{head}");
    }
    let r = post(a, &json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}));
    assert_eq!(r.status, 200);
}

/// A chunk size that overflows the body counter is an answer, not a panic, and
/// the server keeps serving afterwards.
#[test]
fn an_overflowing_chunk_size_is_refused_and_the_server_lives() {
    let a = start();
    let mut stream = TcpStream::connect(a).unwrap();
    write!(
        stream,
        "POST /mcp HTTP/1.1\r\nHost: {a}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n1\r\nA\r\nffffffffffffffff\r\n"
    )
    .unwrap();
    let r = read_reply(&mut BufReader::new(stream));
    assert_eq!(r.status, 413);
    let r = post(a, &json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}));
    assert_eq!(r.status, 200);
}

/// A session is given with `initialize`, known until it is deleted, and not
/// needed.
#[test]
fn a_client_gets_a_session_and_ends_it() {
    let a = start();
    let r = post(
        a,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
    );
    let id = r.header("mcp-session-id").expect("a session").to_owned();
    let ping = json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}).to_string();
    let with = |id: &str| post_with(a, &format!("\r\nMcp-Session-Id: {id}"), &ping).status;
    assert_eq!(with(&id), 200);
    assert_eq!(with("another"), 404);
    assert_eq!(post_with(a, "", &ping).status, 200);
    let delete = format!("DELETE /mcp HTTP/1.1\r\nMcp-Session-Id: {id}");
    assert_eq!(raw(a, &delete, "").status, 204);
    assert_eq!(with(&id), 404);
}

/// `initialize` that asks for progress gets its session like any other.
#[test]
fn a_session_is_given_whatever_the_client_accepts() {
    let a = start();
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"_meta": {"progressToken": 1}}});
    // `post` takes a stream of events too.
    let r = post(a, &body);
    assert_eq!(r.status, 200);
    assert!(r.header("mcp-session-id").is_some());
    assert!(r.json()["result"].is_object());
}

/// What a call does is recorded under the name of its own client, also when
/// another one initialized since.
#[test]
fn a_call_is_the_work_of_the_client_it_is_from() {
    let listener = http::bind(0).unwrap();
    let a = listener.local_addr().unwrap();
    let (mailbox, inbox) = mailbox::mailbox();
    let (worked, names) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut server = Server::new();
        for call in inbox {
            let ping = call.message.contains("ping");
            server.answer(call);
            if ping {
                worked.send(server.handler.client_name.clone()).unwrap();
            }
        }
    });
    let dispatch: http::Dispatch =
        std::sync::Arc::new(move |a| mailbox.ask(a, Duration::from_secs(30)));
    http::spawn(listener, dispatch, Guard::open()).unwrap();
    let begin = |name: &str| {
        let r = post(
            a,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"clientInfo": {"name": name}}}),
        );
        let id = r.header("mcp-session-id").expect("a session");
        format!("\r\nMcp-Session-Id: {id}")
    };
    let (first, second) = (begin("first"), begin("second"));
    let ping = json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}).to_string();
    for (session, name) in [(first.as_str(), "first"), (&second, "second"), ("", "mcp")] {
        assert_eq!(post_with(a, session, &ping).status, 200);
        let worked = names.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!(worked.as_deref(), Some(name));
    }
}

#[test]
fn a_token_keeps_others_out() {
    let a = start_with(Guard::new(Some("key".into()), None));
    let ping = json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}).to_string();
    let r = post_with(a, "", &ping);
    assert_eq!(r.status, 401);
    assert_eq!(r.header("www-authenticate"), Some("Bearer"));
    let r = post_with(a, "\r\nAuthorization: Bearer key", &ping);
    assert_eq!(r.status, 200);
}

/// A call with a progress token is answered as a stream of events that ends
/// with the answer.
#[test]
fn a_call_that_asks_for_progress_is_answered_as_a_stream() {
    let a = start();
    let body = json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {
        "name": "get_state", "arguments": {}, "_meta": {"progressToken": "p"}}})
    .to_string();
    let mut stream = TcpStream::connect(a).unwrap();
    write!(
        stream,
        "POST /mcp HTTP/1.1\r\nHost: {a}\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut text = String::new();
    std::io::Read::read_to_string(&mut stream, &mut text).unwrap();
    assert!(text.contains("Content-Type: text/event-stream"), "{text}");
    let last = text.lines().rfind(|l| l.starts_with("data: ")).unwrap();
    let reply: Value = serde_json::from_str(&last["data: ".len()..]).unwrap();
    assert_eq!(reply["id"], 5);
    assert_eq!(reply["result"]["isError"], false);
}
