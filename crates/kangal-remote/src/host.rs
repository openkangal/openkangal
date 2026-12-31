// SPDX-License-Identifier: AGPL-3.0-or-later
//! This computer computes for its friends: it listens from [`Host::open`]
//! until the [`Host`] is dropped. Who is no friend can say one thing alone,
//! the code this computer shows, and only while it shows one.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use kangal_simjob::{Program, Room};

use crate::build::{processor, source};
use crate::code::{same, Code};
use crate::friends::in_hex;
use crate::gate::{Gate, Pass};
use crate::jobs::Jobs;
use crate::line::{welcome, Line};
use crate::wire::{Ask, Reply, LEAST, MOST};
use crate::{Hash, Home, Identity, RemoteError};

/// Where it listens unless said otherwise.
pub const PORT: u16 = 47341;
/// How often it looks whether to go on listening.
const TICK: Duration = Duration::from_millis(100);
/// How often it throws away what nobody fetches.
const SWEEP: Duration = Duration::from_secs(30);
/// A code is good for so long, and for so many wrong guesses.
const CODE: Duration = Duration::from_secs(600);
const GUESSES: u32 = 5;
/// The worker's argument with the limits of this computer: what the job
/// brings with it are those of another one.
pub const LIMITS_ARGUMENT: &str = "--kangal-own-limits";

/// What others may take of this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Computations at the same time.
    pub at_once: usize,
    /// Of each; 0: as many as the computer runs.
    pub threads: usize,
    /// GB for the equations of each, and for all inputs and outputs that
    /// wait.
    pub memory: usize,
    /// The longest time for each, from the start of its worker.
    pub hours: usize,
}

impl Limits {
    pub(crate) fn bytes(&self) -> u64 {
        (self.memory as u64) << 30
    }

    /// What the system holds a worker to. The equations are not all a study
    /// needs: the part, the mesh and the fields come on top.
    fn room(&self) -> Room {
        let threads = match self.threads {
            0 => std::thread::available_parallelism().map_or(1, |n| n.get()),
            n => n,
        };
        Room {
            memory: 2 * self.bytes() + (2 << 30),
            time: Duration::from_secs(3600 * self.hours.max(1) as u64),
            threads,
        }
    }
}

/// The code that is shown now.
#[derive(Clone, Debug)]
pub struct Shown {
    pub code: Code,
    until: Instant,
    wrong: u32,
}

impl Shown {
    fn is_good(&self) -> bool {
        self.wrong < GUESSES && Instant::now() < self.until
    }

    /// Minutes it is still good for.
    pub fn minutes(&self) -> u64 {
        let left = self.until.saturating_duration_since(Instant::now());
        left.as_secs().div_ceil(60)
    }
}

struct Inner {
    home: Home,
    identity: Identity,
    /// As friends see this computer.
    name: String,
    code: Mutex<Option<Shown>>,
    jobs: Arc<Jobs>,
    gate: Arc<Gate>,
    stop: AtomicBool,
}

pub struct Host {
    inner: Arc<Inner>,
    address: SocketAddr,
    limits: Limits,
    thread: Option<JoinHandle<()>>,
}

/// Is `ip` an address of a house or of a private line, none of the open
/// internet?
fn is_of_the_house(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            // 100.64.0.0/10: lines between houses that carry their own key.
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || (a == 100 && b & 0xc0 == 64)
        }
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            v6.is_loopback() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80
        }
    }
}

