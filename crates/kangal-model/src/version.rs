// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program's version, named as ADR-0008 says, and the text of a problem
//! report.
//!
//! The Cargo version (`0.1.1`) is the one number of a release. [`display_name`]
//! is the one place that writes it for people, so the window title, the About
//! window, MCP and bug reports agree.
//!
//! The report ([`problem_report`]) holds only what the program itself is: its
//! version, the file format number, the operating system and architecture, and
//! whether this is the desktop or the web build. Nothing about the user, their
//! files or their documents, and the program sends nothing: the front end only
//! opens the new-issue page of [`ISSUES_NEW_URL`] in the browser.

use crate::doc::FORMAT_VERSION;
use crate::name::SHOWN;

/// The version number of this build (`0.1.1`), taken from the workspace.
pub const NUMBER: &str = env!("CARGO_PKG_VERSION");

pub use crate::name::{GUIDE_URL, ISSUES_NEW_URL};

/// The pieces of a version number: `0.2.1-rc.3` is major 0, minor 2, patch 1,
/// release candidate 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// The N of a `-rc.N` pre-release.
    pub rc: Option<u64>,
}

/// Splits a semantic version (`1.2.3` or `1.2.3-rc.4`). Other pre-release
/// suffixes are refused.
pub fn parse(version: &str) -> Option<Parts> {
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (version, None),
    };
    let mut numbers = core.split('.').map(|p| p.parse::<u64>().ok());
    let (major, minor, patch) = (numbers.next()??, numbers.next()??, numbers.next()??);
    if numbers.next().is_some() {
        return None;
    }
    let rc = match pre {
        None => None,
        Some(pre) => Some(pre.strip_prefix("rc.")?.parse::<u64>().ok()?),
    };
    Some(Parts {
        major,
        minor,
        patch,
        rc,
    })
}

/// A version as numbers that compare: a candidate comes before its release.
pub fn order(number: &str) -> Option<[u64; 4]> {
    let p = parse(number)?;
    Some([p.major, p.minor, p.patch, p.rc.unwrap_or(u64::MAX)])
}

/// Is version `number` later than this build? One that cannot be read is not.
pub fn is_newer(number: &str) -> bool {
    order(number).is_some_and(|n| order(NUMBER).is_some_and(|own| n > own))
}

/// The display name of a version: `OpenKangal 0.1.1`, with ` (rc N)` for a
/// release candidate. A version of another form is shown as it is.
pub fn display_name_of(version: &str) -> String {
    let rc = parse(version).and_then(|p| p.rc);
    match (rc, version.split_once('-')) {
        (Some(n), Some((number, _))) => format!("{SHOWN} {number} (rc {n})"),
        _ => format!("{SHOWN} {version}"),
    }
}

/// The display name of this build.
pub fn display_name() -> String {
    display_name_of(NUMBER)
}

/// The number of the stored file format (the document's own counter).
pub fn file_format() -> u32 {
    FORMAT_VERSION
}

/// Where the program runs: `desktop` or `web`.
pub fn front_end() -> &'static str {
    if cfg!(target_arch = "wasm32") {
        "web"
    } else {
        "desktop"
    }
}

/// The operating system and architecture, as Rust names them (`windows x86_64`).
/// In a browser the operating system is not known and shows as `web`.
pub fn system() -> String {
    if cfg!(target_arch = "wasm32") {
        "web (wasm32)".into()
    } else {
        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
    }
}

/// The text of a problem report: what this build is, and nothing else. The
/// user adds what they did and what happened.
pub fn problem_report() -> String {
    format!(
        "**Program:** {}\n**Version:** {}\n**File format:** {}\n**System:** {}\n**Front end:** {}\n\n\
         **What I did:**\n\n\n**What I expected:**\n\n\n**What happened:**\n\n",
        display_name(),
        NUMBER,
        file_format(),
        system(),
        front_end(),
    )
}

/// Percent-encodes a text for a URL query value (RFC 3986 unreserved
/// characters stay, everything else, including every byte of multi-byte
/// characters, becomes `%XX`).
pub fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The new-issue URL with the report filled in as the issue body.
pub fn problem_report_url() -> String {
    format!("{ISSUES_NEW_URL}?body={}", url_encode(&problem_report()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_adr_0008() {
        assert_eq!(display_name_of("0.1.1"), "OpenKangal 0.1.1");
        assert_eq!(display_name_of("1.0.0"), "OpenKangal 1.0.0");
        assert_eq!(display_name_of("0.2.1-rc.2"), "OpenKangal 0.2.1 (rc 2)");
    }

    #[test]
    fn a_later_version_is_told_from_an_earlier_one() {
        assert!(order("0.1.2-rc.1") < order("0.1.2") && order("0.1.9") < order("0.1.10"));
        assert!(is_newer("900.0.0") && !is_newer("0.0.1"));
        assert!(!is_newer(NUMBER) && !is_newer("latest"));
    }

    #[test]
    fn odd_versions_are_shown_as_they_are() {
        assert_eq!(display_name_of("0.2"), "OpenKangal 0.2");
        assert_eq!(display_name_of("0.2.0-beta"), "OpenKangal 0.2.0-beta");
        assert_eq!(display_name_of("a.b.c"), "OpenKangal a.b.c");
    }

    #[test]
    fn this_build_is_named_from_the_cargo_version() {
        assert!(parse(NUMBER).is_some(), "the Cargo version is semantic");
        assert!(display_name().starts_with("OpenKangal "));
        assert_eq!(file_format(), FORMAT_VERSION);
    }

    #[test]
    fn the_report_names_the_build_and_nothing_personal() {
        let text = problem_report();
        assert!(text.contains(&display_name()));
        assert!(text.contains(NUMBER));
        assert!(text.contains(&format!("**File format:** {FORMAT_VERSION}")));
        assert!(text.contains(front_end()));
        // No path, home directory or user name.
        for needle in ["\\", ":/", "/home", "/Users", "C:"] {
            assert!(!text.contains(needle), "{needle:?} in the report");
        }
        for var in ["USERNAME", "USER", "HOME", "USERPROFILE"] {
            if let Ok(value) = std::env::var(var) {
                if value.len() > 2 {
                    assert!(!text.contains(&value), "{var} in the report");
                }
            }
        }
    }

    #[test]
    fn the_url_is_encoded() {
        assert_eq!(url_encode("a b&c=d\n"), "a%20b%26c%3Dd%0A");
        assert_eq!(url_encode("é"), "%C3%A9");
        assert_eq!(url_encode("Az09-._~"), "Az09-._~");
        let url = problem_report_url();
        assert!(url.starts_with("https://github.com/openkangal/openkangal/issues/new?body="));
        let query = &url[url.find('?').unwrap() + 1..];
        assert!(query
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~%=".contains(&b)));
    }
}
