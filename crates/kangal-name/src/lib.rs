// SPDX-License-Identifier: AGPL-3.0-or-later
//! The name of the program, and everything that is made from it: programs,
//! file endings and format words, folders, log files, environment variables,
//! addresses. The code reads them from here, so that the name stands once.
//!
//! The macros are for places where a constant is put together from pieces
//! ([`concat!`], [`env!`]); everything else takes the constants. Words that a
//! derive wants as a literal (`#[serde(rename = ..)]`) and running texts (tool
//! help, messages) are the exception.
//!
//! No crate of ours stands below this one, and it reads nothing.

/// The name people see.
#[macro_export]
macro_rules! shown {
    () => {
        "OpenKangal"
    };
}

/// The name in files, programs and addresses.
#[macro_export]
macro_rules! word {
    () => {
        "openkangal"
    };
}

/// An environment variable of the program: `variable!("LOG")`.
#[macro_export]
macro_rules! variable {
    ($what:literal) => {
        concat!("OPENKANGAL_", $what)
    };
}

/// The media type of a kind of document: `media_type!("part")` (RFC 6838
/// vendor tree, JSON structured syntax).
#[macro_export]
macro_rules! media_type {
    ($kind:literal) => {
        concat!("application/vnd.", $crate::word!(), ".", $kind, "+json")
    };
}

/// The uniform type identifier of a kind of document on Apple platforms;
/// conforms to `public.json`.
#[macro_export]
macro_rules! type_identifier {
    ($kind:literal) => {
        concat!("org.", $crate::word!(), ".", $kind)
    };
}

/// The address of something an agent can read: `address!("guide")`.
#[macro_export]
macro_rules! address {
    ($what:literal) => {
        concat!($crate::word!(), "://", $what)
    };
}

/// The name people see.
pub const SHOWN: &str = shown!();
/// The name in files, programs and addresses: the window's program, the
/// folders of the program elsewhere than on Windows and macOS, the name of
/// the MCP server.
pub const WORD: &str = word!();
/// The folder of the program among those of the user or of the computer, on
/// Windows and macOS.
pub const FOLDER: &str = SHOWN;

/// The program without a window.
pub const MCP_PROGRAM: &str = concat!(word!(), "-mcp");
/// The program that computes a file and ends.
pub const RUN_PROGRAM: &str = concat!(word!(), "-run");
/// The log of the window's program.
pub const LOG_FILE: &str = concat!(word!(), ".log");
/// The log of the program without a window.
pub const MCP_LOG_FILE: &str = concat!(word!(), "-mcp.log");

/// The project's site, without a slash at the end. A setting of the program
/// replaces it (`kangal-core/src/site`).
pub const SITE: &str = concat!("https://", word!(), ".com");

/// The project's page: the field `repository` of the workspace.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// Where a problem is reported.
pub const ISSUES_NEW_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");
/// The guide for people.
pub const GUIDE_URL: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/blob/main/docs/guide/README.md"
);

/// The endings of the program's files, without the dot. For a document it is
/// also the word its member `format` holds.
pub mod ending {
    pub const PART: &str = "kpart";
    pub const PRODUCT: &str = "kproduct";
    pub const DRAWING: &str = "kdraw";
    pub const ANALYSIS: &str = "kanalysis";
    /// A design graph.
    pub const GRAPH: &str = "kgraph";
    /// The computed geometry of a part.
    pub const GEOMETRY: &str = "kgeom";
    /// The fields of the solutions of an analysis.
    pub const RESULTS: &str = "kresults";
    pub const JOURNAL: &str = "kjournal";
    pub const RECOVERY: &str = "krecovery";
    /// A library of materials.
    pub const MATERIALS: &str = "kmaterials";
    /// Blocks of the block editor.
    pub const BLOCKS: &str = "kblocks";
    /// The values and prices of a workshop.
    pub const SHOP: &str = "kshop";

    /// Those of documents.
    pub const DOCUMENTS: [&str; 5] = [PART, PRODUCT, DRAWING, ANALYSIS, GRAPH];
}

/// The first bytes of the files that are not text.
pub mod mark {
    pub const GEOMETRY: &[u8; 8] = b"KANGEOM\0";
    pub const RESULTS: &[u8; 8] = b"KANRESLT";
}

/// The words that tell what a JSON file or its first line is, with the
/// version as value.
pub mod key {
    pub const JOURNAL: &str = concat!(word!(), "_journal");
    pub const RECOVERY: &str = concat!(word!(), "_recovery");
    pub const SETTINGS: &str = concat!(word!(), "_settings");
    pub const BUG_REPORT: &str = concat!(word!(), "_bug_report");
    pub const PLUGIN: &str = concat!(word!(), "_plugin");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_made_from_the_one_name() {
        assert_eq!(SHOWN.to_lowercase(), WORD);
        assert_eq!(variable!("X").to_lowercase(), format!("{WORD}_x"));
        assert_eq!(
            media_type!("part"),
            format!("application/vnd.{WORD}.part+json")
        );
        assert_eq!(type_identifier!("part"), format!("org.{WORD}.part"));
        assert_eq!(address!("guide"), format!("{WORD}://guide"));
        assert_eq!(SITE, format!("https://{WORD}.com"));
    }

    #[test]
    fn the_endings_differ() {
        use ending::*;
        let all = [
            PART, PRODUCT, DRAWING, ANALYSIS, GRAPH, GEOMETRY, RESULTS, JOURNAL, RECOVERY,
            MATERIALS, BLOCKS, SHOP,
        ];
        for (i, a) in all.iter().enumerate() {
            assert!(all[i + 1..].iter().all(|b| a != b), "{a}");
            assert!(a.bytes().all(|b| b.is_ascii_lowercase()), "{a}");
        }
    }
}