impl Host {
    /// Listens on `port` (0: any that is free) of this computer. `program`
    /// is what computes, as a worker, and `known` are the names of the jobs a
    /// friend may ask for: a worker can do more, such as run foreign code
    /// that a person allowed, and none of that is for others. Each worker is
    /// in a closed room; a system that has none computes for nobody.
    pub fn open(
        home: &Home,
        name: &str,
        port: u16,
        limits: Limits,
        program: Program,
        known: &'static [&'static str],
    ) -> Result<Host, RemoteError> {
        Room::is_offered().map_err(RemoteError::Refused)?;
        let line = |e: std::io::Error| RemoteError::Line(e.to_string());
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).map_err(line)?;
        listener.set_nonblocking(true).map_err(line)?;
        let address = listener.local_addr().map_err(line)?;
        let leftovers = program.clone();
        let own = format!("{},{}", limits.threads, limits.memory);
        let program = program.arg(LIMITS_ARGUMENT).arg(own).closed(limits.room());
        let inner = Arc::new(Inner {
            home: home.clone(),
            identity: home.identity()?,
            name: name.to_owned(),
            code: Mutex::new(None),
            jobs: Jobs::new(limits, program, known),
            gate: Arc::default(),
            stop: AtomicBool::new(false),
        });
        // Beside it: what an earlier run left does not hold the window.
        let left = std::thread::Builder::new().name("left rooms".into());
        let _ = left.spawn(move || leftovers.clean());
        let own = inner.clone();
        let thread = std::thread::Builder::new().name("other computers".into());
        let thread = thread.spawn(move || own.listen(&listener)).map_err(line)?;
        Ok(Host {
            inner,
            address,
            limits,
            thread: Some(thread),
        })
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Makes a new code; one shown before is good for nothing any more.
    pub fn show_code(&self) -> Result<Shown, RemoteError> {
        let shown = Shown {
            code: Code::new(&self.inner.identity.hash)?,
            until: Instant::now() + CODE,
            wrong: 0,
        };
        *self.inner.code() = Some(shown.clone());
        Ok(shown)
    }

    /// The code that is still good.
    pub fn code(&self) -> Option<Shown> {
        self.inner.code().clone().filter(Shown::is_good)
    }

    /// Who has what computed here: the friend, the name of the computation,
    /// whether it runs, whether it is over.
    pub fn work(&self) -> Vec<(String, String, bool, bool)> {
        let rows = self.inner.jobs.rows().into_iter();
        rows.map(|r| {
            let of = self.inner.home.friend_with(&r.of);
            let of = of.map_or_else(|| in_hex(&r.of[..4]), |f| f.name);
            (of, r.label, r.runs, r.is_over)
        })
        .collect()
    }

    /// Ends all that runs or waits here; their owners hear of it.
    pub fn end_all(&self) {
        self.inner.jobs.end_all();
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        self.inner.gate.shut();
        self.inner.jobs.close();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Inner {
    fn code(&self) -> MutexGuard<'_, Option<Shown>> {
        self.code.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn listen(self: Arc<Self>, listener: &TcpListener) {
        let mut swept = Instant::now();
        while !self.stopped() {
            match listener.accept() {
                Ok((stream, from)) => self.meets(stream, from),
                // Nobody is there, or somebody left before we looked.
                Err(_) => std::thread::sleep(TICK),
            }
            self.gate.sweep(Instant::now());
            if swept.elapsed() > SWEEP {
                swept = Instant::now();
                self.jobs.sweep(|key| self.may_send(key));
            }
        }
    }

    fn meets(self: &Arc<Self>, stream: TcpStream, from: SocketAddr) {
        // Dropping the stream closes it.
        if !is_of_the_house(from.ip()) {
            return;
        }
        let Some(pass) = self.gate.enter(&stream, from.ip()) else {
            return;
        };
        let own = self.clone();
        let thread = std::thread::Builder::new().name("another computer".into());
        let talk = move || {
            // Else it would give what is there and never wait.
            if stream.set_nonblocking(false).is_err() {
                return;
            }
            match welcome(stream, &own.identity) {
                Ok(line) => own.talk(line, &pass),
                Err(why) => log::debug!("a line from {from}: {why}"),
            }
        };
        // Without a thread the closure is dropped, and the line and its pass
        // with it.
        let _ = thread.spawn(talk);
    }

    fn may_send(&self, key: &Hash) -> bool {
        self.home.friend_with(key).is_some_and(|f| f.may_send)
    }

    /// Answers until the other side goes.
    fn talk(&self, mut line: Line, pass: &Pass) {
        let mut agreed: Option<String> = None;
        while !self.stopped() {
            // Each time anew: a friendship can end while a line is open.
            let friend = self.may_send(&line.key);
            if friend {
                pass.is_of_a_friend();
            }
            let most = if friend { MOST } else { LEAST };
            let ask = match Ask::read(&mut line.stream, most) {
                Ok(Some(ask)) => ask,
                Ok(None) => return,
                Err(why) => return log::debug!("another computer: {why}"),
            };
            if self.stopped() {
                return;
            }
            let friend = self.may_send(&line.key);
            let reply = match (ask, agreed.clone()) {
                (
                    Ask::Hello {
                        version,
                        source: from,
                        name,
                        ..
                    },
                    _,
                ) => {
                    if !friend && self.code().as_ref().is_none_or(|c| !c.is_good()) {
                        // Nothing is told to a stranger, not even who we are.
                        let _ =
                            Reply::No("these two are no friends".into()).write(&mut line.stream);
                        return;
                    }
                    if version != env!("CARGO_PKG_VERSION") || from != source() {
                        Reply::No(format!(
                            "it has another build of the program ({}, {})",
                            env!("CARGO_PKG_VERSION"),
                            source()
                        ))
                    } else {
                        agreed = Some(name);
                        Reply::Hello {
                            processor: processor(),
                            name: self.name.clone(),
                        }
                    }
                }
                (_, None) => Reply::No("no greeting came first".into()),
                (Ask::Pair(secret), Some(name)) => self.pairs(&line.key, &name, &secret),
                (ask, Some(_)) if friend => self.answers(&line.key, ask),
                _ => Reply::No("these two are no friends".into()),
            };
            let ends = matches!(reply, Reply::No(_)) && !friend;
            if reply.write(&mut line.stream).is_err() || ends {
                return;
            }
        }
    }

    fn pairs(&self, key: &Hash, name: &str, secret: &[u8]) -> Reply {
        let mut code = self.code();
        let no = || Reply::No("the code is wrong or too old".into());
        let Some(shown) = code.as_mut().filter(|c| c.is_good()) else {
            return no();
        };
        if !same(&shown.code.secret, secret) {
            shown.wrong += 1;
            return no();
        }
        // For one friend.
        *code = None;
        drop(code);
        match self.home.note(key, name, None, true) {
            Ok(()) => Reply::Good,
            Err(why) => Reply::No(why.to_string()),
        }
    }

    fn answers(&self, of: &Hash, ask: Ask) -> Reply {
        let jobs = &self.jobs;
        let good = |done: Result<(), String>| done.map_or_else(Reply::No, |()| Reply::Good);
        match ask {
            Ask::Hello { .. } | Ask::Pair(_) => Reply::No("that was said already".into()),
            Ask::Offer {
                id,
                job,
                label,
                length,
                pieces,
            } => jobs
                .offer(of, id, (job, label), length, pieces)
                .map_or_else(Reply::No, Reply::Want),
            Ask::Piece { id, number, bytes } => match jobs.take(of, &id, number, &bytes) {
                Ok(true) => Reply::Good,
                Ok(false) => Reply::Want(vec![number]),
                Err(why) => Reply::No(why),
            },
            Ask::Begin(id) => good(jobs.begin(of, &id)),
            Ask::Look { id, after } => {
                let (state, log) = jobs.look(of, &id, after);
                Reply::State { state, log }
            }
            Ask::Stop(id) | Ask::Thanks(id) => {
                jobs.stop(of, &id);
                Reply::Good
            }
            Ask::Fetch { id, number } => jobs
                .piece(of, &id, number)
                .map_or_else(Reply::No, Reply::Piece),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_of_the_house_are_heard() {
        for (ip, known) in [
            ("127.0.0.1", true),
            ("192.168.1.7", true),
            ("10.1.2.3", true),
            ("172.16.0.1", true),
            ("100.100.0.1", true),
            ("169.254.3.4", true),
            ("::1", true),
            ("fd00::7", true),
            ("fe80::1", true),
            ("::ffff:192.168.1.7", true),
            ("8.8.8.8", false),
            ("100.20.0.1", false),
            ("172.32.0.1", false),
            ("2001:db8::1", false),
            ("::ffff:8.8.8.8", false),
        ] {
            assert_eq!(is_of_the_house(ip.parse().unwrap()), known, "{ip}");
        }
    }
}
