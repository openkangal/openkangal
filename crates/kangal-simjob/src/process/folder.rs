// SPDX-License-Identifier: AGPL-3.0-or-later
//! The private folder of one job, and the choice between sending data
//! through the pipe and through a file in that folder.
//! See `docs/design/simulation-jobs.md`.
//!
//! Only the two files of a job are ever removed, then the folder if it is
//! empty: a wrong path cannot cost anyone their files.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::message::{Payload, INLINE_BYTES};

const PREFIX: &str = "kangal-job-";
const INPUT: &str = "input.bin";
const OUTPUT: &str = "output.bin";

/// The age at which a folder left behind is removed: older than any
/// computation that may still run.
pub const OLD: Duration = Duration::from_secs(30 * 24 * 3600);

/// The largest input or output taken from a file.
const FILE_BYTES: u64 = 64 << 30;

/// Which of the two files of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Input,
    Output,
}

impl Which {
    fn name(self) -> &'static str {
        match self {
            Which::Input => INPUT,
            Which::Output => OUTPUT,
        }
    }
}

/// The folder of a job; removed when dropped.
#[derive(Debug)]
pub struct JobFolder {
    path: PathBuf,
}

impl JobFolder {
    /// Makes a new folder in `base` that only this user may open.
    pub fn create(base: &Path) -> io::Result<JobFolder> {
        let mut tries = 0;
        loop {
            // The random keys of the standard hash maps: enough for a name
            // that is not taken; a taken one is refused below.
            let random = RandomState::new().build_hasher().finish();
            let path = base.join(format!("{PREFIX}{}-{random:016x}", std::process::id()));
            match make_private(&path) {
                Ok(()) => return Ok(JobFolder { path }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 8 => tries += 1,
                Err(e) => return Err(e),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for JobFolder {
    fn drop(&mut self) {
        remove(&self.path);
    }
}

#[cfg(unix)]
fn make_private(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    fs::DirBuilder::new().mode(0o700).create(path)
}

/// The temporary folder of Windows belongs to the user already.
#[cfg(not(unix))]
fn make_private(path: &Path) -> io::Result<()> {
    fs::create_dir(path)
}

/// Is `name` one that the folder of a job has?
pub fn is_name(name: &str) -> bool {
    let rest = name.strip_prefix(PREFIX);
    rest.is_some_and(|r| r.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

/// Is `path` the folder of a job: named as one, and a folder itself, no
/// link to another?
pub fn is_job(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(is_name)
        && fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// Removes the folder of a job, if `path` is one. What cannot be removed
/// stays until [`remove_old`].
pub fn remove(path: &Path) {
    if is_job(path) {
        let _ = fs::remove_file(path.join(INPUT));
        let _ = fs::remove_file(path.join(OUTPUT));
        let _ = fs::remove_dir(path);
    }
}

/// Removes the job folders in `base` that are at least `age` old.
pub fn remove_old(base: &Path, age: Duration) {
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let old = entry
            // Of the entry itself, never of what a link leads to.
            .metadata()
            .ok()
            .filter(fs::Metadata::is_dir)
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|e| e >= age);
        if old {
            remove(&entry.path());
        }
    }
}

/// Gives `bytes` the way they travel: small ones inside the message, large
/// ones in the file `which` of `folder`.
pub fn store(folder: &Path, which: Which, bytes: Vec<u8>) -> io::Result<Payload> {
    if bytes.len() <= INLINE_BYTES {
        return Ok(Payload::Inline(bytes));
    }
    fs::write(folder.join(which.name()), &bytes)?;
    Ok(Payload::File(bytes.len() as u64))
}

/// Opens the file at `path` itself, never what a link there leads to: a worker
/// that was taken over could lay one to a file of the user, which it cannot
/// read and we could, and it would leave as the answer.
fn open_itself(path: &Path) -> io::Result<fs::File> {
    let mut how = fs::OpenOptions::new();
    how.read(true);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        // Nor does it wait at a pipe.
        how.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        how.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = how.open(path)?;
    let of = file.metadata()?;
    #[cfg(unix)]
    let has_one_name = std::os::unix::fs::MetadataExt::nlink(&of) == 1;
    #[cfg(not(unix))]
    let has_one_name = true;
    match of.is_file() && has_one_name {
        true => Ok(file),
        false => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a link or no file where the data should be",
        )),
    }
}

/// The bytes of a payload. The other side only says how long the file is,
/// never where.
pub fn load(folder: &Path, which: Which, payload: Payload) -> io::Result<Vec<u8>> {
    let length = match payload {
        Payload::Inline(bytes) => return Ok(bytes),
        Payload::File(length) => length,
    };
    let path = folder.join(which.name());
    let mut file = open_itself(&path)?;
    let found = file.metadata()?.len();
    if found != length || length > FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} has {found} bytes, not {length}", which.name()),
        ));
    }
    let mut bytes = Vec::new();
    // No more than was said, should it still grow.
    (&mut file).take(length).read_to_end(&mut bytes)?;
    drop(file);
    if bytes.len() as u64 != length {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    // Free the disk early; the folder goes with the job anyway.
    let _ = fs::remove_file(&path);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_data_goes_through_a_file_that_is_removed_with_the_folder() {
        let folder = JobFolder::create(&std::env::temp_dir()).unwrap();
        let path = folder.path().to_owned();
        let small = store(&path, Which::Input, vec![1; 10]).unwrap();
        assert_eq!(small, Payload::Inline(vec![1; 10]));

        let data: Vec<u8> = (0..INLINE_BYTES + 1).map(|i| i as u8).collect();
        let large = store(&path, Which::Output, data.clone()).unwrap();
        assert_eq!(large, Payload::File(data.len() as u64));
        assert!(load(&path, Which::Input, Payload::File(5)).is_err());
        assert!(load(&path, Which::Output, Payload::File(5)).is_err());
        assert_eq!(load(&path, Which::Output, large).unwrap(), data);

        store(&path, Which::Input, data).unwrap();
        drop(folder);
        assert!(!path.exists());
    }

    /// A link to a file of the user is not followed.
    #[cfg(unix)]
    #[test]
    fn a_link_is_no_answer() {
        let folder = JobFolder::create(&std::env::temp_dir()).unwrap();
        let outside = JobFolder::create(&std::env::temp_dir()).unwrap();
        let secret = outside.path().join(INPUT);
        fs::write(&secret, b"secret").unwrap();
        let own = folder.path().join(OUTPUT);
        std::os::unix::fs::symlink(&secret, &own).unwrap();
        assert!(load(folder.path(), Which::Output, Payload::File(6)).is_err());
        fs::remove_file(&own).unwrap();
        fs::hard_link(&secret, &own).unwrap();
        assert!(load(folder.path(), Which::Output, Payload::File(6)).is_err());
        fs::remove_file(&own).unwrap();
        fs::write(&own, b"answer").unwrap();
        let read = load(folder.path(), Which::Output, Payload::File(6));
        assert_eq!(read.unwrap(), b"answer");
    }

    #[test]
    fn only_folders_of_jobs_are_removed_and_never_foreign_files() {
        let base = JobFolder::create(&std::env::temp_dir()).unwrap();
        let foreign = base.path().join("results");
        fs::create_dir(&foreign).unwrap();
        remove(&foreign);
        assert!(foreign.is_dir());

        let left = JobFolder::create(base.path()).unwrap();
        let left_path = left.path().to_owned();
        std::mem::forget(left);
        fs::write(left_path.join(INPUT), b"x").unwrap();
        remove_old(base.path(), OLD);
        assert!(left_path.is_dir(), "a new folder may be in use");
        remove_old(base.path(), Duration::ZERO);
        assert!(!left_path.exists());
        assert!(foreign.is_dir());

        // A file nobody of us wrote keeps its folder.
        let kept = JobFolder::create(base.path()).unwrap();
        let note = kept.path().join("note.txt");
        fs::write(&note, b"mine").unwrap();
        let kept_path = kept.path().to_owned();
        drop(kept);
        assert!(note.is_file());

        // A worker works in the folder of a job and nowhere else.
        assert!(is_job(&kept_path));
        assert!(!is_job(&foreign));
        assert!(!is_job(&base.path().join("kangal-job-missing")));

        fs::remove_file(&note).unwrap();
        fs::remove_dir(&kept_path).unwrap();
        fs::remove_dir(&foreign).unwrap();
    }
}
