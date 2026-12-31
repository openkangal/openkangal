// SPDX-License-Identifier: AGPL-3.0-or-later
//! The exchange: every file that is there is moved away and the new one moved to
//! its place. All moves are remembered, so one that fails takes the others back.
//!
//! Moving a program that runs is allowed on Windows as on the others, writing into
//! it or taking it away is not; so nothing is written here, only moved.

use crate::moving;
use crate::place::{New, NEW, OLD};
use crate::Why;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Moves a file. Given from outside so that tests can let any of them fail.
pub type Move<'a> = &'a mut dyn FnMut(&Path, &Path) -> io::Result<()>;

/// The moves that were made, in order.
#[derive(Debug, Default)]
#[must_use]
pub struct Swap(Vec<(PathBuf, PathBuf)>);

/// Moves a file. A program that looks through new files for harm may hold one for a
/// moment: it is tried again for two seconds.
pub fn patiently(from: &Path, to: &Path) -> io::Result<()> {
    let mut left = 10;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if left > 0 && e.kind() != io::ErrorKind::NotFound => {
                left -= 1;
                std::thread::sleep(Duration::from_millis(200));
            }
            done => return done,
        }
    }
}

fn folder_of(path: &Path) -> io::Result<()> {
    path.parent().map_or(Ok(()), std::fs::create_dir_all)
}

/// SHA-256 of the file at `path`.
fn sum_of(path: &Path) -> io::Result<[u8; 32]> {
    let mut file = std::fs::File::open(path)?;
    let mut sum = ring::digest::Context::new(&ring::digest::SHA256);
    let mut part = vec![0; 1 << 20];
    loop {
        match file.read(&mut part)? {
            0 => break,
            n => sum.update(&part[..n]),
        }
    }
    let mut out = [0; 32];
    out.copy_from_slice(sum.finish().as_ref());
    Ok(out)
}

/// Puts `files` from `beside`/new into `folder`; what they replace goes to
/// `beside`/old. After an error everything is as it was; where even that failed the
/// text says so.
pub fn exchange(folder: &Path, beside: &Path, files: &[New], mover: Move) -> Result<Swap, Why> {
    let names = files.iter().map(|f| f.name.as_str());
    let written = moving::begin(folder, beside, names);
    written.map_err(|e| Why::Exchange(e.to_string()))?;
    let mut done = Swap::default();
    for file in files {
        let name = &file.name;
        if let Err(why) = done.one(folder, beside, file, mover) {
            log::error!("{name} could not be exchanged: {why}");
            let mut said = format!("{name}: {why}");
            if let Err(left) = done.undo(mover) {
                said = format!("{said}; {left}");
            }
            return Err(Why::Exchange(said));
        }
    }
    moving::keep_entries(folder);
    Ok(done)
}

