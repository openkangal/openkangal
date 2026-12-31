// SPDX-License-Identifier: AGPL-3.0-or-later
//! Choices of a form that depend on what the program can compute: the dialog
//! shows only those something stands behind. The file knows them all, so that
//! it does not change when one is added.

use crate::engines::adjoint;
use std::sync::OnceLock;

/// The rows with such a choice, and what is offered of it by name.
static LIMITED: &[(&str, fn(&str) -> bool)] = &[
    ("f_ana_adjoint_result", adjoint::is_offered),
    ("f_ana_adjoint_second", adjoint::is_offered),
];

/// A choice as the dialog shows it.
struct Offer {
    keys: Vec<&'static str>,
    /// The place of each in the whole list.
    places: Vec<usize>,
}

/// One for each of [`LIMITED`]; a form has its lists for as long as the
/// program runs.
static OFFERS: [OnceLock<Offer>; 2] = [const { OnceLock::new() }; 2];

fn offer(row: &str, ids: &[&'static str], keys: &[&'static str]) -> Option<&'static Offer> {
    let n = LIMITED.iter().position(|(key, _)| *key == row)?;
    let is_offered = LIMITED[n].1;
    Some(OFFERS[n].get_or_init(|| {
        let places: Vec<usize> = (0..ids.len()).filter(|i| is_offered(ids[*i])).collect();
        Offer {
            keys: places.iter().map(|i| keys[*i]).collect(),
            places,
        }
    }))
}

/// The words of row `row` and which of them is chosen, when `chosen` is of the
/// whole list. A file can have one that is not offered here: then all stand
/// there.
pub(super) fn shown(
    row: &str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
    chosen: usize,
) -> (&'static [&'static str], usize) {
    let own = offer(row, ids, keys);
    let at = own.and_then(|o| Some((o, o.places.iter().position(|p| *p == chosen)?)));
    at.map_or((keys, chosen), |(o, at)| (o.keys.as_slice(), at))
}

/// The place in the whole list of what is chosen as `selected` of `options`,
/// which [`shown`] gave.
pub(super) fn chosen(
    row: &str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
    options: &[&str],
    selected: usize,
) -> usize {
    let own = offer(row, ids, keys).filter(|o| o.keys == options);
    own.and_then(|o| o.places.get(selected).copied())
        .unwrap_or(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Takes, ADJOINT};

    #[test]
    fn only_what_an_engine_follows_stands_in_the_list() {
        let row = ADJOINT.settings.iter().find(|s| s.id == "result").unwrap();
        let Takes::Choice { ids, keys, .. } = row.takes else {
            panic!("no choice");
        };
        let (options, at) = shown(row.key, ids, keys, 0);
        assert_eq!(at, 0);
        assert!(options.contains(&"ana_adjoint_stress"));
        assert!(options.contains(&"ana_adjoint_mass"));
        for (n, id) in ids.iter().enumerate() {
            let offered = adjoint::is_offered(id);
            assert_eq!(options.contains(&keys[n]), offered, "{id}");
            // There and back; one not offered comes with the whole list.
            let (list, at) = shown(row.key, ids, keys, n);
            assert_eq!(
                list.len() == ids.len(),
                !offered || options.len() == ids.len()
            );
            assert_eq!(chosen(row.key, ids, keys, list, at), n);
        }
        // Another choice stands as it is.
        assert_eq!(shown("f_other", ids, keys, 5), (keys, 5));
    }
}
