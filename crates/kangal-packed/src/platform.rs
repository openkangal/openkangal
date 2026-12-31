// SPDX-License-Identifier: AGPL-3.0-or-later
//! The folders a package keeps its libraries in, one for each system.

use crate::description::Version;

/// The systems of the standard our library can be built for: the name of the
/// folder in 3.0, the system and the processor as Rust names them.
pub const SYSTEMS: [(&str, &str, &str); 6] = [
    ("x86_64-windows", "windows", "x86_64"),
    ("x86_64-linux", "linux", "x86_64"),
    ("x86_64-darwin", "macos", "x86_64"),
    ("aarch64-windows", "windows", "aarch64"),
    ("aarch64-linux", "linux", "aarch64"),
    ("aarch64-darwin", "macos", "aarch64"),
];

/// The folder for this computer; none: no package has a library for it.
pub fn here(version: Version) -> Option<&'static str> {
    of(version, std::env::consts::OS, std::env::consts::ARCH)
}

/// The folder for `system` on `processor`, both as Rust names them.
pub fn of(version: Version, system: &str, processor: &str) -> Option<&'static str> {
    Some(match (version, system, processor) {
        (Version::Two, "windows", "x86_64") => "win64",
        (Version::Two, "linux", "x86_64") => "linux64",
        (Version::Two, "macos", "x86_64") => "darwin64",
        (Version::Three, "windows", "x86_64") => "x86_64-windows",
        (Version::Three, "windows", "aarch64") => "aarch64-windows",
        (Version::Three, "linux", "x86_64") => "x86_64-linux",
        (Version::Three, "linux", "aarch64") => "aarch64-linux",
        (Version::Three, "macos", "x86_64") => "x86_64-darwin",
        (Version::Three, "macos", "aarch64") => "aarch64-darwin",
        _ => return None,
    })
}

/// The ending of a library in `folder`, with its dot.
pub fn ending(folder: &str) -> &'static str {
    if folder.contains("win") && !folder.contains("darwin") {
        ".dll"
    } else if folder.contains("darwin") {
        ".dylib"
    } else {
        ".so"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_systems_have_the_names_of_the_standard() {
        for (name, system, processor) in SYSTEMS {
            assert_eq!(of(Version::Three, system, processor), Some(name));
        }
    }

    #[test]
    fn each_system_has_its_folder_and_ending() {
        let two = |s, p| of(Version::Two, s, p);
        assert_eq!(two("windows", "x86_64"), Some("win64"));
        assert_eq!(two("macos", "aarch64"), None, "2.0 has no name for it");
        let three = of(Version::Three, "macos", "aarch64");
        assert_eq!(three, Some("aarch64-darwin"));
        assert_eq!(ending("win64"), ".dll");
        assert_eq!(ending("darwin64"), ".dylib");
        assert_eq!(ending("x86_64-darwin"), ".dylib");
        assert_eq!(ending("x86_64-windows"), ".dll");
        assert_eq!(ending("linux64"), ".so");
    }
}
