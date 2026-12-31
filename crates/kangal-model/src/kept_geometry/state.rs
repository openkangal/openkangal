// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which saved state of a document results belong to
//! (docs/design/kept-geometry.md, "An earlier version of the program").
//!
//! A content key is made from the definition as this program holds it: a
//! version that adds a value to a feature gives it another key. What does
//! not change is the file. So results also carry a digest of the file they
//! were saved with, and a file opened again with that digest takes them
//! feature by feature, whatever their keys are.

use kangal_kernel::stored::bytes::checksum;
use serde_json::Value;

/// The digest of the document in `text`, a part file: of what it holds, not
/// of its layout, name or the time it was saved. `None` when it is none.
pub fn of_text(text: &str) -> Option<u64> {
    let mut file: Value = serde_json::from_str(crate::format::without_bom(text)).ok()?;
    let mut document = file.get_mut("document")?.take();
    // The file may be renamed.
    document.as_object_mut()?.remove("name");
    let held = serde_json::to_string(&document).ok()?;
    Some(checksum(held.as_bytes()))
}

/// Where the results of the document at `location` are kept beside it.
pub fn beside(location: &str) -> String {
    let own = format!(".{}", crate::format::EXTENSION);
    let stem = location.strip_suffix(own.as_str()).unwrap_or(location);
    format!("{stem}.{EXTENSION}")
}

/// The extension of the files.
pub const EXTENSION: &str = crate::name::ending::GEOMETRY;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digest_is_of_what_the_part_holds() {
        let part = |name: &str, saved: &str, length: f64| {
            format!(
                r#"{{"format":"x","version":3,"saved":"{saved}",
                    "document":{{"name":"{name}","features":[{{"length":{length}}}]}}}}"#
            )
        };
        let first = of_text(&part("a", "today", 10.5)).unwrap();
        // Another name, time and line ends: the same part.
        let same = part("b", "tomorrow", 10.5).replace('\n', "\r\n");
        assert_eq!(of_text(&same), Some(first));
        assert_ne!(of_text(&part("a", "today", 10.25)), Some(first));
        assert_eq!(of_text("no part"), None);
        assert_eq!(of_text("{}"), None);
    }

    #[test]
    fn the_results_lie_beside_the_part() {
        assert_eq!(beside("C:\\a\\Blade.kpart"), "C:\\a\\Blade.kgeom");
        assert_eq!(beside("/a/b.c.kpart"), "/a/b.c.kgeom");
    }
}
