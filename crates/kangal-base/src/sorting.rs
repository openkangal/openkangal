// SPDX-License-Identifier: AGPL-3.0-or-later
//! The order a reader sorts names and numbers in.

use std::cmp::Ordering;

/// `a` before `b` as a reader sorts them: letters without regard to case, a
/// run of digits by its value (`Bolt.2` before `Bolt.10`, `P-9` before
/// `P-10`).
pub fn by_name(a: &str, b: &str) -> Ordering {
    let number = |s: &str| {
        let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
        (s[..end].trim_start_matches('0').to_owned(), end)
    };
    let (mut x, mut y) = (a, b);
    loop {
        let (Some(c), Some(d)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        let (order, i, j) = if c.is_ascii_digit() && d.is_ascii_digit() {
            let ((n, i), (m, j)) = (number(x), number(y));
            (n.len().cmp(&m.len()).then_with(|| n.cmp(&m)), i, j)
        } else {
            let order = c.to_lowercase().cmp(d.to_lowercase());
            (order, c.len_utf8(), d.len_utf8())
        };
        if order != Ordering::Equal {
            return order;
        }
        (x, y) = (&x[i..], &y[j..]);
    }
}

/// [`by_name`], with what has no number after all that have one.
pub fn by_number(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => by_name(a, b),
        _ => a.is_none().cmp(&b.is_none()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_a_text_go_by_their_value() {
        let mut list = ["P-10", "p-9", "P-9", "P-100", "A-20"];
        list.sort_by(|a, b| by_name(a, b));
        assert_eq!(list, ["A-20", "P-9", "p-9", "P-10", "P-100"]);
        assert_eq!(by_number(None, Some("1")), Ordering::Greater);
        assert_eq!(by_number(None, None), Ordering::Equal);
    }
}
