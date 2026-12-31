// SPDX-License-Identifier: AGPL-3.0-or-later
//! A friend that computes for us. A line that breaks is made again, and the
//! job goes on where it stood: it is known by a name made here before the
//! first word, so it is never begun twice.

use std::time::{Duration, Instant};

use kangal_simjob::{Elsewhere, ErrorKind, Seen, Stage};

use crate::build::{processor, source};
use crate::code::Code;
use crate::friends::one_line;
use crate::host::PORT;
use crate::line::{go, Expect, Line};
use crate::pairing::{Step, Way as Pairs};
use crate::pieces::{count, hashes, piece, Coming};
use crate::wire::{Ask, JobId, Reply, State, LOG};
use crate::{chance, Friend, Hash, Home, RemoteError};

/// Between two questions how it stands.
const LOOK: Duration = Duration::from_secs(1);
/// How often a wait looks whether to stop.
const TICK: Duration = Duration::from_millis(100);
/// Before a broken line is made again: twice as long each time.
const FIRST_WAIT: Duration = Duration::from_secs(5);
const LONGEST_WAIT: Duration = Duration::from_secs(300);
/// So often a computer that never answered is tried.
const TRIES: u32 = 3;
/// So often a piece is asked for that arrives damaged.
const AGAIN: u32 = 5;
/// Signs of a refusal that are shown.
const WHY: usize = 300;

fn hello(name: &str) -> Ask {
    Ask::Hello {
        version: env!("CARGO_PKG_VERSION").into(),
        source: source().into(),
        processor: processor(),
        name: name.into(),
    }
}

fn odd() -> RemoteError {
    RemoteError::Garbage("it answered something else than was asked".into())
}

impl Line {
    fn ask(&mut self, ask: &Ask) -> Result<Reply, RemoteError> {
        ask.write(&mut self.stream)?;
        match Reply::read(&mut self.stream)? {
            Reply::No(why) => Err(RemoteError::Refused(one_line(&why, WHY))),
            reply => Ok(reply),
        }
    }

    /// The first words; what processor it has, and how it calls itself.
    fn greet(&mut self, name: &str) -> Result<(String, String), RemoteError> {
        match self.ask(&hello(name))? {
            Reply::Hello { processor, name } => Ok((processor, name)),
            _ => Err(odd()),
        }
    }

    fn good(&mut self, ask: &Ask) -> Result<(), RemoteError> {
        match self.ask(ask)? {
            Reply::Good => Ok(()),
            _ => Err(odd()),
        }
    }
}

/// Makes the computer at `address` a friend that computes for us, by the
/// `code` it shows. `name`: how it will know us. How we call it from now on.
/// Waits for the answer: a window uses [`crate::Pairing`].
pub fn pair(home: &Home, name: &str, address: &str, code: &Code) -> Result<String, RemoteError> {
    pair_with(home, name, address, code, &Pairs::new())
}

pub(crate) fn pair_with(
    home: &Home,
    name: &str,
    address: &str,
    code: &Code,
    way: &Pairs,
) -> Result<String, RemoteError> {
    let own = home.identity()?;
    if code.is_of(&own.hash) {
        return Err(RemoteError::Refused(
            "that is the code of this computer".into(),
        ));
    }
    let mut line = go(address, PORT, &own, Expect::Code(code.clone()))?;
    way.goes_to(Step::Greets)?;
    let (processor, there) = line.greet(name)?;
    let processor = one_line(&processor, 60);
    way.goes_to(Step::Says)?;
    line.good(&Ask::Pair(code.secret.to_vec()))?;
    way.ends_with(|| {
        home.note(&line.key, &there, Some(address.trim()), false)?;
        home.computes_with(&line.key, &processor)
    })?;
    let noted = home.friend_with(&line.key);
    Ok(noted.map_or(there, |f| f.name))
}

/// Where a job goes.
pub struct There {
    home: Home,
    friend: Friend,
    key: Hash,
    /// How it knows us, and the name of the computation, for the person there.
    name: String,
    label: String,
    /// Bytes of the longest answer that is taken.
    most: u64,
}

impl std::fmt::Debug for There {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "There({})", self.friend.name)
    }
}

