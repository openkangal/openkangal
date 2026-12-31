// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stdio transport over a mailbox: one thread reads, one writes, the
//! caller's thread owns the session. While a long call runs the next lines are
//! read, so a client can cancel it, and it is told how far the call is. The
//! answers come in the order of the requests, as before.

use crate::mailbox::{Call, Mailbox, Waiting};
use crate::transport;
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{self, Receiver, Sender};

/// What the writing thread gives out next.
enum Out {
    /// A line that is ready (an answer to a line that was no message).
    Line(Vec<u8>),
    /// The answer of a request, once it is there.
    Answer(Box<Waiting>),
}

/// Lines written here go to the writing thread, whole.
struct Queue {
    out: Sender<Out>,
    line: Vec<u8>,
}

impl Write for Queue {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.line.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.line.is_empty() {
            let line = std::mem::take(&mut self.line);
            let gone = |_| io::Error::from(io::ErrorKind::BrokenPipe);
            self.out.send(Out::Line(line)).map_err(gone)?;
        }
        Ok(())
    }
}

/// Reads messages from `input` until it ends and writes the answers to
/// `output`; `attend` runs on this thread and takes the calls until nobody can
/// post one any more.
pub fn serve(
    input: impl BufRead + Send + 'static,
    output: impl Write + Send + 'static,
    mailbox: Mailbox,
    inbox: Receiver<Call>,
    attend: impl FnOnce(Receiver<Call>),
) -> io::Result<()> {
    let (out, queue) = mpsc::channel();
    let reader = std::thread::Builder::new()
        .name("mcp-stdin".into())
        .spawn(move || {
            let lines = Queue {
                out: out.clone(),
                line: Vec::new(),
            };
            transport::serve_lines(input, lines, |message| {
                let waiting = mailbox.start("", message);
                let _ = out.send(Out::Answer(Box::new(waiting)));
                None
            })
        })?;
    let writer = std::thread::Builder::new()
        .name("mcp-stdout".into())
        .spawn(move || write(queue, output))?;
    attend(inbox);
    let ended = |_| io::Error::other("a transport thread failed");
    reader.join().map_err(ended)??;
    writer.join().map_err(ended)?
}

fn write(queue: Receiver<Out>, mut output: impl Write) -> io::Result<()> {
    let mut line = |text: &[u8]| {
        output.write_all(text)?;
        output.flush()
    };
    for out in queue {
        match out {
            Out::Line(text) => line(&text)?,
            Out::Answer(waiting) => {
                // The client is the host of this process: it is there.
                let mut tell = |note: Option<&str>| {
                    note.is_none_or(|n| line(format!("{n}\n").as_bytes()).is_ok())
                };
                if let Some(reply) = waiting.answer(&mut tell) {
                    line(format!("{reply}\n").as_bytes())?;
                }
            }
        }
    }
    Ok(())
}
