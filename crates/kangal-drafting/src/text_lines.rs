// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines a note is written in (docs/design/drawing-sheets.md, "Notes"):
//! as typed, or broken at a width; a line that begins with a number or a dash
//! is an item of a list, and what does not fit on it goes on indented.

use kangal_exchange::export::sheet2d::text_width;

/// The indent of a list's further lines, in letter heights.
const INDENT: f64 = 2.0;

/// Does `line` begin with `1.`, `2)` or `-` and a space?
fn is_item(line: &str) -> bool {
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    match rest.len() < line.len() {
        true => rest.starts_with(". ") || rest.starts_with(") "),
        false => line.starts_with("- "),
    }
}

/// `word` in pieces that fit `width`, one letter each at least.
fn cut(word: &str, width: f64, h: f64) -> Vec<String> {
    let mut out = vec![String::new()];
    for c in word.chars() {
        let last = out.last_mut().expect("one piece at least");
        last.push(c);
        if last.chars().count() > 1 && text_width(last, h) > width {
            last.pop();
            out.push(c.to_string());
        }
    }
    out
}

/// The lines of `text` in letters of `h`, each with how far it is indented;
/// `width` 0: broken only where it was typed so.
pub fn lines(text: &str, width: f64, h: f64) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for typed in text.split('\n') {
        if width <= 0.0 || text_width(typed, h) <= width {
            out.push((0.0, typed.to_owned()));
            continue;
        }
        let further = if is_item(typed) { INDENT * h } else { 0.0 };
        let mut now = String::new();
        let mut indent = 0.0;
        for word in typed.split(' ') {
            let longer = match now.is_empty() {
                true => word.to_owned(),
                false => format!("{now} {word}"),
            };
            if text_width(&longer, h) <= width - indent {
                now = longer;
                continue;
            }
            if !now.is_empty() {
                out.push((indent, std::mem::take(&mut now)));
                indent = further.min(width / 2.0);
            }
            // A word wider than the line is broken at its edge.
            let mut pieces = cut(word, width - indent, h);
            now = pieces.pop().unwrap_or_default();
            for p in pieces {
                out.push((indent, p));
                indent = further.min(width / 2.0);
            }
        }
        out.push((indent, now));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_broken_at_its_width() {
        let text = "1. Remove all burrs and break the sharp edges\nPaint grey";
        let whole = lines(text, 0.0, 3.5);
        assert_eq!(whole.len(), 2);
        let broken = lines(text, 50.0, 3.5);
        assert!(broken.len() > 2);
        for (indent, l) in &broken {
            assert!(indent + text_width(l, 3.5) <= 50.0 + 1e-9, "{l}");
        }
        assert_eq!((broken[0].0, broken[1].0), (0.0, 7.0));
        assert_eq!(broken.last().unwrap(), &(0.0, "Paint grey".to_owned()));
        let words: Vec<&str> = broken.iter().flat_map(|l| l.1.split(' ')).collect();
        assert_eq!(words.join(" "), text.replace('\n', " "));
    }

    #[test]
    fn a_long_word_is_broken_at_the_edge() {
        let out = lines("WWWWWWWWWWWWWWWWWWWW", 20.0, 3.5);
        assert!(out.len() > 1);
        let all: String = out.iter().map(|l| l.1.as_str()).collect();
        assert_eq!(all.len(), 20);
    }
}
