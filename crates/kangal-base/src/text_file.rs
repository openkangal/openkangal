// SPDX-License-Identifier: AGPL-3.0-or-later
//! Text read from a file.

/// `text` without the UTF-8 byte order mark some editors put in front of
/// a file. Every reader of a JSON text (documents of each kind, recovery
/// records, journals, the stored settings) takes its text through here.
pub fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}
