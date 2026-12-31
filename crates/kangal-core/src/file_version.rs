// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files of ours that another version of the program made
//! (docs/design/workspace.md, "A file of another version"). Such a file is
//! never written over: this version can neither show what is in it nor keep
//! it. One place says so for every front end, before it writes.

use crate::name::ending;
use serde::de::IgnoredAny;
use serde::Deserialize;
use serde_json::Value;

/// The files that name their format, with the version written here.
const FORMATS: [(&str, u64); 6] = [
    (crate::doc::FORMAT_NAME, crate::doc::FORMAT_VERSION as u64),
    (
        crate::product::FORMAT_NAME,
        crate::product::FORMAT_VERSION as u64,
    ),
    (
        crate::drawing::FORMAT_NAME,
        crate::drawing::FORMAT_VERSION as u64,
    ),
    (
        crate::analysis::FORMAT_NAME,
        crate::analysis::FORMAT_VERSION as u64,
    ),
    (
        crate::design_loop::FORMAT_NAME,
        crate::design_loop::FORMAT_VERSION as u64,
    ),
    (
        kangal_matdata::library::FORMAT,
        kangal_matdata::library::VERSION,
    ),
];

/// A file of ours in another version of its format than the one written here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherVersion {
    /// The program that made it: "OpenKangal 0.9.0".
    pub maker: String,
    /// The version of its format, and the one written here.
    pub format: u64,
    pub ours: u64,
}

impl OtherVersion {
    /// Why it is not written over, and what to do.
    pub fn refusal(&self) -> String {
        format!(
            "the file there was made by {} in version {} of its format, and this program writes \
             version {}; it stays as it is, save under another name",
            self.maker, self.format, self.ours
        )
    }
}

/// What tells the format and its version, wherever it stands in the file: the
/// members are written in the order of their names, the content among the
/// first. The rest is passed over and not kept.
#[derive(Deserialize)]
struct Head {
    #[serde(default)]
    format: Value,
    #[serde(default)]
    version: Value,
    #[serde(default)]
    written_by: Value,
    /// A shop has its version under the word of its format.
    #[serde(default)]
    kshop: Value,
    /// A file of blocks names no format.
    #[serde(default)]
    blocks: Option<IgnoredAny>,
}

impl Head {
    /// The version of the format in the file at `location`, and ours; `None`
    /// when it is not a file of ours.
    fn versions(&self, location: &str) -> Option<(u64, u64)> {
        if let Some(format) = self.format.as_str() {
            let ours = FORMATS.iter().find(|f| f.0 == format)?.1;
            return Some((self.version.as_u64()?, ours));
        }
        if let Some(version) = self.kshop.as_u64() {
            return Some((version, kangal_base::workshop::SHOP_VERSION));
        }
        // Other programs have files with "blocks" too: the ending decides.
        let end = location.rsplit('.').next().unwrap_or_default();
        let blocks = self.blocks.is_some() && end.eq_ignore_ascii_case(ending::BLOCKS);
        let ours = u64::from(crate::artisan_block_file::VERSION);
        blocks.then_some((self.version.as_u64()?, ours))
    }
}

/// Whether bytes that begin so can be a text of ours: any other file, however
/// large, need not be read.
pub fn may_be_text(start: &[u8]) -> bool {
    let start = start.strip_prefix(b"\xef\xbb\xbf").unwrap_or(start);
    start.trim_ascii_start().starts_with(b"{")
}

/// The version of the file at `location`, which holds `bytes`, when it is one
/// of ours that another version of the program made. `None`: it may be written
/// over as any file.
pub fn other_version(location: &str, bytes: &[u8]) -> Option<OtherVersion> {
    let ((format, ours), written_by) = match kangal_model::analysis_results::version_of(bytes) {
        Some(version) => {
            let ours = u64::from(kangal_model::analysis_results::VERSION);
            ((u64::from(version), ours), Value::Null)
        }
        None if may_be_text(bytes) => {
            let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
            let head: Head = serde_json::from_slice(text).ok()?;
            (head.versions(location)?, head.written_by)
        }
        None => return None,
    };
    (format != ours).then(|| OtherVersion {
        maker: crate::identity::maker(&written_by),
        format,
        ours,
    })
}