/// How far a job came, over all lines.
struct Way {
    /// It answered once.
    met: bool,
    /// Lines of the log that were heard.
    heard: u32,
    output: Option<Coming>,
}

/// How a visit ended that was no fault of the line.
type Outcome = Result<Vec<u8>, (ErrorKind, String)>;

impl There {
    /// `None`: `friend` is not known, or does not compute for us. An answer
    /// longer than `most` bytes is refused before any of it is fetched.
    pub fn new(home: &Home, friend: &str, name: &str, label: &str, most: u64) -> Option<There> {
        let friend = home.friend(friend).filter(|f| f.address.is_some())?;
        let mut key = [0; 32];
        let digits = friend.key.as_bytes();
        if digits.len() != 64 {
            return None;
        }
        for (i, own) in key.iter_mut().enumerate() {
            let two = std::str::from_utf8(&digits[2 * i..2 * i + 2]).ok()?;
            *own = u8::from_str_radix(two, 16).ok()?;
        }
        Some(There {
            home: home.clone(),
            friend,
            key,
            name: name.into(),
            label: label.into(),
            most,
        })
    }

    fn line(&self) -> Result<Line, RemoteError> {
        let address = self.friend.address.as_deref().unwrap_or_default();
        let mut line = go(address, PORT, &self.home.identity()?, Expect::Key(self.key))?;
        line.greet(&self.name)?;
        Ok(line)
    }

    /// `text` as what is done now.
    fn says(&self, seen: &dyn Seen, text: String, part: f64) {
        seen.stage(Stage {
            name: text,
            index: 0,
            count: 1,
        });
        seen.fraction(part);
    }

    /// One line, from the offer as far as it goes.
    fn visit(
        &self,
        (id, job, input): (&JobId, &str, &[u8]),
        pieces: &[Hash],
        way: &mut Way,
        seen: &dyn Seen,
    ) -> Result<Outcome, RemoteError> {
        let there = &self.friend.name;
        let mut line = self.line()?;
        way.met = true;
        let go_on = || match seen.stopped() {
            true => Err(RemoteError::Stopped),
            false => Ok(()),
        };
        let offer = Ask::Offer {
            id: *id,
            job: job.into(),
            label: self.label.clone(),
            length: input.len() as u64,
            pieces: pieces.to_vec(),
        };
        let Reply::Want(wanted) = line.ask(&offer)? else {
            return Err(odd());
        };
        if wanted.len() > pieces.len() {
            return Err(odd());
        }
        for (k, number) in wanted.iter().enumerate() {
            let part = k as f64 / wanted.len() as f64;
            self.says(seen, format!("Sends it to {there}"), part);
            let bytes = piece(input, *number as usize).ok_or_else(odd)?;
            let ask = Ask::Piece {
                id: *id,
                number: *number,
                bytes: bytes.to_vec(),
            };
            let mut again = 0;
            while line.ask(&ask)? != Reply::Good {
                again += 1;
                if again > AGAIN {
                    return Err(RemoteError::Line("pieces arrive damaged".into()));
                }
            }
            if seen.stopped() {
                let _ = line.good(&Ask::Stop(*id));
            }
            go_on()?;
        }
        line.good(&Ask::Begin(*id))?;
        let (length, output) = loop {
            if seen.stopped() {
                let _ = line.good(&Ask::Stop(*id));
                return Err(RemoteError::Stopped);
            }
            let look = Ask::Look {
                id: *id,
                after: way.heard,
            };
            let Reply::State { state, log } = line.ask(&look)? else {
                return Err(odd());
            };
            way.heard += log.len() as u32;
            if way.heard as usize > LOG {
                return Err(odd());
            }
            log.iter().for_each(|l| seen.log(l));
            match state {
                State::Unknown | State::Comes => {
                    return Err(RemoteError::Line("it has lost the computation".into()))
                }
                State::Waits => self.says(seen, format!("Waits for its turn on {there}"), 0.0),
                State::Runs { stage, fraction } => {
                    if let Some(stage) = stage {
                        seen.stage(stage);
                    }
                    if let Some(fraction) = fraction {
                        seen.fraction(fraction);
                    }
                }
                State::Done { length, pieces } => break (length, pieces),
                State::Failed { kind, text } => {
                    let _ = line.good(&Ask::Thanks(*id));
                    return Ok(Err(match kind {
                        // Only we may take it back without a word.
                        ErrorKind::Cancelled => {
                            (ErrorKind::Refused, format!("it was ended on {there}"))
                        }
                        kind => (kind, text),
                    }));
                }
            }
            std::thread::sleep(LOOK);
        };
        if length > self.most {
            let _ = line.good(&Ask::Thanks(*id));
            let text = format!("its answer has {} MB, more than allowed here", length >> 20);
            return Ok(Err((ErrorKind::OutOfMemory, text)));
        }
        if way.output.as_ref().is_none_or(|o| !o.is(length, &output)) {
            way.output = Coming::new(length, output);
        }
        let coming = way.output.as_mut().ok_or_else(odd)?;
        let mut again = 0;
        while let Some(number) = coming.lacks().first().copied() {
            let part = f64::from(number) / count(coming.length()).max(1) as f64;
            self.says(seen, format!("Fetches it from {there}"), part);
            let Reply::Piece(bytes) = line.ask(&Ask::Fetch { id: *id, number })? else {
                return Err(odd());
            };
            if !coming.take(number, &bytes) {
                again += 1;
                if again > AGAIN {
                    return Err(RemoteError::Line("pieces arrive damaged".into()));
                }
            }
            if seen.stopped() {
                let _ = line.good(&Ask::Stop(*id));
            }
            go_on()?;
        }
        // It is here: whether the thanks arrive changes nothing.
        let _ = line.good(&Ask::Thanks(*id));
        let output = way.output.take().and_then(Coming::whole);
        output.map(Ok).ok_or_else(odd)
    }

