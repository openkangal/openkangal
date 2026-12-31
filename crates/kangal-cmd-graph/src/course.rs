// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the value of a block went over the designs, in one line under it.

/// How many values the line shows.
pub(crate) const COURSE: usize = 4;

/// A value of one design: its text, and of how many it is the first one.
pub(crate) type Said = Option<(String, usize)>;

/// `5 > 7.44`; of a list its first value, and once how many there are:
/// `81.2 > 79.5 (first of 6)`. A design that gave none is a `?` between the
/// others; where none gave any there is no line. `is_cut`: earlier ones are left
/// out. `first_of` is the text with `{}` for the count.
pub(crate) fn line(all: &[Said], is_cut: bool, first_of: &str) -> Option<String> {
    let count = all.iter().flatten().last()?.1;
    let one = |s: &Said| s.as_ref().map_or("?", |(text, _)| text.as_str()).to_owned();
    let mut out: Vec<String> = all.iter().map(one).collect();
    if is_cut {
        out.insert(0, "\u{2026}".to_owned());
    }
    let mut out = out.join(" > ");
    if count > 1 {
        out.push(' ');
        out.push_str(&first_of.replacen("{}", &count.to_string(), 1));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "(first of {})";

    fn said(text: &str, count: usize) -> Said {
        Some((text.to_owned(), count))
    }

    #[test]
    fn a_list_shows_its_first_value_and_how_many_there_are() {
        let one = [said("5", 1), said("7.44", 1)];
        assert_eq!(line(&one, false, TEXT).unwrap(), "5 > 7.44");
        assert_eq!(line(&one, true, TEXT).unwrap(), "\u{2026} > 5 > 7.44");
        let lists = [said("81.2", 6), None, said("79.5", 6)];
        let want = "81.2 > ? > 79.5 (first of 6)";
        assert_eq!(line(&lists, false, TEXT).unwrap(), want);
    }

    #[test]
    fn nothing_known_is_no_line() {
        assert_eq!(line(&[None, None, None], true, TEXT), None);
    }
}
