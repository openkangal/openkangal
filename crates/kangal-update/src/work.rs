// SPDX-License-Identifier: AGPL-3.0-or-later
//! The update as the window sees it: begun by the press of a button, fetched and
//! unpacked on a thread of its own while the work goes on, and ready to be put in
//! place when the person says so.

use crate::fetch::{get, Net, HOPS};
use crate::list::{List, MOST};
use crate::place::Place;
use crate::start::Leaving;
use crate::{package, Why};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The site is asked for the list.
    Asking,
    /// Bytes that have come, and of how many.
    Fetching(u64, u64),
    /// Checked and written beside the program.
    Unpacking,
    /// The version that waits to be put in place.
    Ready(String),
    Failed(Why),
}

/// What an update is made with.
pub struct Ask {
    /// The address of the list.
    pub list: String,
    pub key: [u8; 32],
    /// As [`crate::list::system`] names it.
    pub system: String,
    pub place: Place,
    /// Is a version later than the one that runs?
    pub is_newer: fn(&str) -> bool,
    pub net: Box<dyn Net>,
}

struct Shared {
    state: Mutex<State>,
    stop: AtomicBool,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        // Plain data: whole also after a panic of its holder.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn goes_on(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }
}

/// One update on its way. Dropped, it stops and leaves nothing behind.
pub struct Work {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Option<Leaving>>>,
}

/// One at a time writes beside the program: a cancelled one may still be at it when
/// the next begins.
///
/// Other windows are held off by [`crate::hold`]; within one program the next is to
/// wait, not to be told that somebody else is at it.
static WRITES: Mutex<()> = Mutex::new(());

/// Alone in this program.
pub(crate) fn alone() -> MutexGuard<'static, ()> {
    WRITES.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Work {
    pub fn begin(ask: Ask) -> Work {
        let mut work = Work::at(State::Asking);
        let shared = work.shared.clone();
        let run = move || match run(&ask, &shared) {
            Ok((version, leaving)) => {
                *shared.state() = State::Ready(version);
                // Not wanted any more, and nobody was there to see that it is ready.
                if !shared.goes_on() {
                    let _alone = alone();
                    let _ = leaving.place.empty();
                    // Here, so that the next one finds the folder free.
                    drop(leaving);
                    return None;
                }
                Some(leaving)
            }
            Err(why) => {
                log::warn!("the update does not go on: {why:?}");
                *shared.state() = State::Failed(why);
                None
            }
        };
        match std::thread::Builder::new().name("update".into()).spawn(run) {
            Ok(thread) => work.thread = Some(thread),
            Err(_) => *work.shared.state() = State::Failed(Why::Unreached),
        }
        work
    }

    /// One that stands at `state` with nothing behind it: what an update before
    /// this start left to be told, and for tests of the window.
    pub fn at(state: State) -> Work {
        let state = Mutex::new(state);
        let stop = AtomicBool::new(false);
        Work {
            shared: Arc::new(Shared { state, stop }),
            thread: None,
        }
    }

    pub fn state(&self) -> State {
        // Asked first: its last word is there before it ends.
        let has_ended = self.thread.as_ref().is_some_and(JoinHandle::is_finished);
        let state = self.shared.state().clone();
        match state {
            State::Ready(_) | State::Failed(_) => state,
            // It ended without a word: a fault in the program itself.
            _ if has_ended => State::Failed(Why::Package(String::new())),
            _ => state,
        }
    }

    /// What is left to do, once it is ready; after that the files beside the
    /// program are the caller's.
    pub fn take_ready(&mut self) -> Option<Leaving> {
        if !matches!(self.state(), State::Ready(_)) {
            return None;
        }
        self.thread.take()?.join().ok()?
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        // One that still runs sees the mark and cleans up itself.
        if let Some(leaving) = self.take_ready() {
            let _ = leaving.place.empty();
        }
    }
}