/// Under which other key the setting `stored` is kept before `new` takes the
/// place of `key`: a later version of the program wrote it, and may hold there
/// what this one does not know (materials of the user above all).
pub fn kept_aside(key: &str, stored: &str, new: &str) -> Option<String> {
    let version = |text: &str| {
        let text = may_be_text(text.as_bytes()).then(|| crate::format::without_bom(text))?;
        let head: Head = serde_json::from_str(text).ok()?;
        head.version.as_u64()
    };
    let later = version(stored).filter(|v| *v > version(new).unwrap_or(0))?;
    Some(format!("{key}.version{later}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(version: u64) -> String {
        // As it is written: the content before the version.
        format!(
            r#"{{"document": {{"version": 1, "name": "A"}}, "format": "kpart", "version": {version},
                "written_by": {{"application": "OpenKangal", "version": "9.8.7"}}}}"#
        )
    }

    #[test]
    fn a_file_of_another_version_names_the_program_that_made_it() {
        let found = other_version("a.kpart", part(7).as_bytes()).unwrap();
        assert_eq!(found.maker, "OpenKangal 9.8.7");
        assert_eq!((found.format, found.ours), (7, 1));
        let said = found.refusal();
        assert!(said.contains("OpenKangal 9.8.7") && said.contains("another name"));
        let marked = format!("\u{feff}\n{}", part(7));
        assert!(other_version("a.kpart", marked.as_bytes()).is_some());
        assert_eq!(other_version("a.kpart", part(1).as_bytes()), None);
    }

    #[test]
    fn every_kind_of_ours_is_known_and_no_other() {
        let made = |format: &str, version: u64| {
            format!(r#"{{"format": "{format}", "version": {version}}}"#)
        };
        let kinds = ending::DOCUMENTS
            .iter()
            .chain([&kangal_matdata::library::FORMAT]);
        for kind in kinds {
            assert!(
                other_version("a", made(kind, 99).as_bytes()).is_some(),
                "{kind}"
            );
            assert!(
                other_version("a", made(kind, 1).as_bytes()).is_none(),
                "{kind}"
            );
        }
        let shop = |version: u64| format!(r#"{{"{}": {version}, "values": {{}}}}"#, ending::SHOP);
        assert!(other_version("a", shop(2).as_bytes()).is_some());
        assert!(other_version("a", shop(1).as_bytes()).is_none());
        let blocks = br#"{"version": 2, "blocks": {}}"#;
        assert!(other_version("tube.kblocks", blocks).is_some());
        assert!(other_version("level.json", blocks).is_none());
        for foreign in [
            &br#"{"format": "other", "version": 9}"#[..],
            br#"[{"format": "kpart", "version": 9}]"#,
            br#"{"format": "kpart", "version": "9"}"#,
            br#"{"format": "kpart", "version": 9"#,
            b"solid block",
            b"",
        ] {
            assert_eq!(other_version("a.kpart", foreign), None);
        }
    }

    #[test]
    fn the_results_beside_an_analysis_have_a_version_too() {
        let head =
            |version: u32| [&crate::name::mark::RESULTS[..], &version.to_le_bytes()].concat();
        let ours = kangal_model::analysis_results::VERSION;
        assert_eq!(other_version("a.kresults", &head(ours)), None);
        let found = other_version("a.kresults", &head(ours + 1)).unwrap();
        assert!(found.maker.contains("another version"), "{}", found.maker);
    }

    #[test]
    fn a_setting_of_a_later_version_is_kept_aside() {
        let kept = |stored: &str| kept_aside("options", stored, r#"{"version": 1}"#);
        assert_eq!(
            kept(r#"{"version": 3}"#).as_deref(),
            Some("options.version3")
        );
        assert_eq!(kept(r#"{"version": 1, "a": 2}"#), None);
        assert_eq!(kept("damaged"), None);
        assert_eq!(kept(r#"{"known": []}"#), None);
    }
}
