// SPDX-License-Identifier: AGPL-3.0-or-later
//! One program at a time works on the update beside a program: from the unpacking
//! until the exchange it holds a file there that no other can hold.
//!
//! Decision: the file itself is held, by the system, and its being there says nothing.
//! So one that is ended by force holds nothing up, and no age or number of a process
//! has to be judged. The lock of the standard library is younger than the oldest
//! compiler we build with.

use crate::Why;
use kangal_name::word;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::time::Duration;

/// Beside the folder of the update, which comes and goes.
pub const LOCK: &str = concat!(word!(), "-update.lock");

/// Held until it is dropped; the file goes with it.
#[derive(Debug)]
pub struct Held {
    _file: File,
    #[cfg(unix)]
    path: std::path::PathBuf,
}

impl Held {
    /// In the folder of a program. Another may look at it for a moment only, a
    /// scanner for one: it is tried for half a second.
    pub fn of(folder: &Path) -> Result<Held, Why> {
        let path = folder.join(LOCK);
        let mut left = 5;
        loop {
            let why = match take(&path) {
                Ok(Some(held)) => return Ok(held),
                Ok(None) => Why::Busy,
                Err(e) => Why::Folder(e.to_string()),
            };
            if left == 0 {
                return Err(why);
            }
            left -= 1;
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// None: another one holds it.
#[cfg(windows)]
fn take(path: &Path) -> io::Result<Option<Held>> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    const SHARING_VIOLATION: i32 = 32;
    let mut how = OpenOptions::new();
    how.write(true).create(true).truncate(false);
    how.share_mode(0).custom_flags(DELETE_ON_CLOSE);
    match how.open(path) {
        Ok(file) => Ok(Some(Held { _file: file })),
        Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(unix)]
fn take(path: &Path) -> io::Result<Option<Held>> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::MetadataExt;
    let mut how = OpenOptions::new();
    let file = how.write(true).create(true).truncate(false).open(path)?;
    // SAFETY: the descriptor is that of `file`, which is open.
    let taken = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if taken != 0 {
        let e = io::Error::last_os_error();
        return match e.kind() {
            io::ErrorKind::WouldBlock => Ok(None),
            _ => Err(e),
        };
    }
    // The one before may have taken the file away after we opened it: then ours has
    // no name any more and holds nobody off.
    let of = |m: std::fs::Metadata| (m.dev(), m.ino());
    let (own, there) = (file.metadata().map(of)?, path.metadata().map(of));
    Ok(there.is_ok_and(|t| t == own).then(|| Held {
        _file: file,
        path: path.to_owned(),
    }))
}

#[cfg(unix)]
impl Drop for Held {
    fn drop(&mut self) {
        // While it is still held.
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::tests::Home;

    #[test]
    fn one_at_a_time_holds_it_and_nothing_stays() {
        let home = Home::new();
        let held = Held::of(&home.0).unwrap();
        assert_eq!(Held::of(&home.0).err(), Some(Why::Busy));
        drop(held);
        assert!(!home.0.join(LOCK).exists());
        // A file that somebody left there is held by nobody.
        std::fs::write(home.0.join(LOCK), "").unwrap();
        assert!(Held::of(&home.0).is_ok());
    }
}
