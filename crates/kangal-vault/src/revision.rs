// SPDX-License-Identifier: AGPL-3.0-or-later
//! Revision labels: revision letters start at `A` and skip `I`, `O`, `Q`, `S`, `X` and `Z`, which read as
//! digits or as each other; after `Y` comes `AA`, then `AB`, and so on. A full label joins the revision and
//! the iteration with a dot: `B.3`. A vault uses these; the modeller only keeps the label it finds in the
//! file envelope.

/// The letters a revision may use, in order.
pub const LETTERS: [char; 20] = [
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'J', 'K', 'L', 'M', 'N', 'P', 'R', 'T', 'U', 'V', 'W',
    'Y',
];

/// The revision letters of number `n`, counted from 1: `A` is 1, `Y` is 20,
/// `AA` is 21. `None` for 0.
pub fn letters(n: u32) -> Option<String> {
    if n == 0 {
        return None;
    }
    let base = LETTERS.len() as u32;
    let mut n = n - 1;
    let mut out = Vec::new();
    loop {
        out.push(LETTERS[(n % base) as usize]);
        if n < base {
            break;
        }
        n = n / base - 1;
    }
    Some(out.iter().rev().collect())
}

/// The number of revision letters `text` (`A` is 1); `None` when it holds a
/// letter a revision never uses or is empty.
pub fn number(text: &str) -> Option<u32> {
    if text.is_empty() {
        return None;
    }
    let base = LETTERS.len() as u32;
    let mut n: u32 = 0;
    for c in text.chars() {
        let d = LETTERS.iter().position(|l| *l == c)? as u32 + 1;
        n = n.checked_mul(base)?.checked_add(d)?;
    }
    Some(n)
}

/// The revision after `text`; `None` when `text` is not a revision.
pub fn next(text: &str) -> Option<String> {
    letters(number(text)?.checked_add(1)?)
}

/// `B.3` from its parts.
pub fn label(revision: &str, iteration: u32) -> String {
    format!("{revision}.{iteration}")
}

/// A label split into the revision and the iteration (`B.3` is `("B", 3)`);
/// `None` when it is not of that form.
pub fn split(label: &str) -> Option<(&str, u32)> {
    let (revision, iteration) = label.split_once('.')?;
    number(revision)?;
    Some((revision, iteration.parse().ok().filter(|n| *n > 0)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_skip_the_ones_that_read_as_digits_and_roll_over_after_y() {
        let first: Vec<String> = (1..=20).map(|n| letters(n).unwrap()).collect();
        assert_eq!(first.join(""), "ABCDEFGHJKLMNPRTUVWY");
        for skipped in ['I', 'O', 'Q', 'S', 'X', 'Z'] {
            assert!(!first.join("").contains(skipped));
        }
        assert_eq!(letters(21).as_deref(), Some("AA"));
        assert_eq!(letters(22).as_deref(), Some("AB"));
        assert_eq!(letters(40).as_deref(), Some("AY"));
        assert_eq!(letters(41).as_deref(), Some("BA"));
        assert_eq!(letters(0), None);
    }

    #[test]
    fn number_and_letters_are_inverse_and_next_steps_one() {
        for n in 1..2000 {
            assert_eq!(number(&letters(n).unwrap()), Some(n));
        }
        assert_eq!(next("H").as_deref(), Some("J"));
        assert_eq!(next("W").as_deref(), Some("Y"));
        assert_eq!(next("Y").as_deref(), Some("AA"));
        assert_eq!(next("AY").as_deref(), Some("BA"));
        assert_eq!(next("I"), None);
        assert_eq!(next(""), None);
    }

    #[test]
    fn labels_join_and_split() {
        assert_eq!(label("B", 3), "B.3");
        assert_eq!(split("B.3"), Some(("B", 3)));
        assert_eq!(split("AA.12"), Some(("AA", 12)));
        assert_eq!(split("B"), None);
        assert_eq!(split("I.1"), None);
        assert_eq!(split("B.0"), None);
    }
}
