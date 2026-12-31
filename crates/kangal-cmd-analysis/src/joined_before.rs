// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which connection of an analysis a newly found one is about, when it is
//! looked for again with another tolerance (docs/design/analysis-bodies.md,
//! "Finding"). A wider search takes more faces on a side, so the same faces
//! alone do not tell: a second connection stood beside the first then.

use crate::analysis::ItemId;

/// Which faces a connection joins, as numbers of bodies and faces: the
/// sides in one order.
pub(crate) type Key = [Vec<(ItemId, usize)>; 2];

pub(crate) fn key(mut sides: Key) -> Key {
    for s in &mut sides {
        s.sort_unstable();
        s.dedup();
    }
    sides.sort();
    sides
}

/// One that was there, with its faces.
pub(crate) struct Before {
    pub id: ItemId,
    pub key: Key,
    /// Nobody changed it since it was found, nor switched it off.
    pub untouched: bool,
}

/// What is to be done with a new one that has no connection of just its faces.
#[derive(Debug, PartialEq)]
pub(crate) enum Same {
    /// Nothing joins these faces yet.
    New,
    /// This one follows what was found.
    Follows(ItemId),
    /// The user set this one, on some of the faces: it stays as it is.
    Stays(ItemId),
}

/// Do both join a face of one side to a face of the other?
fn overlap(a: &Key, b: &Key) -> bool {
    let share = |a: &[_], b: &[_]| a.iter().any(|f| b.contains(f));
    (share(&a[0], &b[0]) && share(&a[1], &b[1])) || (share(&a[0], &b[1]) && share(&a[1], &b[0]))
}

/// Decision: one the user set goes before those nobody touched. Both would
/// otherwise join the same faces, each in its way.
pub(crate) fn same(before: &[Before], met: &[ItemId], new: &Key) -> Same {
    let on = |b: &&Before| overlap(&b.key, new);
    if let Some(b) = before.iter().filter(|b| !b.untouched).find(on) {
        return Same::Stays(b.id);
    }
    let mut free = before.iter().filter(|b| !met.contains(&b.id));
    match free.find(on) {
        Some(b) => Same::Follows(b.id),
        None => Same::New,
    }
}

/// Those nobody touched whose faces other connections, `now`, have taken over.
pub(crate) fn taken_over(before: &[Before], met: &[ItemId], now: &[Key]) -> Vec<ItemId> {
    let gone = before
        .iter()
        .filter(|b| b.untouched && !met.contains(&b.id));
    gone.filter(|b| now.iter().any(|k| overlap(&b.key, k)))
        .map(|b| b.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faces(one: &[usize], other: &[usize]) -> Key {
        let of = |body: u64, faces: &[usize]| faces.iter().map(|f| (body, *f)).collect();
        key([of(1, one), of(2, other)])
    }

    fn before(id: u64, key: Key, untouched: bool) -> Before {
        Before {
            id: id,
            key,
            untouched,
        }
    }

    #[test]
    fn a_wider_search_brings_the_old_one_up_to_date() {
        let old = [before(7, faces(&[3], &[4]), true)];
        let wide = faces(&[3, 5], &[4, 6]);
        assert_eq!(same(&old, &[], &wide), Same::Follows(7));
        // Joined on one side only it is another place.
        assert_eq!(same(&old, &[], &faces(&[3], &[6])), Same::New);
        // One that has its new connection already is not taken twice.
        assert_eq!(same(&old, &[7], &wide), Same::New);
    }

    #[test]
    fn what_the_user_set_stays_and_gets_none_beside_it() {
        let old = [
            before(7, faces(&[3], &[4]), true),
            before(8, faces(&[5], &[6]), false),
        ];
        let wide = faces(&[3, 5], &[4, 6]);
        assert_eq!(same(&old, &[], &wide), Same::Stays(8));
    }

    #[test]
    fn two_that_became_one_leave_one() {
        let old = [
            before(7, faces(&[3], &[4]), true),
            before(8, faces(&[5], &[6]), true),
            before(9, faces(&[9], &[9]), true),
        ];
        let wide = faces(&[3, 5], &[4, 6]);
        assert_eq!(taken_over(&old, &[7], &[wide]), [8]);
    }
}