fn run(ask: &Ask, shared: &Shared) -> Result<(String, Leaving), Why> {
    // Before anything is fetched: a folder that cannot be written needs no package.
    {
        let _alone = alone();
        ask.place.check()?;
    }
    let net = ask.net.as_ref();
    // The site itself gives the list; it is not sent on for it.
    let answer = get(net, &ask.list, MOST, 0, &mut |_| shared.goes_on())?;
    let list = List::read(&answer, &ask.key)?;
    let own = list.package(&ask.system, ask.is_newer)?;
    let mut told = |come: u64| {
        *shared.state() = State::Fetching(come, own.size);
        shared.goes_on()
    };
    let bytes = get(net, &own.url, own.size, HOPS, &mut told)?;
    if !own.is(&bytes) {
        return Err(Why::Damaged);
    }
    *shared.state() = State::Unpacking;
    let (archive, names) = package::open(bytes, package::ending(&ask.system))?;
    let _alone = alone();
    // From here to the exchange: another window would unpack over these files.
    let held = ask.place.hold()?;
    let written = ask.place.prepare(&archive, &names);
    let written = written.and_then(|files| match shared.goes_on() {
        true => Ok(files),
        false => Err(Why::Stopped),
    });
    let files = written.inspect_err(|_| {
        let _ = ask.place.empty();
    })?;
    let leaving = Leaving {
        place: ask.place.clone(),
        files,
        arguments: Vec::new(),
        held,
    };
    Ok((list.version.clone(), leaving))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::releases;
    use crate::fetch::tests::Shelf;
    use crate::list::Package;
    use crate::make::Signer;
    use crate::place::tests::Home;
    use crate::place::NEW;
    use std::time::{Duration, Instant};

    const LIST: &str = "https://openkangal.com/api/v1/update";

    /// The windows package or another one, by the names of this system.
    fn system() -> &'static str {
        match cfg!(windows) {
            true => "windows-x64",
            false => "linux-x64",
        }
    }

    fn package_of(names: &[String]) -> Vec<u8> {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        crate::package::tests::package(&names, "new")
    }

    /// An update of `home` to 0.2.0 with `package`, where the list tells of
    /// `told`.
    fn ask(home: &Home, package: Vec<u8>, told: &[u8]) -> Ask {
        let owner = Signer::new().unwrap();
        let url = format!("{}v0.2.0/a.zip", releases());
        let list = List {
            version: "0.2.0".into(),
            packages: vec![Package {
                system: system().into(),
                url: url.clone(),
                size: told.len() as u64,
                sha256: Package::sum(told),
            }],
        };
        let mut shelf = Shelf::default();
        shelf
            .0
            .insert(LIST.into(), Ok(owner.answer(&list).into_bytes()));
        shelf.0.insert(url, Ok(package));
        Ask {
            list: LIST.into(),
            key: owner.public(),
            system: system().into(),
            place: home.place(),
            is_newer: |v| v == "0.2.0",
            net: Box::new(shelf),
        }
    }

    fn ended(work: &Work) -> State {
        let since = Instant::now();
        loop {
            match work.state() {
                state @ (State::Ready(_) | State::Failed(_)) => return state,
                _ => assert!(since.elapsed() < Duration::from_secs(30), "it hangs"),
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_whole_update_is_ready_beside_the_program() {
        let home = Home::new();
        let before = home.files();
        let package = package_of(&Home::names());
        let mut work = Work::begin(ask(&home, package.clone(), &package));
        assert_eq!(ended(&work), State::Ready("0.2.0".into()));
        assert_eq!(home.files(), before, "nothing is exchanged yet");
        let leaving = work.take_ready().unwrap();
        assert_eq!(leaving.files.len(), 4);
        for name in Home::names() {
            let new = home.place().beside().join(NEW).join(&name);
            assert_eq!(std::fs::read_to_string(new).unwrap(), format!("{name} new"));
        }
        drop(work);
        assert!(home.place().beside().exists(), "it is the caller's now");
    }

    #[test]
    fn one_that_is_not_wanted_any_more_leaves_nothing() {
        let home = Home::new();
        let package = package_of(&Home::names());
        let work = Work::begin(ask(&home, package.clone(), &package));
        ended(&work);
        drop(work);
        assert!(!home.place().beside().exists());
    }

    /// A second window neither touches what the first one has ready nor waits for it.
    #[test]
    fn a_second_window_is_told_to_wait() {
        let home = Home::new();
        let package = package_of(&Home::names());
        let mut first = Work::begin(ask(&home, package.clone(), &package));
        assert!(matches!(ended(&first), State::Ready(_)));
        let second = Work::begin(ask(&home, package.clone(), &package));
        assert_eq!(ended(&second), State::Failed(Why::Busy));
        drop(second);
        let leaving = first.take_ready().unwrap();
        let new = home.place().beside().join(NEW);
        assert!(leaving.files.iter().all(|f| new.join(&f.name).exists()));
        // The first one is given up: the way is free.
        assert_eq!(leaving.place.empty(), Ok(()));
        drop((first, leaving));
        let third = Work::begin(ask(&home, package.clone(), &package));
        assert!(matches!(ended(&third), State::Ready(_)));
    }

    #[test]
    fn another_file_than_the_list_means_is_not_unpacked() {
        let package = package_of(&Home::names());
        let mut other = package.clone();
        *other.last_mut().unwrap() ^= 1;
        let mut long = package.clone();
        long.push(0);
        for wrong in [other, long, package[..package.len() - 1].to_vec()] {
            let home = Home::new();
            let work = Work::begin(ask(&home, wrong, &package));
            assert_eq!(ended(&work), State::Failed(Why::Damaged));
            assert!(!home.place().beside().exists());
        }
    }

    #[test]
    fn a_list_of_somebody_else_or_an_old_one_fetches_nothing() {
        let home = Home::new();
        let package = package_of(&Home::names());
        let mut foreign = ask(&home, package.clone(), &package);
        foreign.key = Signer::new().unwrap().public();
        assert_eq!(ended(&Work::begin(foreign)), State::Failed(Why::NotOurs));
        let mut old = ask(&home, package.clone(), &package);
        old.is_newer = |v| v > "0.2.0";
        assert_eq!(ended(&Work::begin(old)), State::Failed(Why::NotNewer));
    }

    #[test]
    fn a_program_that_is_missing_in_the_package_is_told() {
        let home = Home::new();
        let package = package_of(&Home::names()[..3]);
        let work = Work::begin(ask(&home, package.clone(), &package));
        assert!(matches!(ended(&work), State::Failed(Why::Package(_))));
    }
}
