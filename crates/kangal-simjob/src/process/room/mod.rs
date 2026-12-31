// SPDX-License-Identifier: AGPL-3.0-or-later
//! A closed room for a worker that computes what somebody else sent: it can
//! write in the folder of its job alone, reaches no network, starts no other
//! program, and memory and time have an end. The system holds it there, not
//! our code, so a fault of the reader or of a solver opens nothing. A system
//! that offers no such room gets none of this work: there is no way round.
//! See `docs/design/other-computers.md`, "The closed room".

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod system;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
#[path = "none.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

#[cfg(windows)]
pub(super) use system::Walled;
pub(super) use system::{clean, enter, memory_of, Walls};

/// The worker's argument that it has to be in a closed room; what it may use
/// follows.
pub(super) const ROOM_ARGUMENT: &str = "--kangal-closed-room";

/// The systems on which `tests/room.rs` has passed, by the names of
/// `std::env::consts::OS`. One gets in here with that and with nothing else;
/// on all others nobody computes for others.
///
/// Decision: still empty. All tries held on Windows 11 on 30 December 2026;
/// `"windows"` goes in once the room was read through by a second pair of eyes
/// and `kangal-remote/tests/two_programs.rs` has passed with it.
const TRIED: &[&str] = &[];

/// What a worker in a closed room may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// Bytes of the whole process.
    pub memory: u64,
    /// From its start to its answer.
    pub time: Duration,
    /// Threads that count for the time of the processor.
    pub threads: usize,
}

impl Room {
    /// May this computer compute for others? Else why not, in words.
    pub fn is_offered() -> Result<(), String> {
        Room::can_close()?;
        if TRIED.contains(&std::env::consts::OS) {
            return Ok(());
        }
        let why = "the closed room for work of others was never tried on this kind of system";
        Err(format!("{why}, so it computes for nobody"))
    }

    /// Has this system what a room needs, tried or not? For the tests of it.
    pub fn can_close() -> Result<(), String> {
        system::is_offered()
    }

    /// Seconds of the processor, over all threads.
    pub(super) fn processor(&self) -> u64 {
        let threads = self.threads.max(1) as u64;
        self.time.as_secs().max(1).saturating_mul(threads)
    }

    pub(super) fn text(&self) -> String {
        format!("{},{},{}", self.memory, self.time.as_secs(), self.threads)
    }

    fn read(text: &str) -> Option<Room> {
        let numbers: Option<Vec<u64>> = text.split(',').map(|n| n.parse().ok()).collect();
        match numbers?[..] {
            [memory, seconds, threads] => Some(Room {
                memory,
                time: Duration::from_secs(seconds),
                threads: usize::try_from(threads).ok()?,
            }),
            _ => None,
        }
    }

    /// The one this worker was told to be in; an error: what it was told
    /// makes no sense, and it must not go on.
    pub(super) fn asked(args: impl Iterator<Item = OsString>) -> Result<Option<Room>, String> {
        let mut args = args.skip_while(|a| a != ROOM_ARGUMENT);
        if args.next().is_none() {
            return Ok(None);
        }
        let told = args.next().and_then(|a| Room::read(a.to_str()?));
        told.map(Some)
            .ok_or_else(|| "the limits of its room cannot be read".into())
    }
}

/// What a worker in a closed room knows of the surroundings: what a program
/// needs to start. The rest may hold secrets of the user, and what the worker
/// knows can leave with its answer.
pub(super) fn surroundings(folder: &Path) -> Vec<(OsString, OsString)> {
    const KEPT: [&str; 7] = [
        "LANG",
        "LC_ALL",
        "LD_LIBRARY_PATH",
        "PATH",
        "SystemDrive",
        "SystemRoot",
        "windir",
    ];
    let own = |name: &str| (name.into(), folder.as_os_str().to_owned());
    KEPT.iter()
        .filter_map(|name| Some(((*name).into(), std::env::var_os(name)?)))
        .chain(["TEMP", "TMP", "TMPDIR"].map(own))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limits_arrive_or_the_worker_does_not_go_on() {
        let room = Room {
            memory: 3 << 30,
            time: Duration::from_secs(7200),
            threads: 4,
        };
        assert_eq!(room.processor(), 28_800);
        let args = |all: &[&str]| all.iter().map(Into::into).collect::<Vec<OsString>>();
        let asked = |all: &[&str]| Room::asked(args(all).into_iter());
        assert_eq!(asked(&["a", ROOM_ARGUMENT, &room.text()]), Ok(Some(room)));
        assert_eq!(asked(&["a", "b"]), Ok(None));
        assert!(asked(&[ROOM_ARGUMENT]).is_err());
        assert!(asked(&[ROOM_ARGUMENT, "3,x,4"]).is_err());
        assert!(asked(&[ROOM_ARGUMENT, "3,4"]).is_err());
    }
}
