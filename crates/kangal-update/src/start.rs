// SPDX-License-Identifier: AGPL-3.0-or-later
//! The last part, when the window is closed and nothing of the person's is open any
//! more: exchange, start the new program, and wait until it says that its first
//! picture is drawn. Else the version before comes back and says so.

use crate::hold::Held;
use crate::place::{New, Place, ALIVE, BESIDE};
use crate::swap::{exchange, patiently, Move};
use crate::work::alone;
use crate::Why;
use kangal_name::variable;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Tells the new program the folder in which it is to say that it is alive.
const UPDATED: &str = variable!("UPDATED");
/// Tells the program that was put back why: the key of a text, a space, and what the
/// system said.
const FAILED: &str = variable!("UPDATE_FAILED");
/// The first start of a new program can take long: the system may look through it
/// for harm first, and it opens the documents before it draws. One that ends, by
/// itself or by the person, is not waited for.
const LONGEST: Duration = Duration::from_secs(900);
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// The first picture of this program is drawn.
static CAME_UP: AtomicBool = AtomicBool::new(false);

/// What is left to do when the window is closed.
#[derive(Debug)]
pub struct Leaving {
    pub place: Place,
    /// In the order in which they are exchanged.
    pub files: Vec<New>,
    /// For the command line: options and the documents that were open.
    pub arguments: Vec<String>,
    /// Until the new program has come up or the version before is back.
    pub held: Held,
}

/// A program that was started.
pub trait Started {
    fn has_ended(&mut self) -> bool;
    fn end(&mut self);
}

impl Started for Child {
    fn has_ended(&mut self) -> bool {
        // One that cannot be asked is taken for running: the time decides.
        matches!(self.try_wait(), Ok(Some(_)))
    }

    fn end(&mut self) {
        let _ = self.kill();
        let _ = self.wait();
    }
}

/// Starts the program with a variable set. Given from outside for the tests.
type Start<'a> = &'a mut dyn FnMut((&str, &str)) -> io::Result<Box<dyn Started>>;

/// The program that `command` starts is told nothing of an update before it.
fn forget(command: &mut Command) {
    command.env_remove(UPDATED).env_remove(FAILED);
}

/// `command` starts a program in the place of this one, whose graphics device was
/// lost. Before the first picture what this one was told is still open, so it goes
/// on to the next; after it nothing of it does.
pub fn hand_on(command: &mut Command) {
    if CAME_UP.load(Ordering::Relaxed) {
        forget(command);
    }
}

/// Waits for `next`, started after [`hand_on`], where the version before this one
/// still waits for a picture. It knows only this program: when it ends without one,
/// the new version counts as failed.
pub fn stand_by(mut next: Child) {
    if CAME_UP.load(Ordering::Relaxed) {
        return;
    }
    if let Some(beside) = to_report_in() {
        // Shorter than the one before waits for us, which could not end `next`.
        comes_up(&mut next, &beside, LONGEST / 2);
    }
}

/// Exchanges the files and starts the program anew. The error is what the person
/// has to be told by this program, because no other could be started.
pub fn finish(leaving: &Leaving) -> Result<(), Why> {
    let mut start = |(name, value): (&str, &str)| -> io::Result<Box<dyn Started>> {
        let mut command = Command::new(&leaving.place.program);
        command.args(&leaving.arguments);
        forget(&mut command);
        let child = command.env(name, value).spawn()?;
        Ok(Box::new(child))
    };
    go_through(leaving, &mut patiently, &mut start, LONGEST)
}

fn go_through(leaving: &Leaving, mover: Move, start: Start, longest: Duration) -> Result<(), Why> {
    let place = &leaving.place;
    let beside = place.beside();
    let why = match exchange(&place.folder, &beside, &leaving.files, mover) {
        Err(why) => why,
        Ok(swap) => {
            let started = start((UPDATED, &*beside.to_string_lossy()));
            if started.is_ok_and(|mut new| comes_up(new.as_mut(), &beside, longest)) {
                return Ok(());
            }
            log::error!("the new version did not come up: the one before is put back");
            match swap.undo(mover) {
                Ok(()) => Why::CameBack,
                Err(left) => Why::Exchange(left),
            }
        }
    };
    // An old file that could not go back stays: the person may need it.
    if !place.has_old_files() {
        let _ = place.empty();
    }
    let told = format!("{} {}", why.key(), why.more().unwrap_or_default());
    match start((FAILED, told.trim())) {
        Ok(_) => Ok(()),
        Err(_) => Err(why),
    }
}

/// Has it said so? The new program takes the folder away after that.
fn is_alive(beside: &Path) -> bool {
    beside.join(ALIVE).exists() || !beside.exists()
}

fn comes_up(new: &mut dyn Started, beside: &Path, longest: Duration) -> bool {
    let since = Instant::now();
    loop {
        // Asked for its end first: it may say that it is alive and end between both.
        let ended = new.has_ended();
        if is_alive(beside) {
            return true;
        }
        if ended {
            return false;
        }
        if since.elapsed() > longest {
            new.end();
            return false;
        }
        std::thread::sleep(LOOK_AGAIN);
    }
}

/// The folder a program that was just updated has to report in: the one beside
/// itself, whatever the variable says.
fn to_report_in() -> Option<PathBuf> {
    let told = PathBuf::from(std::env::var_os(UPDATED)?);
    let own = std::env::current_exe().ok()?.parent()?.join(BESIDE);
    // The same folder may be written in two ways.
    let same = told.canonicalize().ok()? == own.canonicalize().ok()?;
    same.then_some(own)
}

