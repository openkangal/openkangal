// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the program lies, whether it may be exchanged there, and the folder beside
//! it in which that is prepared: `new/` with the new files, `old/` with those they
//! take the place of, `moving` with their names while they are exchanged, `alive` once
//! the new program has come up.
//!
//! It is beside the program and not among the temporary files, because a file is
//! moved whole only on the same disk.

use crate::hold::Held;
use crate::list::Package;
use crate::moving;
use crate::package::program;
use crate::Why;
use kangal_name::word;
use kangal_packed::archive::Archive;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The folder beside the program.
pub const BESIDE: &str = concat!(word!(), "-update");
pub const NEW: &str = "new";
pub const OLD: &str = "old";
pub const ALIVE: &str = "alive";

/// Folders whose programs belong to a package of the system: what is changed there
/// by hand is lost or breaks the package.
const OF_SYSTEM: [&str; 6] = [
    "/usr/",
    "/bin/",
    "/snap/",
    "/nix/",
    "/app/",
    "\\WindowsApps\\",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The folder of the program.
    pub folder: PathBuf,
    /// The program itself.
    pub program: PathBuf,
}

/// A file that waits in `new/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct New {
    /// Below the folder of the program, with `/`.
    pub name: String,
    /// Of its contents in the package that was checked, not of what the disk has.
    pub sha256: [u8; 32],
}

/// Is `path` there, also as a link that leads nowhere?
pub(crate) fn is_there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

impl Place {
    /// Around `file`, the program that runs now. None when somebody gave it
    /// another name: the new one would not take its place.
    pub fn of(file: &Path) -> Option<Place> {
        let name = file.file_name()?.to_str()?;
        (name == program(std::env::consts::EXE_SUFFIX)).then_some(())?;
        Some(Place {
            folder: file.parent()?.to_owned(),
            program: file.to_owned(),
        })
    }

    pub fn beside(&self) -> PathBuf {
        self.folder.join(BESIDE)
    }

    /// May the files here be exchanged, as far as that can be seen before? No
    /// rights are asked for: where they are missing the person takes the package
    /// by hand.
    pub fn check(&self) -> Result<(), Why> {
        let folder = self.folder.to_string_lossy();
        let of_system = |part: &&str| match part.starts_with('/') {
            true => format!("{folder}/").starts_with(*part),
            false => folder.contains(*part),
        };
        if OF_SYSTEM.iter().any(of_system) {
            return Err(Why::Managed);
        }
        let _held = self.hold()?;
        self.empty()?;
        self.make()?;
        self.empty()
    }

    /// Nobody else works on an update here while this is kept.
    pub fn hold(&self) -> Result<Held, Why> {
        Held::of(&self.folder)
    }

    fn make(&self) -> Result<(), Why> {
        for part in [NEW, OLD] {
            let folder = self.beside().join(part);
            std::fs::create_dir_all(folder).map_err(|e| Why::Folder(e.to_string()))?;
        }
        Ok(())
    }

    /// Takes the folder beside the program away, for one who holds it. An exchange
    /// that was cut off goes back first, unless its new version has come up.
    pub fn empty(&self) -> Result<(), Why> {
        let beside = self.beside();
        if !is_there(&beside) {
            return Ok(());
        }
        let back = match is_there(&beside.join(ALIVE)) {
            true => Ok(()),
            false => moving::put_back(&self.folder, &beside),
        };
        // The list goes first: what is left when this is cut off is only thrown away.
        let done = back
            .and_then(|()| moving::end(&beside))
            .and_then(|()| std::fs::remove_dir_all(&beside));
        done.map_err(|e| Why::Folder(e.to_string()))
    }

    /// Does a file still lie among the old ones?
    pub fn has_old_files(&self) -> bool {
        fn holds(folder: &Path) -> bool {
            let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
            let is_file = |e: std::fs::DirEntry| match e.file_type() {
                Ok(t) if t.is_dir() => holds(&e.path()),
                _ => true,
            };
            entries.into_iter().any(is_file)
        }
        holds(&self.beside().join(OLD))
    }

