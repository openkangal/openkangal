// SPDX-License-Identifier: AGPL-3.0-or-later
//! The messages between the program and a worker and their framing.
//!
//! A message is a header of 16 bytes and a body: the mark `OXJB`, the
//! version of the protocol (u16), the kind of the message (u16), the length
//! of the body (u64), all little endian. A wrong mark, version, kind or
//! length ends the conversation; nothing is guessed.
//! See `docs/design/simulation-jobs.md`.

use std::fmt;
use std::io::{self, Read, Write};

use crate::snapshot::{shorten, Note, Stage};
use crate::{CodecError, Decoder, Encoder};

const MARK: [u8; 4] = *b"OXJB";
const VERSION: u16 = 1;
const HEADER: usize = 16;

/// Inputs and outputs up to this size travel inside a message.
pub const INLINE_BYTES: usize = 4 << 20;
/// The largest body: an inline payload and room for the rest.
const BODY_BYTES: usize = INLINE_BYTES + (64 << 10);
/// The longest text of a failure.
const TEXT_BYTES: usize = 16 << 10;

/// The build of the program, which both sides must share: the encoding of a
/// job may differ in another one.
pub const BUILD: &str = env!("CARGO_PKG_VERSION");

/// An input or output on its way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Payload {
    Inline(Vec<u8>),
    /// In the job's folder; its length.
    File(u64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    // From the program.
    /// Run the job of this name.
    Start {
        job: String,
        input: Payload,
    },
    Cancel,

    // From the worker.
    /// The first message: the build of the worker.
    Hello(String),
    Note(Note),
    Done(Payload),
    /// The job stopped as it was asked to.
    Stopped,
    /// The job gave the reason why it has no output.
    Refused(String),
    /// The job panicked.
    Panicked(String),
    /// The worker does not know the job or cannot read its input.
    Unfit(String),
    /// A temporary file failed on the worker's side.
    Files(String),
}

/// Why no message could be read.
#[derive(Debug)]
pub enum ReadError {
    /// The stream ended inside a message.
    Cut,
    /// What came is no message.
    Garbage(String),
    Io(io::Error),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Cut => write!(f, "the message ends early"),
            ReadError::Garbage(what) => write!(f, "{what}"),
            ReadError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<CodecError> for ReadError {
    fn from(e: CodecError) -> ReadError {
        ReadError::Garbage(e.to_string())
    }
}

impl Payload {
    fn encode(&self, to: &mut Encoder) {
        match self {
            Payload::Inline(bytes) => {
                to.bool(false);
                to.bytes(bytes);
            }
            Payload::File(length) => {
                to.bool(true);
                to.u64(*length);
            }
        }
    }

    fn decode(from: &mut Decoder<'_>) -> Result<Payload, CodecError> {
        Ok(if from.bool()? {
            Payload::File(from.u64()?)
        } else {
            Payload::Inline(from.bytes()?.to_vec())
        })
    }
}

impl Message {
    fn encode(&self) -> (u16, Vec<u8>) {
        let mut to = Encoder::new();
        let text = |to: &mut Encoder, t: &str| to.str(shorten(t, TEXT_BYTES));
        let kind = match self {
            Message::Start { job, input } => {
                text(&mut to, job);
                input.encode(&mut to);
                1
            }
            Message::Cancel => 2,
            Message::Hello(build) => {
                text(&mut to, build);
                16
            }
            Message::Note(Note::Stage(stage)) => {
                text(&mut to, &stage.name);
                to.u32(stage.index);
                to.u32(stage.count);
                17
            }
            Message::Note(Note::Fraction(f)) => {
                to.f64(*f);
                18
            }
            Message::Note(Note::Log(line)) => {
                text(&mut to, line);
                19
            }
            Message::Done(output) => {
                output.encode(&mut to);
                20
            }
            Message::Stopped => 21,
            Message::Refused(why) => {
                text(&mut to, why);
                22
            }
            Message::Panicked(why) => {
                text(&mut to, why);
                23
            }
            Message::Unfit(why) => {
                text(&mut to, why);
                24
            }
            Message::Files(why) => {
                text(&mut to, why);
                25
            }
        };
        (kind, to.finish())
    }

    fn decode(kind: u16, body: &[u8]) -> Result<Message, ReadError> {
        let mut from = Decoder::new(body);
        let message = match kind {
            1 => Message::Start {
                job: from.str()?,
                input: Payload::decode(&mut from)?,
            },
            2 => Message::Cancel,
            16 => Message::Hello(from.str()?),
            17 => Message::Note(Note::Stage(Stage {
                name: from.str()?,
                index: from.u32()?,
                count: from.u32()?,
            })),
            18 => Message::Note(Note::Fraction(from.f64()?)),
            19 => Message::Note(Note::Log(from.str()?)),
            20 => Message::Done(Payload::decode(&mut from)?),
            21 => Message::Stopped,
            22 => Message::Refused(from.str()?),
            23 => Message::Panicked(from.str()?),
            24 => Message::Unfit(from.str()?),
            25 => Message::Files(from.str()?),
            _ => return Err(ReadError::Garbage(format!("unknown message {kind}"))),
        };
        from.finish()?;
        Ok(message)
    }

    /// Writes the message in one piece and flushes.
    pub fn write(&self, to: &mut dyn Write) -> io::Result<()> {
        let (kind, body) = self.encode();
        if body.len() > BODY_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("a message of {} bytes", body.len()),
            ));
        }
        let mut frame = Vec::with_capacity(HEADER + body.len());
        frame.extend_from_slice(&MARK);
        frame.extend_from_slice(&VERSION.to_le_bytes());
        frame.extend_from_slice(&kind.to_le_bytes());
        frame.extend_from_slice(&(body.len() as u64).to_le_bytes());
        frame.extend_from_slice(&body);
        to.write_all(&frame)?;
        to.flush()
    }

    /// Reads the next message; none when the stream ended before it.
    pub fn read(from: &mut dyn Read) -> Result<Option<Message>, ReadError> {
        let mut header = [0; HEADER];
        let got = fill(from, &mut header)?;
        if got == 0 {
            return Ok(None);
        }
        // Text that does not even fill a header is foreign, not cut.
        let known = got.min(MARK.len());
        if header[..known] != MARK[..known] {
            return Err(ReadError::Garbage(format!(
                "no message but \"{}\"",
                String::from_utf8_lossy(&header[..got]).escape_debug()
            )));
        }
        if got < HEADER {
            return Err(ReadError::Cut);
        }
        let mut fields = Decoder::new(&header[MARK.len()..]);
        let versions = fields.u32()?;
        let (version, kind) = (versions as u16, (versions >> 16) as u16);
        let length = fields.u64()?;
        if version != VERSION {
            return Err(ReadError::Garbage(format!(
                "version {version} of the protocol, not {VERSION}"
            )));
        }
        let length = usize::try_from(length)
            .ok()
            .filter(|l| *l <= BODY_BYTES)
            .ok_or_else(|| ReadError::Garbage(format!("a message of {length} bytes")))?;
        let mut body = vec![0; length];
        if fill(from, &mut body)? < length {
            return Err(ReadError::Cut);
        }
        Message::decode(kind, &body).map(Some)
    }
}

/// Reads until `into` is full or the stream ends; how much came.
fn fill(from: &mut dyn Read, into: &mut [u8]) -> Result<usize, ReadError> {
    let mut got = 0;
    while got < into.len() {
        match from.read(&mut into[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(ReadError::Io(e)),
        }
    }
    Ok(got)
}

#[cfg(test)]
#[path = "message_tests.rs"]
mod tests;