/// The first picture is drawn. A program that was just updated says so; then, and
/// also when an earlier one could not, what is left of an update is taken away, and
/// what is left of a half exchange is undone, on a thread of its own.
pub fn came_up() {
    if let Some(beside) = to_report_in() {
        if let Err(e) = std::fs::write(beside.join(ALIVE), "") {
            log::error!("the new version could not say that it has come up: {e}");
        }
    }
    CAME_UP.store(true, Ordering::Relaxed);
    let program = std::env::current_exe().ok();
    let Some(place) = program.and_then(|p| Place::of(&p)) else {
        return;
    };
    if !place.beside().exists() {
        return;
    }
    let clean = move || clean(&place, 30, Duration::from_secs(2));
    let _ = std::thread::Builder::new()
        .name("after update".into())
        .spawn(clean);
}

/// Takes away what nobody holds, tried so many times. The program before holds it
/// until it ends, and on Windows its file goes only after that; another window that
/// has an update ready holds it as well, and nothing of that is touched.
fn clean(place: &Place, times: usize, pause: Duration) {
    for _ in 0..times {
        if !place.beside().exists() {
            return;
        }
        {
            let _alone = alone();
            let held = place.hold();
            if held.is_ok() && place.empty().is_ok() {
                return;
            }
        }
        std::thread::sleep(pause);
    }
    log::warn!("what is left of an update is looked at again at the next start");
}

/// Why the update before this start failed.
pub fn failed_before() -> Option<Why> {
    read_failure(&std::env::var(FAILED).ok()?)
}

/// Only what [`go_through`] tells: a variable comes from outside.
fn read_failure(told: &str) -> Option<Why> {
    let (key, more) = told.split_once(' ').unwrap_or((told, ""));
    let known = [
        Why::CameBack,
        Why::Exchange(more.chars().take(400).collect()),
    ];
    known.into_iter().find(|w| w.key() == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::tests::Home;

    struct Fake {
        ended: bool,
    }

    impl Started for Fake {
        fn has_ended(&mut self) -> bool {
            self.ended
        }
        fn end(&mut self) {
            self.ended = true;
        }
    }

    fn leaving(home: &Home) -> Leaving {
        let place = home.place();
        Leaving {
            files: home.with_new(&Home::names()),
            arguments: Vec::new(),
            held: place.hold().unwrap(),
            place,
        }
    }

    /// Goes through with a new program that does `first`; the variables the
    /// programs were started with.
    fn went(
        leaving: &Leaving,
        first: impl Fn(&Path) -> io::Result<bool>,
    ) -> (Result<(), Why>, Vec<String>) {
        let mut told = Vec::new();
        let mut start = |(name, value): (&str, &str)| -> io::Result<Box<dyn Started>> {
            told.push(name.to_owned());
            let ended = match name == UPDATED {
                true => first(Path::new(value))?,
                false => {
                    told.push(value.to_owned());
                    false
                }
            };
            Ok(Box::new(Fake { ended }))
        };
        let mut mover = |a: &Path, b: &Path| std::fs::rename(a, b);
        let short = Duration::from_millis(300);
        let done = go_through(leaving, &mut mover, &mut start, short);
        (done, told)
    }

    #[test]
    fn a_new_version_that_reports_itself_stays() {
        let home = Home::new();
        let leaving = leaving(&home);
        let (done, told) = went(&leaving, |beside| {
            std::fs::write(beside.join(ALIVE), "").map(|()| false)
        });
        assert_eq!((done, told), (Ok(()), vec![UPDATED.to_owned()]));
        assert!(home.files().values().all(|t| t.ends_with("new")));
        // The new one leaves it alone until the one before has ended.
        let place = leaving.place.clone();
        clean(&place, 1, Duration::ZERO);
        assert!(place.beside().join(ALIVE).exists());
        drop(leaving);
        clean(&place, 1, Duration::ZERO);
        assert!(!place.beside().exists());
        assert!(home.files().values().all(|t| t.ends_with("new")));
        // Also when it was so quick that the folder is gone already.
        assert!(is_alive(&place.beside()));
    }

    #[test]
    fn a_new_version_that_does_not_come_up_goes() {
        type First = fn(&Path) -> io::Result<bool>;
        // It cannot be started, it ends at once, it never draws.
        let ways: [First; 3] = [
            |_| Err(io::Error::other("no program")),
            |_| Ok(true),
            |_| Ok(false),
        ];
        for first in ways {
            let home = Home::new();
            let before = home.files();
            let (done, told) = went(&leaving(&home), first);
            assert_eq!(done, Ok(()));
            assert_eq!(told, [UPDATED, FAILED, "upd_came_back"]);
            assert_eq!(home.files(), before);
            assert!(!home.place().beside().exists());
        }
    }

    #[test]
    fn a_failed_exchange_starts_what_was_there() {
        let home = Home::new();
        let before = home.files();
        let mut leaving = leaving(&home);
        leaving.files.push(New {
            name: "not-there".into(),
            sha256: [0; 32],
        });
        let (done, told) = went(&leaving, |_| panic!("there is no new version"));
        assert_eq!(done, Ok(()));
        assert_eq!((told.len(), told[0].as_str()), (2, FAILED));
        let read = read_failure(&told[1]);
        assert!(matches!(read, Some(Why::Exchange(t)) if t.contains("not-there")));
        assert_eq!(read_failure("upd_came_back"), Some(Why::CameBack));
        assert_eq!(read_failure("anything"), None);
        assert_eq!(home.files(), before);
    }
}
