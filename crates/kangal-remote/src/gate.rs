// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who may hold a line to this computer, how many and for how long. Whoever
//! is not known yet has a few seconds to say who it is, whatever it sends
//! meanwhile: without that, somebody who sends a byte now and then could hold
//! every line there is.

use std::net::{IpAddr, Shutdown, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Lines at the same time; more are closed at once.
const LINES: usize = 48;
/// Of those, from one address: eight jobs, and room to stop some.
const OF_ONE: usize = 12;
/// Of those, from computers that are no friends or did not say so yet.
const STRANGERS: usize = 24;
/// How long one stays a stranger: to agree on the keys, to greet and to say
/// a code, all of which go without a person.
const STRANGE: Duration = Duration::from_secs(20);

struct Held {
    number: u64,
    from: IpAddr,
    since: Instant,
    is_friend: bool,
    /// The same line once more, to close it from outside.
    stream: TcpStream,
}

#[derive(Default)]
struct All {
    held: Vec<Held>,
    next: u64,
    shut: bool,
}

#[derive(Default)]
pub(crate) struct Gate(Mutex<All>);

/// A line that was let in; its place is free again when this is dropped.
pub(crate) struct Pass {
    gate: Arc<Gate>,
    number: u64,
}

impl Gate {
    fn all(&self) -> MutexGuard<'_, All> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `None`: there is no room for this one.
    pub fn enter(self: &Arc<Self>, stream: &TcpStream, from: IpAddr) -> Option<Pass> {
        let from = from.to_canonical();
        let mut all = self.all();
        let strangers = all.held.iter().filter(|h| !h.is_friend).count();
        let of_one = all.held.iter().filter(|h| h.from == from).count();
        let is_full = all.held.len() >= LINES || strangers >= STRANGERS || of_one >= OF_ONE;
        if all.shut || is_full {
            return None;
        }
        let number = all.next;
        all.next += 1;
        all.held.push(Held {
            number,
            from,
            since: Instant::now(),
            is_friend: false,
            stream: stream.try_clone().ok()?,
        });
        Some(Pass {
            gate: self.clone(),
            number,
        })
    }

    /// Closes the lines of those that stayed strangers too long at `now`.
    pub fn sweep(&self, now: Instant) {
        for own in &self.all().held {
            if !own.is_friend && now.saturating_duration_since(own.since) > STRANGE {
                let _ = own.stream.shutdown(Shutdown::Both);
            }
        }
    }

    /// Closes all of them, and lets nobody in any more.
    pub fn shut(&self) {
        let mut all = self.all();
        all.shut = true;
        for own in &all.held {
            let _ = own.stream.shutdown(Shutdown::Both);
        }
    }
}

impl Pass {
    /// The key of this line is that of a friend.
    pub fn is_of_a_friend(&self) {
        let mut all = self.gate.all();
        if let Some(own) = all.held.iter_mut().find(|h| h.number == self.number) {
            own.is_friend = true;
        }
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        self.gate.all().held.retain(|h| h.number != self.number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;
    use std::net::TcpListener;

    /// Both ends of a line on this computer.
    fn line() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let there = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        (listener.accept().unwrap().0, there)
    }

    fn ip(last: u8) -> IpAddr {
        IpAddr::from([192, 168, 1, last])
    }

    #[test]
    fn one_address_or_many_strangers_do_not_take_all_places() {
        let gate = Arc::new(Gate::default());
        let (own, _there) = line();
        let mut of_one: Vec<Pass> = (0..OF_ONE)
            .map(|_| gate.enter(&own, ip(1)).unwrap())
            .collect();
        assert!(gate.enter(&own, ip(1)).is_none());
        let others: Vec<Pass> = (0..STRANGERS - OF_ONE)
            .map(|i| gate.enter(&own, ip(2 + (i / OF_ONE) as u8)).unwrap())
            .collect();
        assert!(gate.enter(&own, ip(9)).is_none(), "too many strangers");
        // One that is known makes room for another stranger.
        others[0].is_of_a_friend();
        let one = gate.enter(&own, ip(9)).unwrap();
        assert!(gate.enter(&own, ip(9)).is_none());
        // And so does one that goes.
        of_one.pop();
        assert!(gate.enter(&own, ip(9)).is_some());
        drop(one);
    }

    #[test]
    fn a_stranger_that_says_nothing_is_closed_and_a_friend_is_not() {
        let gate = Arc::new(Gate::default());
        let ((strange, mut a), (known, b)) = (line(), line());
        let _stranger = gate.enter(&strange, ip(1)).unwrap();
        let friend = gate.enter(&known, ip(2)).unwrap();
        friend.is_of_a_friend();
        gate.sweep(Instant::now());
        gate.sweep(Instant::now() + STRANGE + Duration::from_secs(1));
        a.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        assert_eq!(a.read(&mut [0; 1]).unwrap(), 0, "it was closed");
        b.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        assert!((&b).read(&mut [0; 1]).is_err(), "it is still open");
        gate.shut();
        assert_eq!((&b).read(&mut [0; 1]).unwrap(), 0);
        assert!(gate.enter(&known, ip(3)).is_none());
    }
}
