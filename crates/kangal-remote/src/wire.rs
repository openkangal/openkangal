// SPDX-License-Identifier: AGPL-3.0-or-later
//! All that may cross the line. One side asks, the other answers each
//! question once. A message is a header of 16 bytes and a body: the mark
//! `OKRC`, the version of the protocol (u16), the kind (u16), the length of
//! the body (u64), all little endian. The length is looked at before memory
//! is taken; a wrong mark, version, kind or length ends the line.

use std::io::{Read, Write};

use kangal_simjob::{CodecError, Decoder, Encoder, ErrorKind, Stage};

use crate::pieces::PIECE;
use crate::{Hash, RemoteError};

const MARK: [u8; 4] = *b"OKRC";
const VERSION: u16 = 1;
const HEADER: usize = 16;
/// The largest body between friends: a piece, or the list of the pieces of
/// 2 TB, and room for the rest.
pub(crate) const MOST: usize = 4 * PIECE + (64 << 10);
/// And of somebody not known yet.
pub(crate) const LEAST: usize = 4 << 10;
/// The longest text.
const TEXT: usize = 16 << 10;
/// Lines of the log of a job.
pub(crate) const LOG: usize = 200;

/// The name of a job, made by who sends it before the first word: the same
/// one twice is the same job, whatever the line did.
pub(crate) type JobId = [u8; 16];

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ask {
    /// The first words.
    Hello {
        version: String,
        source: String,
        processor: String,
        name: String,
    },
    /// With the second part of a code.
    Pair(Vec<u8>),
    Offer {
        id: JobId,
        job: String,
        /// For the person who looks at the list there.
        label: String,
        length: u64,
        pieces: Vec<Hash>,
    },
    Piece {
        id: JobId,
        number: u32,
        bytes: Vec<u8>,
    },
    Begin(JobId),
    /// How it stands, with the lines of its log after so many.
    Look {
        id: JobId,
        after: u32,
    },
    Stop(JobId),
    Fetch {
        id: JobId,
        number: u32,
    },
    /// The answer has arrived: it need not be kept.
    Thanks(JobId),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Reply {
    Hello {
        processor: String,
        name: String,
    },
    Good,
    /// In words.
    No(String),
    /// Pieces that are not there yet.
    Want(Vec<u32>),
    State {
        state: State,
        log: Vec<String>,
    },
    Piece(Vec<u8>),
}

/// How a job stands where it is computed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum State {
    Unknown,
    /// Its input is not whole yet.
    Comes,
    Waits,
    Runs {
        stage: Option<Stage>,
        fraction: Option<f64>,
    },
    Done {
        length: u64,
        pieces: Vec<Hash>,
    },
    Failed {
        kind: ErrorKind,
        text: String,
    },
}

/// The kinds of failure as numbers; the place in the list counts.
const KINDS: [ErrorKind; 7] = [
    ErrorKind::Cancelled,
    ErrorKind::Refused,
    ErrorKind::Start,
    ErrorKind::Crashed,
    ErrorKind::OutOfMemory,
    ErrorKind::Protocol,
    ErrorKind::Files,
];

fn garbage(what: impl ToString) -> RemoteError {
    RemoteError::Garbage(format!("it said something odd: {}", what.to_string()))
}

impl From<CodecError> for RemoteError {
    fn from(e: CodecError) -> RemoteError {
        garbage(e)
    }
}

