// SPDX-License-Identifier: AGPL-3.0-or-later
//! The real way over HTTP, against a small server on this computer: a debug
//! build may ask one, a release only what is encrypted.
#![cfg(all(not(target_arch = "wasm32"), debug_assertions))]

use kangal_core::site::{About, Answer, Body, Link, Method, Request, SignIn, Step};
use kangal_net::{Http, Patience};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

/// What the server was asked: the heads as one text, and the body.
type Asked = (String, Vec<u8>);

fn read(stream: &TcpStream) -> Asked {
    let mut reader = BufReader::new(stream);
    let (mut heads, mut length) = (String::new(), 0);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        let low = line.to_ascii_lowercase();
        if let Some(n) = low.strip_prefix("content-length:") {
            length = n.trim().parse().unwrap();
        }
        heads.push_str(&line);
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    (heads, body)
}

/// A server that gives every request `answer`, after `pause`. Its address,
/// and what it is asked.
fn server(answer: &'static str, pause: Duration) -> (String, Receiver<Asked>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (tell, asked) = channel();
    spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            if tell.send(read(&stream)).is_err() {
                return;
            }
            sleep(pause);
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    (address, asked)
}

fn get(url: String) -> Request {
    Request {
        about: About::Report,
        method: Method::Get,
        url,
        agent: "OpenKangal/0.0.0".into(),
        etag: None,
        body: None,
        sign_in: None,
    }
}

fn quick() -> Http {
    let short = Duration::from_millis(400);
    Http::new(Patience {
        connect: short,
        answer: short,
        all: short * 4,
    })
}

/// The one reply to `request`; `start` itself must not wait for it.
fn ask(link: &mut Http, request: Request) -> Option<Answer> {
    let begun = Instant::now();
    link.start(request);
    assert!(begun.elapsed() < Duration::from_millis(200), "it waited");
    while begun.elapsed() < Duration::from_secs(20) {
        if let Some(reply) = link.poll() {
            assert_eq!(reply.about, About::Report);
            assert_eq!(link.poll(), None);
            return reply.answer;
        }
        sleep(Duration::from_millis(5));
    }
    panic!("no reply");
}

#[test]
fn a_report_arrives_as_it_was_given() {
    let answer = "HTTP/1.1 201 Created\r\nContent-Length: 11\r\nETag: \"a\"\r\n\r\n{\"id\": \"1\"}";
    let (address, asked) = server(answer, Duration::ZERO);
    let bytes: Vec<u8> = (0..300_000u32).map(|i| i as u8).collect();
    let request = Request {
        method: Method::Post,
        body: Some(Body {
            media: "multipart/form-data; boundary=x".into(),
            bytes: bytes.clone(),
        }),
        sign_in: Some(SignIn("okp_secret".into())),
        etag: Some("\"b\"".into()),
        ..get(format!("{address}/api/v1/reports"))
    };
    let got = ask(&mut Http::default(), request).unwrap();
    assert_eq!((got.status, got.retry_after), (201, None));
    assert_eq!(got.etag.as_deref(), Some("\"a\""));
    assert_eq!(got.body, b"{\"id\": \"1\"}");
    let (heads, body) = asked.recv().unwrap();
    assert_eq!(body, bytes);
    assert!(heads.starts_with("POST /api/v1/reports HTTP/1.1\r\n"));
    let heads = heads.to_ascii_lowercase();
    for head in [
        "user-agent: openkangal/0.0.0\r\n",
        "accept: application/json\r\n",
        "content-type: multipart/form-data; boundary=x\r\n",
        "authorization: bearer okp_secret\r\n",
        "if-none-match: \"b\"\r\n",
    ] {
        assert!(heads.contains(head), "{head} in {heads}");
    }
}

#[test]
fn nothing_tells_who_asks() {
    let answer = "HTTP/1.1 304 Not Modified\r\nSet-Cookie: a=b\r\n\r\n";
    let (address, asked) = server(answer, Duration::ZERO);
    let mut link = Http::default();
    for _ in 0..2 {
        let got = ask(&mut link, get(address.clone())).unwrap();
        assert_eq!(got.status, 304);
        let heads = asked.recv().unwrap().0.to_ascii_lowercase();
        for no in ["cookie", "authorization", "referer", "accept-language"] {
            assert!(!heads.contains(no), "{heads}");
        }
    }
}

