// SPDX-License-Identifier: AGPL-3.0-or-later
//! Full paths into the root folder an HTTP server keeps to (docs/design/
//! mcp.md, "Security"): compared by their text alone, so that a path outside
//! is refused without the system looking at it.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf, Prefix};

/// Names of one folder: on Windows capitals do not count.
fn same_name(a: &OsStr, b: &OsStr) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// `\\?\C:` is `C:`, `\\?\UNC\server\share` is `\\server\share`.
fn same_volume(a: Prefix, b: Prefix) -> bool {
    use Prefix::{Disk, VerbatimDisk, VerbatimUNC, UNC};
    match (a, b) {
        (Disk(a) | VerbatimDisk(a), Disk(b) | VerbatimDisk(b)) => a.eq_ignore_ascii_case(&b),
        (UNC(a, x) | VerbatimUNC(a, x), UNC(b, y) | VerbatimUNC(b, y)) => {
            same_name(a, b) && same_name(x, y)
        }
        _ => a == b,
    }
}

/// What of the full path `path` comes after `root`; `None` when it does not
/// begin with it. `..` in the rest stays for the caller to refuse.
pub(crate) fn below(path: &Path, root: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let mut rest = path.components();
    for r in root.components() {
        let same = match (rest.next()?, r) {
            (Component::Prefix(a), Component::Prefix(b)) => same_volume(a.kind(), b.kind()),
            (Component::Normal(a), Component::Normal(b)) => same_name(a, b),
            (a, b) => a == b,
        };
        if !same {
            return None;
        }
    }
    // Written anew, so that no name of a `\\?\` path holds a `/`.
    Some(PathBuf::from(rest.as_path().to_string_lossy().into_owned()))
}

/// `root` as a person writes it: without the `\\?\` the system puts before
/// a canonical path on Windows.
pub(crate) fn shown(root: &Path) -> String {
    let text = root.display().to_string();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned(),
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_full_path_is_told_by_its_folders_and_not_by_its_letters() {
        let below = |p: &str| below(Path::new(p), Path::new(r"\\?\C:\Work\Parts"));
        let rest = |p: &str| Some(PathBuf::from(p));
        assert_eq!(below(r"c:\work\parts\sub\a.kpart"), rest(r"sub\a.kpart"));
        assert_eq!(below("C:/Work/Parts/a.kpart"), rest("a.kpart"));
        assert_eq!(below(r"\\?\C:\Work\Parts\a"), rest("a"));
        for out in [
            r"C:\Work\Parts2\a",
            r"D:\Work\Parts\a",
            r"C:Work\Parts\a",
            r"\Work\Parts\a",
            r"\\server\Work\Parts\a",
            r"sub\a",
        ] {
            assert_eq!(below(out), None, "{out}");
        }
        assert_eq!(shown(Path::new(r"\\?\C:\Work")), r"C:\Work");
    }
}