fn put_text(to: &mut Encoder, text: &str) {
    let mut end = text.len().min(TEXT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    to.str(&text[..end]);
}

/// A text no longer than what [`put_text`] writes.
fn take_text(from: &mut Decoder) -> Result<String, RemoteError> {
    match from.str()? {
        text if text.len() <= TEXT => Ok(text),
        text => Err(garbage(format!("a text of {} bytes", text.len()))),
    }
}

fn put_hashes(to: &mut Encoder, all: &[Hash]) {
    to.bytes(&all.concat());
}

fn take_hashes(from: &mut Decoder) -> Result<Vec<Hash>, RemoteError> {
    let bytes = from.bytes()?;
    if bytes.len() % 32 != 0 {
        return Err(garbage("half a hash"));
    }
    let one = |c: &[u8]| {
        let mut out = [0; 32];
        out.copy_from_slice(c);
        out
    };
    Ok(bytes.chunks_exact(32).map(one).collect())
}

fn take_id(from: &mut Decoder) -> Result<JobId, RemoteError> {
    let own = from.bytes()?.try_into();
    own.map_err(|_| garbage("no name of a job"))
}

impl Ask {
    fn encode(&self) -> (u16, Vec<u8>) {
        let mut to = Encoder::new();
        let kind = match self {
            Ask::Hello {
                version,
                source,
                processor,
                name,
            } => {
                for text in [version, source, processor, name] {
                    put_text(&mut to, text);
                }
                1
            }
            Ask::Pair(secret) => {
                to.bytes(secret);
                2
            }
            Ask::Offer {
                id,
                job,
                label,
                length,
                pieces,
            } => {
                to.bytes(id);
                put_text(&mut to, job);
                put_text(&mut to, label);
                to.u64(*length);
                put_hashes(&mut to, pieces);
                3
            }
            Ask::Piece { id, number, bytes } => {
                to.bytes(id);
                to.u32(*number);
                to.bytes(bytes);
                4
            }
            Ask::Begin(id) => {
                to.bytes(id);
                5
            }
            Ask::Look { id, after } => {
                to.bytes(id);
                to.u32(*after);
                6
            }
            Ask::Stop(id) => {
                to.bytes(id);
                7
            }
            Ask::Fetch { id, number } => {
                to.bytes(id);
                to.u32(*number);
                8
            }
            Ask::Thanks(id) => {
                to.bytes(id);
                9
            }
        };
        (kind, to.finish())
    }

    fn decode(kind: u16, body: &[u8]) -> Result<Ask, RemoteError> {
        let mut from = Decoder::new(body);
        let ask = match kind {
            1 => Ask::Hello {
                version: take_text(&mut from)?,
                source: take_text(&mut from)?,
                processor: take_text(&mut from)?,
                name: take_text(&mut from)?,
            },
            2 => Ask::Pair(from.bytes()?.to_vec()),
            3 => Ask::Offer {
                id: take_id(&mut from)?,
                job: take_text(&mut from)?,
                label: take_text(&mut from)?,
                length: from.u64()?,
                pieces: take_hashes(&mut from)?,
            },
            4 => Ask::Piece {
                id: take_id(&mut from)?,
                number: from.u32()?,
                bytes: from.bytes()?.to_vec(),
            },
            5 => Ask::Begin(take_id(&mut from)?),
            6 => Ask::Look {
                id: take_id(&mut from)?,
                after: from.u32()?,
            },
            7 => Ask::Stop(take_id(&mut from)?),
            8 => Ask::Fetch {
                id: take_id(&mut from)?,
                number: from.u32()?,
            },
            9 => Ask::Thanks(take_id(&mut from)?),
            _ => return Err(garbage(format!("question {kind}"))),
        };
        from.finish()?;
        Ok(ask)
    }

    pub fn write(&self, to: &mut dyn Write) -> Result<(), RemoteError> {
        let (kind, body) = self.encode();
        write(to, kind, &body)
    }

    /// `None`: the other side has gone. No body longer than `most`.
    pub fn read(from: &mut dyn Read, most: usize) -> Result<Option<Ask>, RemoteError> {
        let next = read(from, most)?;
        next.map(|(kind, body)| Ask::decode(kind, &body))
            .transpose()
    }
}

fn put_state(to: &mut Encoder, state: &State) {
    match state {
        State::Unknown => to.u8(0),
        State::Comes => to.u8(1),
        State::Waits => to.u8(2),
        State::Runs { stage, fraction } => {
            to.u8(3);
            to.bool(stage.is_some());
            if let Some(stage) = stage {
                put_text(to, &stage.name);
                to.u32(stage.index);
                to.u32(stage.count);
            }
            to.f64(fraction.unwrap_or(f64::NAN));
        }
        State::Done { length, pieces } => {
            to.u8(4);
            to.u64(*length);
            put_hashes(to, pieces);
        }
        State::Failed { kind, text } => {
            to.u8(5);
            let at = KINDS.iter().position(|k| k == kind).unwrap_or(1);
            to.u8(at as u8);
            put_text(to, text);
        }
    }
}

fn take_state(from: &mut Decoder) -> Result<State, RemoteError> {
    Ok(match from.u8()? {
        0 => State::Unknown,
        1 => State::Comes,
        2 => State::Waits,
        3 => {
            let stage = match from.bool()? {
                true => Some(Stage {
                    name: take_text(from)?,
                    index: from.u32()?,
                    count: from.u32()?,
                }),
                false => None,
            };
            let fraction = Some(from.f64()?).filter(|f| f.is_finite());
            State::Runs { stage, fraction }
        }
        4 => State::Done {
            length: from.u64()?,
            pieces: take_hashes(from)?,
        },
        5 => State::Failed {
            kind: *KINDS
                .get(usize::from(from.u8()?))
                .ok_or_else(|| garbage("a failure"))?,
            text: take_text(from)?,
        },
        other => return Err(garbage(format!("state {other}"))),
    })
}

impl Reply {
    fn encode(&self) -> (u16, Vec<u8>) {
        let mut to = Encoder::new();
        let kind = match self {
            Reply::Hello { processor, name } => {
                put_text(&mut to, processor);
                put_text(&mut to, name);
                101
            }
            Reply::Good => 102,
            Reply::No(why) => {
                put_text(&mut to, why);
                103
            }
            Reply::Want(all) => {
                to.u32s(all);
                104
            }
            Reply::State { state, log } => {
                put_state(&mut to, state);
                to.u32(log.len() as u32);
                for line in log {
                    put_text(&mut to, line);
                }
                105
            }
            Reply::Piece(bytes) => {
                to.bytes(bytes);
                106
            }
        };
        (kind, to.finish())
    }

    fn decode(kind: u16, body: &[u8]) -> Result<Reply, RemoteError> {
        let mut from = Decoder::new(body);
        let reply = match kind {
            101 => Reply::Hello {
                processor: take_text(&mut from)?,
                name: take_text(&mut from)?,
            },
            102 => Reply::Good,
            103 => Reply::No(take_text(&mut from)?),
            104 => Reply::Want(from.u32s()?),
            105 => {
                let state = take_state(&mut from)?;
                let count = from.u32()?;
                if count as usize > LOG {
                    return Err(garbage(format!("a log of {count} lines")));
                }
                let mut log = Vec::new();
                for _ in 0..count {
                    log.push(take_text(&mut from)?);
                }
                Reply::State { state, log }
            }
            106 => Reply::Piece(from.bytes()?.to_vec()),
            _ => return Err(garbage(format!("answer {kind}"))),
        };
        from.finish()?;
        Ok(reply)
    }

    pub fn write(&self, to: &mut dyn Write) -> Result<(), RemoteError> {
        let (kind, body) = self.encode();
        write(to, kind, &body)
    }

    pub fn read(from: &mut dyn Read) -> Result<Reply, RemoteError> {
        let gone = || RemoteError::Line("it closed the line".into());
        let (kind, body) = read(from, MOST)?.ok_or_else(gone)?;
        Reply::decode(kind, &body)
    }
}

fn write(to: &mut dyn Write, kind: u16, body: &[u8]) -> Result<(), RemoteError> {
    if body.len() > MOST {
        return Err(RemoteError::Refused("it is too much for one line".into()));
    }
    let mut frame = Vec::with_capacity(HEADER + body.len());
    frame.extend_from_slice(&MARK);
    frame.extend_from_slice(&VERSION.to_le_bytes());
    frame.extend_from_slice(&kind.to_le_bytes());
    frame.extend_from_slice(&(body.len() as u64).to_le_bytes());
    frame.extend_from_slice(body);
    let sent = to.write_all(&frame).and_then(|()| to.flush());
    sent.map_err(|e| RemoteError::Line(e.to_string()))
}

fn read(from: &mut dyn Read, most: usize) -> Result<Option<(u16, Vec<u8>)>, RemoteError> {
    let line = |e: std::io::Error| RemoteError::Line(e.to_string());
    let mut header = [0; HEADER];
    // An end before the first byte is no fault.
    let mut got = 0;
    while got == 0 {
        match from.read(&mut header) {
            Ok(0) => return Ok(None),
            Ok(n) => got = n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            // Whoever ends his program does not say goodbye.
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(line(e)),
        }
    }
    from.read_exact(&mut header[got..]).map_err(line)?;
    let version = u16::from_le_bytes([header[4], header[5]]);
    if header[..4] != MARK || version != VERSION {
        return Err(garbage("another program or version answers"));
    }
    let kind = u16::from_le_bytes([header[6], header[7]]);
    let mut length = [0; 8];
    length.copy_from_slice(&header[8..]);
    let length = usize::try_from(u64::from_le_bytes(length)).unwrap_or(usize::MAX);
    if length > most {
        return Err(garbage(format!("a message of {length} bytes")));
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body).map_err(line)?;
    Ok(Some((kind, body)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_comes_back() {
        let id = [7; 16];
        let asks = [
            Ask::Hello {
                version: "1".into(),
                source: "s".into(),
                processor: "p".into(),
                name: "Büro".into(),
            },
            Ask::Pair(vec![1, 2, 3, 4, 5]),
            Ask::Offer {
                id,
                job: "study".into(),
                label: "Static.1".into(),
                length: 9,
                pieces: vec![[1; 32], [2; 32]],
            },
            Ask::Piece {
                id,
                number: 3,
                bytes: vec![0; 100],
            },
            Ask::Begin(id),
            Ask::Look { id, after: 4 },
            Ask::Stop(id),
            Ask::Fetch { id, number: 1 },
            Ask::Thanks(id),
        ];
        let mut line = Vec::new();
        asks.iter().for_each(|a| a.write(&mut line).unwrap());
        let mut from = &line[..];
        for a in &asks {
            assert_eq!(Ask::read(&mut from, MOST).unwrap().as_ref(), Some(a));
        }
        assert_eq!(Ask::read(&mut from, MOST).unwrap(), None);

        let stage = Stage {
            name: "Mesh".into(),
            index: 1,
            count: 3,
        };
        let states = [
            State::Unknown,
            State::Comes,
            State::Waits,
            State::Runs {
                stage: Some(stage),
                fraction: Some(0.5),
            },
            State::Runs {
                stage: None,
                fraction: None,
            },
            State::Done {
                length: 5,
                pieces: vec![[3; 32]],
            },
            State::Failed {
                kind: ErrorKind::OutOfMemory,
                text: "too much".into(),
            },
        ];
        let log = vec!["a line".to_owned()];
        let of = |state| Reply::State {
            state,
            log: log.clone(),
        };
        let mut replies: Vec<Reply> = states.into_iter().map(of).collect();
        replies.extend([
            Reply::Hello {
                processor: "p".into(),
                name: "n".into(),
            },
            Reply::Good,
            Reply::No("why".into()),
            Reply::Want(vec![0, 5]),
            Reply::Piece(vec![9; 10]),
        ]);
        for r in replies {
            let mut line = Vec::new();
            r.write(&mut line).unwrap();
            assert_eq!(Reply::read(&mut &line[..]).unwrap(), r);
        }
    }

    #[test]
    fn a_length_is_looked_at_before_memory_is_taken() {
        let mut line = Vec::new();
        Ask::Pair(vec![0; LEAST]).write(&mut line).unwrap();
        assert!(Ask::read(&mut &line[..], LEAST).is_err());
        assert!(Ask::read(&mut &line[..], MOST).is_ok());
        line[8..16].fill(0xff);
        assert!(Ask::read(&mut &line[..], MOST).is_err());
        assert!(Ask::read(&mut &b"GET / HTTP/1.1\r\n\r\n"[..], MOST).is_err());
        // A long text and a long log are refused too.
        let mut to = Encoder::new();
        to.str(&"a".repeat(TEXT + 1));
        assert!(Reply::decode(103, &to.finish()).is_err());
        let mut to = Encoder::new();
        put_state(&mut to, &State::Waits);
        to.u32(LOG as u32 + 1);
        assert!(Reply::decode(105, &to.finish()).is_err());
        // Cut at any place it is a fault, never another message.
        let mut line = Vec::new();
        Ask::Begin([1; 16]).write(&mut line).unwrap();
        for end in 1..line.len() {
            assert!(Ask::read(&mut &line[..end], MOST).is_err(), "{end}");
        }
    }
}