impl Swap {
    fn one(&mut self, folder: &Path, beside: &Path, file: &New, mover: Move) -> io::Result<()> {
        let place = folder.join(&file.name);
        let [new, old] = [NEW, OLD].map(|part| beside.join(part).join(&file.name));
        // Hours may lie between the unpacking and this.
        if sum_of(&new)? != file.sha256 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "it is not the file that was checked any more",
            ));
        }
        if place.symlink_metadata().is_ok() {
            folder_of(&old)?;
            self.moved(&place, &old, mover)?;
        }
        folder_of(&place)?;
        self.moved(&new, &place, mover)
    }

    fn moved(&mut self, from: &Path, to: &Path, mover: Move) -> io::Result<()> {
        mover(from, to)?;
        self.0.push((from.to_owned(), to.to_owned()));
        Ok(())
    }

    /// Takes every move back, the last one first. One that fails does not keep the
    /// others from it; the text names those files and where they lie.
    pub fn undo(self, mover: Move) -> Result<(), String> {
        let mut left = Vec::new();
        for (from, to) in self.0.iter().rev() {
            if let Err(e) = mover(to, from) {
                log::error!("{} could not be moved back: {e}", to.display());
                left.push(format!("{} belongs at {}", to.display(), from.display()));
            }
        }
        match left.is_empty() {
            true => Ok(()),
            false => Err(left.join("; ")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::tests::Home;
    use crate::place::ALIVE;

    /// A program with a new version beside it, one file of it for the first time.
    fn prepared() -> (Home, Vec<New>) {
        let home = Home::new();
        let mut names = Home::names();
        names.insert(0, "given-out/b/y.so".into());
        let files = home.with_new(&names);
        (home, files)
    }

    /// Every move there is: two for each of the three files that were there, one for
    /// the new one.
    const MOVES: usize = 7;

    /// An exchange that ends after `moves` of them, as by a power cut: none follows,
    /// not back either.
    fn cut_off(home: &Home, files: &[New], moves: usize) {
        let mut made = 0;
        let mut mover = |a: &Path, b: &Path| {
            if made == moves {
                return Err(io::Error::other("no power"));
            }
            made += 1;
            std::fs::rename(a, b)
        };
        let done = exchange(&home.0, &home.place().beside(), files, &mut mover);
        assert_eq!(done.is_ok(), moves == MOVES);
        assert_eq!(made, moves);
    }

    /// Ended between any two moves, the version before is whole again; after the last
    /// one the new version is.
    #[test]
    fn an_exchange_that_was_cut_off_is_made_whole() {
        for moves in 0..=MOVES {
            let (home, files) = prepared();
            let before = home.files();
            cut_off(&home, &files, moves);
            assert_eq!(home.place().empty(), Ok(()), "after {moves}");
            assert!(!home.place().beside().exists());
            let now = home.files();
            match moves == MOVES {
                true => assert!(now.values().all(|t| t.ends_with(" new"))),
                false => assert_eq!(now, before, "after {moves}"),
            }
        }
    }

    /// Going back can be cut off as well: some files are back, one of them is away.
    #[test]
    fn going_back_goes_on_where_it_was_cut_off() {
        let (home, files) = prepared();
        let before = home.files();
        cut_off(&home, &files, MOVES - 1);
        let beside = home.place().beside();
        let (first, second) = (&files[1].name, &files[2].name);
        let away = |part: &str, name: &str| beside.join(part).join(name);
        std::fs::rename(home.0.join(first), away(NEW, first)).unwrap();
        std::fs::rename(away(OLD, first), home.0.join(first)).unwrap();
        std::fs::rename(home.0.join(second), away(NEW, second)).unwrap();
        assert_eq!(home.place().empty(), Ok(()));
        assert_eq!(home.files(), before);
    }

    /// The new version has come up, and the list was left behind.
    #[test]
    fn a_version_that_has_come_up_is_not_taken_back() {
        let (home, files) = prepared();
        cut_off(&home, &files, MOVES);
        let beside = home.place().beside();
        std::fs::write(beside.join(ALIVE), "").unwrap();
        // Also when a new file is gone since: it is nothing to go back for.
        std::fs::remove_file(home.0.join(&files[0].name)).unwrap();
        assert_eq!(home.place().empty(), Ok(()));
        assert!(home.files().values().all(|t| t.ends_with(" new")));
    }

    #[test]
    fn a_file_that_was_changed_after_the_check_is_not_put_in_place() {
        for which in 0..4 {
            let (home, files) = prepared();
            let before = home.files();
            let changed = home.place().beside().join(NEW).join(&files[which].name);
            std::fs::write(changed, "half of i").unwrap();
            let mut real = |a: &Path, b: &Path| std::fs::rename(a, b);
            let done = exchange(&home.0, &home.place().beside(), &files, &mut real);
            let named = |t: &str| t.contains(&files[which].name) && t.contains("checked");
            assert!(matches!(done, Err(Why::Exchange(t)) if named(&t)));
            assert_eq!(home.files(), before);
        }
    }

    #[test]
    fn the_new_files_stand_in_the_place_of_the_old_ones() {
        let (home, names) = prepared();
        let before = home.files();
        let beside = home.place().beside();
        let mut real = |a: &Path, b: &Path| std::fs::rename(a, b);
        let swap = exchange(&home.0, &beside, &names, &mut real).unwrap();
        let now = home.files();
        assert_eq!(now.len(), names.len());
        assert!(now
            .iter()
            .all(|(name, text)| *text == format!("{name} new")));
        assert_eq!(swap.undo(&mut real), Ok(()));
        assert_eq!(home.files(), before);
    }

    /// Every move fails once, and nothing has changed after it.
    #[test]
    fn a_step_that_fails_leaves_everything_as_it_was() {
        let mut fails = 0;
        loop {
            let (home, names) = prepared();
            let before = home.files();
            let mut count = 0;
            let mut mover = |a: &Path, b: &Path| {
                count += 1;
                match count == fails + 1 {
                    true => Err(io::Error::other("held")),
                    false => std::fs::rename(a, b),
                }
            };
            let done = exchange(&home.0, &home.place().beside(), &names, &mut mover);
            if done.is_ok() {
                break;
            }
            assert!(matches!(done, Err(Why::Exchange(t)) if t.contains("held")));
            assert_eq!(home.files(), before, "after move {fails}");
            fails += 1;
        }
        assert_eq!(fails, MOVES);
    }

    #[test]
    fn what_cannot_go_back_is_named_with_its_place() {
        let (home, names) = prepared();
        let mut count = 0;
        let mut mover = |a: &Path, b: &Path| {
            count += 1;
            // The fourth move and the first one back.
            match count == 4 || count == 5 {
                true => Err(io::Error::other("held")),
                false => std::fs::rename(a, b),
            }
        };
        let done = exchange(&home.0, &home.place().beside(), &names, &mut mover);
        let Err(Why::Exchange(text)) = done else {
            panic!("it cannot have worked");
        };
        assert!(text.contains("belongs at"), "{text}");
    }
}