    /// Tells it to end job `id`, if it can be reached.
    fn stop(&self, id: &JobId) {
        if let Ok(mut line) = self.line() {
            let _ = line.good(&Ask::Stop(*id));
        }
    }
}

impl Elsewhere for There {
    fn run(
        &self,
        job: &str,
        input: Vec<u8>,
        seen: &dyn Seen,
    ) -> Result<Vec<u8>, (ErrorKind, String)> {
        let there = &self.friend.name;
        let id: JobId = chance().map_err(|e| (ErrorKind::Start, e.to_string()))?;
        let pieces = hashes(&input);
        let mut way = Way {
            met: false,
            heard: 0,
            output: None,
        };
        let mut tries = 0;
        let mut wait = FIRST_WAIT;
        let mut heard = Instant::now();
        self.says(seen, format!("Looks for {there}"), 0.0);
        loop {
            let begun = Instant::now();
            let why = match self.visit((&id, job, &input), &pieces, &mut way, seen) {
                Ok(outcome) => return outcome,
                Err(why) => why,
            };
            match why {
                RemoteError::Stopped => return Err((ErrorKind::Cancelled, String::new())),
                RemoteError::Line(why) => {
                    seen.log(&format!("{there}: {why}"));
                    tries += 1;
                    if !way.met && tries >= TRIES {
                        return Err((ErrorKind::Start, format!("{there} does not answer: {why}")));
                    }
                }
                RemoteError::Files(why) => return Err((ErrorKind::Files, why)),
                other => return Err((ErrorKind::Start, format!("{there}: {other}"))),
            }
            // A line that held for a while was a good one.
            if way.met && begun.elapsed() > FIRST_WAIT {
                (wait, heard) = (FIRST_WAIT, Instant::now());
            }
            let until = Instant::now() + wait;
            wait = (2 * wait).min(LONGEST_WAIT);
            if way.met {
                // It may well be computing on.
                let minutes = heard.elapsed().as_secs() / 60;
                let text = format!("No word from {there} for {minutes} min, tries again");
                self.says(seen, text, 0.0);
            }
            while Instant::now() < until {
                if seen.stopped() {
                    if way.met {
                        self.stop(&id);
                    }
                    return Err((ErrorKind::Cancelled, String::new()));
                }
                std::thread::sleep(TICK);
            }
        }
    }
}
