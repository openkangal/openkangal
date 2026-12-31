// SPDX-License-Identifier: AGPL-3.0-or-later
//! Escaping of every text that comes from outside, for HTML, Markdown and CSV.
//! Design note: docs/design/analysis-report.md.

/// Characters no HTML or XML text may hold; line ends and tabs are allowed.
fn forbidden(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\t') || matches!(c, '\u{fffe}' | '\u{ffff}')
}

/// For text and quoted attributes, in HTML and in SVG.
pub(crate) fn html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().filter(|c| !forbidden(*c)) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// One line of Markdown, also inside a table cell. Line ends become spaces.
pub(crate) fn markdown(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\t' { ' ' } else { c })
        .filter(|c| !forbidden(*c))
        .collect();
    let flat = flat.trim();
    let mut out = String::with_capacity(flat.len());
    // At the start of a line these would make a list, a quote or a heading rule;
    // a point or bracket after digits only before a space (1.2 is a number).
    let digits = flat.len() - flat.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    for (i, c) in flat.char_indices() {
        let starts = (i == 0 && matches!(c, '-' | '+' | '='))
            || (digits > 0
                && i == digits
                && matches!(c, '.' | ')')
                && flat[i + 1..].chars().next().is_none_or(char::is_whitespace));
        let special = matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '|' | '~' | '&' | '$' | '!'
        );
        if starts || special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A text cell of a CSV file (RFC 4180). A text a spreadsheet would run as a formula gets a quote
/// mark in front.
pub(crate) fn csv(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !forbidden(*c)).collect();
    let formula = clean.trim_start().starts_with(['=', '+', '-', '@']);
    csv_plain(&if formula { format!("'{clean}") } else { clean })
}

/// A cell of a CSV file whose text this crate wrote itself.
pub(crate) fn csv_plain(clean: &str) -> String {
    let quoted = clean.contains([',', ';', '"', '\n']) || clean.trim() != clean;
    if quoted {
        format!("\"{}\"", clean.replace('"', "\"\""))
    } else {
        clean.to_string()
    }
}

/// Lower case letters, digits and hyphens, for an anchor or a file name.
pub(crate) fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}
