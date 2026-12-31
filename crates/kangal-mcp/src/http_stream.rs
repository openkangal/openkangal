// SPDX-License-Identifier: AGPL-3.0-or-later
//! The answer to one request as a stream of events: the progress of a call
//! that takes long, then its answer (docs/design/mcp.md §3.1). Only for a
//! request that asked for progress and takes `text/event-stream`; every other
//! one is answered with a single JSON body.

use crate::http::{Ask, Request};
use serde_json::Value;
use std::io::{self, Write};

/// Does `request` ask to be told how far it is? Not `initialize`, whose
/// answer brings the session in its head.
pub fn wanted(request: &Request, message: &str) -> bool {
    let takes = request
        .header("accept")
        .is_some_and(|a| a.to_ascii_lowercase().contains("text/event-stream"));
    // Most calls have no token: they are not parsed for it.
    takes
        && message.contains("progressToken")
        && serde_json::from_str::<Value>(message).is_ok_and(|m| {
            let token = &m["params"]["_meta"]["progressToken"];
            let long = m.get("id").is_some() && m["method"] != "initialize";
            long && (token.is_string() || token.is_number())
        })
}

fn event(writer: &mut impl Write, message: &str) -> io::Result<()> {
    // JSON text has no line break of its own.
    write!(writer, "event: message\ndata: {message}\n\n")?;
    writer.flush()
}

/// A line the client passes over: it only shows whether the client is there.
fn beat(writer: &mut impl Write) -> io::Result<()> {
    writer.write_all(b":\n\n")?;
    writer.flush()
}

/// Answers `message` as a stream and ends it with the connection.
pub fn answer(
    writer: &mut impl Write,
    (client, name): (&str, &str),
    message: &str,
    dispatch: &dyn Fn(Ask<'_>) -> Option<String>,
) -> io::Result<()> {
    writer.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\
          Connection: close\r\n\r\n",
    )?;
    writer.flush()?;
    let mut gone = None;
    // A client that went away is told nothing more; its call goes on.
    let mut tell = |note: Option<&str>| {
        let told = match note {
            Some(note) => event(writer, note),
            None => beat(writer),
        };
        gone = told.err();
        gone.is_none()
    };
    let reply = dispatch(Ask {
        message,
        client,
        name,
        tell: Some(&mut tell),
    });
    if let Some(e) = gone {
        return Err(e);
    }
    match reply {
        Some(reply) => event(writer, &reply),
        None => Ok(()),
    }
}