#[test]
fn refusals_come_with_their_text_and_the_time_to_wait() {
    let all = [
        "HTTP/1.1 401 Unauthorized\r\nContent-Length: 2\r\n\r\n{}",
        "HTTP/1.1 413 Content Too Large\r\nContent-Length: 2\r\n\r\n{}",
        "HTTP/1.1 422 Unprocessable Content\r\nContent-Length: 2\r\n\r\n{}",
        "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 90\r\nContent-Length: 2\r\n\r\n{}",
        "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 2\r\n\r\n{}",
    ];
    for (answer, status) in all.into_iter().zip([401, 413, 422, 429, 503]) {
        let (address, _asked) = server(answer, Duration::ZERO);
        let got = ask(&mut Http::default(), get(address)).unwrap();
        assert_eq!((got.status, got.body.as_slice()), (status, &b"{}"[..]));
        assert_eq!(got.retry_after, (status == 429).then_some(90));
    }
}

#[test]
fn a_redirect_is_not_followed() {
    let (elsewhere, asked_there) = server("HTTP/1.1 200 OK\r\n\r\n", Duration::ZERO);
    let there =
        format!("HTTP/1.1 307 Moved\r\nLocation: {elsewhere}/\r\nContent-Length: 0\r\n\r\n");
    let (address, _asked) = server(there.leak(), Duration::ZERO);
    for method in [Method::Get, Method::Post, Method::Delete] {
        let body = (method == Method::Post).then(|| Body {
            media: "application/json".into(),
            bytes: b"{}".to_vec(),
        });
        let request = Request {
            method,
            body,
            sign_in: Some(SignIn("okp_secret".into())),
            ..get(address.clone())
        };
        let got = ask(&mut Http::default(), request).unwrap();
        assert_eq!(got.status, 307);
    }
    assert!(
        asked_there.try_recv().is_err(),
        "the other server was asked"
    );
}

#[test]
fn without_an_answer_the_link_gives_up() {
    let answer = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
    let (slow, _asked) = server(answer, Duration::from_secs(8));
    let begun = Instant::now();
    assert_eq!(ask(&mut quick(), get(slow)), None);
    assert!(begun.elapsed() < Duration::from_secs(6));
    // Nobody listens where a listener has just gone.
    let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
    let nobody = format!("http://{}", gone.unwrap());
    assert_eq!(ask(&mut Http::default(), get(nobody)), None);
    // An answer that breaks off is none.
    let (broken, _asked) = server(
        "HTTP/1.1 200 OK\r\nContent-Length: 99\r\n\r\n{",
        Duration::ZERO,
    );
    assert_eq!(ask(&mut quick(), get(broken)), None);
}

/// A page somebody puts in front of the site, or an answer that is none.
#[test]
fn what_is_not_of_the_site_is_no_answer_to_any_question() {
    let odd = [
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 6\r\n\r\n<html>",
        "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 403 Forbidden\r\nContent-Type: text/html\r\nContent-Length: 6\r\n\r\n<html>",
        "HTTP/1.1 503 Unavailable\r\nContent-Type: text/html\r\nContent-Length: 6\r\n\r\n<html>",
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 10\r\n\r\n{\"ok\": 12}",
    ];
    let steps = [
        Step::Code,
        Step::Token,
        Step::Me,
        Step::SignOut,
        Step::List,
        Step::One,
        Step::Answer,
        Step::Claim,
    ];
    let steps = steps.map(|step| About::Account(step, 1));
    for text in odd {
        let (address, _asked) = server(text, Duration::ZERO);
        let got = ask(&mut Http::default(), get(address)).unwrap();
        for about in [About::Notices, About::Report].into_iter().chain(steps) {
            assert_eq!(got.clone().of_site(about), None, "{about:?}: {text}");
        }
    }
    // The site itself is heard.
    let own = "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\n\
               Content-Length: 31\r\n\r\n{\"latest\": null, \"notices\": []}";
    let (address, _asked) = server(own, Duration::ZERO);
    let got = ask(&mut Http::default(), get(address)).unwrap();
    assert!(got.of_site(About::Notices).is_some());
}

/// Whatever the link is handed, it asks nobody in the clear.
#[test]
fn an_address_that_is_not_encrypted_is_not_asked() {
    for url in [
        "http://example.org/",
        "ftp://example.org/",
        "http://localhost:/",
        "",
    ] {
        assert_eq!(ask(&mut quick(), get(url.into())), None, "{url}");
    }
}

/// So many are on their way at once; the others are told so and nothing waits.
#[test]
fn too_much_at_a_time_is_refused() {
    let answer = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
    let (slow, _asked) = server(answer, Duration::from_secs(2));
    let mut link = quick();
    for _ in 0..9 {
        link.start(get(slow.clone()));
    }
    let begun = Instant::now();
    let refused = loop {
        if let Some(reply) = link.poll() {
            break reply;
        }
        assert!(
            begun.elapsed() < Duration::from_millis(300),
            "none is refused"
        );
        sleep(Duration::from_millis(5));
    };
    assert_eq!(refused.answer, None);
}
