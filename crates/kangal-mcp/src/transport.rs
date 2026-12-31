// SPDX-License-Identifier: AGPL-3.0-or-later
//! The MCP stdio transport: one JSON-RPC message per line in, one per line out.
//!
//! Kept apart from message handling so that other hosts (a GUI thread, a
//! socket) can feed the same handler their own way.

use std::io::{self, BufRead, Read, Write};

/// The longest message line accepted, the same limit as an HTTP request
/// body ([`crate::http::MAX_BODY`]; documents travel as text).
pub const MAX_LINE: usize = 32 << 20;

/// Reads newline-delimited messages from `input` until it ends, hands each to
/// `handle`, and writes every response as one line to `output` (flushed at
/// once). Lines that are not UTF-8 are handed over lossily, so they get a
/// parse error instead of ending the session.
///
/// A line longer than [`MAX_LINE`] is never held in memory: the rest of it
/// is skipped up to its newline and answered with a JSON-RPC error
/// (`id: null`), and the session goes on.
pub fn serve_lines(
    input: impl BufRead,
    output: impl Write,
    handle: impl FnMut(&str) -> Option<String>,
) -> io::Result<()> {
    serve_lines_limited(input, output, handle, MAX_LINE)
}

/// [`serve_lines`] with an explicit line limit.
pub fn serve_lines_limited(
    mut input: impl BufRead,
    mut output: impl Write,
    mut handle: impl FnMut(&str) -> Option<String>,
    max: usize,
) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        // Room for the message and its CR LF.
        let room = max.saturating_add(2);
        let n = (&mut input)
            .take(room as u64)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            return Ok(());
        }
        let cut = n == room && !line.ends_with(b"\n");
        let body = line.strip_suffix(b"\n").unwrap_or(&line);
        let body = body.strip_suffix(b"\r").unwrap_or(body);
        let reply = if cut || body.len() > max {
            if cut {
                skip_line(&mut input)?;
            }
            Some(too_long(max))
        } else {
            let text = String::from_utf8_lossy(body);
            let message = text.trim();
            if message.is_empty() {
                continue;
            }
            handle(message)
        };
        if let Some(reply) = reply {
            // serde_json never puts a raw newline inside a message.
            output.write_all(reply.as_bytes())?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}

/// Skips input up to and including the next newline (or the end) without
/// keeping it.
fn skip_line(input: &mut impl BufRead) -> io::Result<()> {
    loop {
        let buf = input.fill_buf()?;
        if buf.is_empty() {
            return Ok(());
        }
        match buf.iter().position(|&b| b == b'\n') {
            Some(i) => {
                input.consume(i + 1);
                return Ok(());
            }
            None => {
                let n = buf.len();
                input.consume(n);
            }
        }
    }
}

/// The answer to a line over the limit.
fn too_long(max: usize) -> String {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": null,
        "error": {
            "code": crate::code::INVALID_REQUEST,
            "message": format!("the message is longer than {max} bytes"),
        }
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    #[test]
    fn one_reply_line_per_answered_message() {
        let input = b"{\"a\":1}\n\n  \r\nnotify\n{\"b\":2}\r\n" as &[u8];
        let mut out = Vec::new();
        serve_lines(input, &mut out, |m| {
            (m != "notify").then(|| format!("reply to {m}"))
        })
        .unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "reply to {\"a\":1}\nreply to {\"b\":2}\n"
        );
    }

    /// A line over the limit is skipped and answered with an error; the
    /// message after it is still served. Before, the whole line was read
    /// into memory, however long.
    #[test]
    fn an_overlong_line_is_refused_without_keeping_it() {
        let long = "x".repeat(100);
        let input = format!("{{\"a\":1}}\n{long}\n{{\"b\":2}}\n{long}");
        let mut out = Vec::new();
        let mut seen = Vec::new();
        serve_lines_limited(
            BufReader::with_capacity(8, input.as_bytes()),
            &mut out,
            |m| {
                seen.push(m.len());
                Some(format!("reply to {m}"))
            },
            16,
        )
        .unwrap();
        assert!(seen.iter().all(|&n| n <= 16), "{seen:?}");
        let out = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 4, "{out}");
        assert_eq!(lines[0], "reply to {\"a\":1}");
        assert_eq!(lines[2], "reply to {\"b\":2}");
        for refused in [lines[1], lines[3]] {
            let v: serde_json::Value = serde_json::from_str(refused).unwrap();
            assert!(v["id"].is_null());
            assert_eq!(v["error"]["code"], crate::code::INVALID_REQUEST);
        }
        // A line exactly at the limit (with CR LF) is served.
        let mut out = Vec::new();
        let exact = "y".repeat(16);
        serve_lines_limited(
            format!("{exact}\r\n").as_bytes(),
            &mut out,
            |m| Some(m.len().to_string()),
            16,
        )
        .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "16\n");
    }
}
