// SPDX-License-Identifier: AGPL-3.0-or-later
//! Texts from the site as plain text (docs/design/site.md): short, and
//! without signs that make one text look like another.

use serde_json::Value;

/// `text` on one line, at most `most` characters.
pub(super) fn line(text: &str, most: usize) -> String {
    let text: String = lines(text, usize::MAX).replace('\n', " ");
    text.chars().take(most).collect()
}

/// `text` with its lines, at most `most` characters.
pub(super) fn lines(text: &str, most: usize) -> String {
    // Signs that turn the direction of writing.
    let turns = |c: &char| matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    let kept = text.trim().chars().filter(|c| !turns(c) && *c != '\r');
    let kept = kept.map(|c| if c.is_control() && c != '\n' { ' ' } else { c });
    kept.take(most).collect()
}

/// A time of the form `2027-02-01T09:00:00Z`; two of them compare as texts.
pub(super) fn time(v: &Value) -> Option<&str> {
    let t = v.as_str()?;
    let form = b"0000-00-00T00:00:00Z";
    let fits = |(b, f): (u8, &u8)| match f {
        b'0' => b.is_ascii_digit(),
        f => b == *f,
    };
    (t.len() == form.len() && t.bytes().zip(form).all(fits)).then_some(t)
}

/// The day of such a time: `2027-02-01`.
pub(super) fn day(v: &Value) -> Option<String> {
    time(v).map(|t| t[..10].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_that_deceive_are_left_out() {
        assert_eq!(line(" a\u{202E}b\r\nc\u{7} ", 9), "ab c ");
        assert_eq!(lines("a\r\nb\tc", 9), "a\nb c");
        assert_eq!(lines("éééé", 2), "éé");
    }

    #[test]
    fn a_day_is_read_only_of_a_whole_time() {
        assert_eq!(day(&"2027-02-01T09:00:00Z".into()).unwrap(), "2027-02-01");
        for odd in ["2027-02-01", "tomorrow", "2027-02-01T09:00:00+01"] {
            assert_eq!(day(&odd.into()), None, "{odd}");
        }
    }
}
