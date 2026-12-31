// SPDX-License-Identifier: AGPL-3.0-or-later
//! The running library for each system, as it lies beside the program. It is
//! built once for each when the program is packed (docs/RELEASING.md); no
//! compiler is needed where a model is given out.
//!
//! ```text
//! given-out/<system>/<library>    each system by its name in 3.0
//! given-out/notices/<file>        goes into every package too
//! ```

use crate::platform::{self, SYSTEMS};
use kangal_given_out::MARK;
use std::path::Path;

/// The folder beside the program.
const FOLDER: &str = "given-out";
const NOTICES: &str = "notices";
/// The library as the compiler names it, without what a system adds.
const NAME: &str = "kangal_given_out";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    /// The name of the system in 3.0, one of [`SYSTEMS`].
    pub system: &'static str,
    pub content: Vec<u8>,
}

/// What there is to give out with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kit {
    pub libraries: Vec<Library>,
    /// More notices, by the names of their files.
    pub notices: Vec<(String, Vec<u8>)>,
}

/// The name of the library as it is built for `system`.
fn file_name(system: &str) -> String {
    let ending = platform::ending(system);
    let before = if ending == ".dll" { "" } else { "lib" };
    format!("{before}{NAME}{ending}")
}

/// Is it our library, and one that reads the data as it is written now?
fn is_ours(content: &[u8]) -> bool {
    content.windows(MARK.len()).any(|w| w == MARK.as_bytes())
}

impl Kit {
    /// What lies beside the running program. In a browser there is nothing.
    pub fn at_hand() -> Kit {
        let program = std::env::current_exe().ok();
        let folder = program.as_deref().and_then(Path::parent);
        folder.map_or_else(Kit::default, Kit::beside)
    }

    /// What lies in `folder`, where a program is. While the program is being
    /// developed that is the library for this computer alone, where the
    /// compiler puts it.
    pub fn beside(folder: &Path) -> Kit {
        let own = folder.join(FOLDER);
        let mut out = Kit::default();
        for (system, os, processor) in SYSTEMS {
            let name = file_name(system);
            let mut places = vec![own.join(system).join(&name)];
            if (os, processor) == (std::env::consts::OS, std::env::consts::ARCH) {
                places.push(folder.join(&name));
                places.push(folder.join("deps").join(&name));
            }
            let mut found = places.iter().filter_map(|p| std::fs::read(p).ok());
            if let Some(content) = found.find(|c| is_ours(c)) {
                out.libraries.push(Library { system, content });
            }
        }
        let notices = std::fs::read_dir(own.join(NOTICES)).into_iter().flatten();
        for entry in notices.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Ok(content) = std::fs::read(entry.path()) {
                out.notices.push((name, content));
            }
        }
        out.notices.sort();
        out
    }

    pub fn systems(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.libraries.iter().map(|l| l.system)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_libraries_are_found() {
        let folder = std::env::temp_dir().join(format!("given-out-kit-{}", std::process::id()));
        let own = folder.join("given-out");
        for dir in ["x86_64-linux", "aarch64-darwin", "notices"] {
            std::fs::create_dir_all(own.join(dir)).unwrap();
        }
        let ours = format!("...{MARK}...");
        std::fs::write(own.join("x86_64-linux/libkangal_given_out.so"), &ours).unwrap();
        std::fs::write(
            own.join("aarch64-darwin/libkangal_given_out.dylib"),
            "another",
        )
        .unwrap();
        std::fs::write(own.join("notices/a.txt"), "a").unwrap();
        let kit = Kit::beside(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(kit.systems().collect::<Vec<_>>(), ["x86_64-linux"]);
        assert_eq!(kit.libraries[0].content, ours.into_bytes());
        assert_eq!(kit.notices, [("a.txt".to_owned(), b"a".to_vec())]);
        assert_eq!(file_name("x86_64-windows"), "kangal_given_out.dll");
    }
}