    /// Unpacks the files `names` of `archive` beside the program, for one who holds
    /// it, and gives them in that order.
    pub fn prepare(&self, archive: &Archive, names: &[String]) -> Result<Vec<New>, Why> {
        self.empty()?;
        self.make()?;
        let new = self.beside().join(NEW);
        let mut out = Vec::with_capacity(names.len());
        for name in names {
            let content = archive.content(name, crate::package::MOST);
            let content = content.map_err(|e| Why::Package(e.to_string()))?;
            let written = write_whole(&new, name, &content);
            written.map_err(|e| Why::Folder(format!("{name}: {e}")))?;
            out.push(New {
                name: name.clone(),
                sha256: Package::sum(&content),
            });
        }
        Ok(out)
    }
}

/// Writes a file and waits until the disk has it: a name can be there after a power
/// cut whose contents are not.
fn write_whole(folder: &Path, name: &str, content: &[u8]) -> io::Result<()> {
    let place = folder.join(name);
    let above = place.parent().unwrap_or(folder);
    std::fs::create_dir_all(above)?;
    let mut out = File::create(&place)?;
    out.write_all(content)?;
    #[cfg(unix)]
    if name == program(std::env::consts::EXE_SUFFIX) {
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(std::fs::Permissions::from_mode(0o755))?;
    }
    out.sync_all()?;
    moving::keep_entries(above);
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A folder with a program in it, gone at the end.
    pub(crate) struct Home(pub PathBuf);

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Home {
        pub(crate) fn new() -> Home {
            static COUNT: AtomicUsize = AtomicUsize::new(0);
            let n = COUNT.fetch_add(1, Ordering::Relaxed);
            let name = format!("kangal-update-{}-{n}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir_all(folder.join("given-out/a")).unwrap();
            let home = Home(folder);
            for name in Home::names() {
                std::fs::write(home.0.join(&name), format!("{name} old")).unwrap();
            }
            home
        }

        /// Lays a new version of `names` beside the program.
        pub(crate) fn with_new(&self, names: &[String]) -> Vec<New> {
            let new = self.place().beside().join(NEW);
            let lay = |name: &String| {
                let content = format!("{name} new");
                write_whole(&new, name, content.as_bytes()).unwrap();
                New {
                    name: name.clone(),
                    sha256: Package::sum(content.as_bytes()),
                }
            };
            names.iter().map(lay).collect()
        }

        /// The program, a text and a library.
        pub(crate) fn names() -> Vec<String> {
            let mut out = vec!["given-out/a/x.dll".to_owned(), "LICENSE".into()];
            out.push(program(std::env::consts::EXE_SUFFIX));
            out
        }

        pub(crate) fn place(&self) -> Place {
            let own = program(std::env::consts::EXE_SUFFIX);
            Place::of(&self.0.join(own)).unwrap()
        }

        /// Every file of the program with its contents, without what an update has
        /// beside them.
        pub(crate) fn files(&self) -> BTreeMap<String, String> {
            fn look(folder: &Path, before: &str, out: &mut BTreeMap<String, String>) {
                for entry in std::fs::read_dir(folder).unwrap() {
                    let entry = entry.unwrap();
                    let name = format!("{before}{}", entry.file_name().to_string_lossy());
                    if name == BESIDE || name == crate::hold::LOCK {
                        continue;
                    }
                    match entry.file_type().unwrap().is_dir() {
                        true => look(&entry.path(), &format!("{name}/"), out),
                        false => {
                            let text = std::fs::read_to_string(entry.path()).unwrap();
                            out.insert(name, text);
                        }
                    }
                }
            }
            let mut out = BTreeMap::new();
            look(&self.0, "", &mut out);
            out
        }
    }

    #[test]
    fn a_folder_that_can_be_written_is_left_as_it_was() {
        let home = Home::new();
        let before = home.files();
        assert_eq!(home.place().check(), Ok(()));
        assert!(!home.place().beside().exists());
        assert_eq!(home.files(), before);
    }

    #[test]
    fn a_program_of_the_system_or_with_another_name_is_not_exchanged() {
        let own = program(std::env::consts::EXE_SUFFIX);
        for folder in [
            "/usr/bin",
            "/snap/openkangal/1",
            "C:\\Program Files\\WindowsApps\\x",
        ] {
            let place = Place {
                folder: folder.into(),
                program: Path::new(folder).join(&own),
            };
            assert_eq!(place.check(), Err(Why::Managed), "{folder}");
        }
        assert_eq!(Place::of(Path::new("/home/a/my-program")), None);
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_told() {
        let home = Home::new();
        // A file stands where the folder of the new files has to be.
        std::fs::write(home.place().beside(), "x").unwrap();
        assert!(matches!(home.place().check(), Err(Why::Folder(_))));
    }
}
