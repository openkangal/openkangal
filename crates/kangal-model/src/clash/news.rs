// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is new in a check against the one before (docs/design/clash.md, "New
//! and known").

use super::{Conflict, Kind, Status};
use crate::product::ComponentId;
use serde::{Deserialize, Serialize};

/// How a conflict stands to the check before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Change {
    New,
    /// It does something else now.
    Kind,
    Worse,
    Less,
    /// As much as before, at another place.
    Place,
    /// This check says nothing of the pair: what was said is kept.
    Unknown,
    /// It was there and is no more.
    Gone,
    Same,
}

impl Change {
    /// The i18n key of its word; `Same` has none in the list.
    pub fn key(self) -> &'static str {
        match self {
            Change::New => "clash_new",
            Change::Kind => "clash_other_kind",
            Change::Worse => "clash_worse",
            Change::Less => "clash_less",
            Change::Place => "clash_moved",
            Change::Unknown => "clash_not_looked_at",
            Change::Gone => "clash_gone",
            Change::Same => "clash_same",
        }
    }

    /// Does what a person said of it still hold?
    fn keeps_word(self) -> bool {
        matches!(self, Change::Same | Change::Less | Change::Unknown)
    }
}

/// A value that changed by less is the same: this much, mm, or a tenth.
const SAME_VALUE: f64 = 0.05;
const SAME_SHARE: f64 = 0.1;

fn change(old: &Conflict, new: &Conflict) -> Change {
    let shares = |c: &Conflict| matches!(c.kind, Kind::Clash | Kind::Contact) && c.volume > 0.0;
    if old.kind != new.kind {
        // Near the limit between the two the same crossing is once called a
        // contact and once a clash.
        let near = (old.volume - new.volume).abs() <= SAME_SHARE * old.volume.max(new.volume);
        return match shares(old) && shares(new) && near {
            true => Change::Same,
            false => Change::Kind,
        };
    }
    // Less is worse, below zero as above it.
    let by = new.value - old.value;
    if by.abs() > SAME_VALUE.max(SAME_SHARE * old.value.abs()) {
        return if by < 0.0 {
            Change::Worse
        } else {
            Change::Less
        };
    }
    match (old.place, new.place) {
        // In the axes of the first part, which has to be the same one.
        (Some(a), Some(b))
            if old.a == new.a && a.distance(b) > (2.0 * new.value.abs()).max(1.0) =>
        {
            Change::Place
        }
        _ => Change::Same,
    }
}

/// Says of every conflict `now` how it stands to those `before`, and gives it
/// what was said of it: the comment always, the status while it is the same or
/// less, else as what it was. After them come the ones that are gone, and the
/// ones of pairs that were not `checked`, as they were.
pub fn compare(
    before: &[Conflict],
    now: &mut Vec<Conflict>,
    checked: &dyn Fn(ComponentId, ComponentId) -> bool,
) {
    let before: Vec<&Conflict> = before
        .iter()
        .filter(|c| c.change != Some(Change::Gone))
        .collect();
    let same = |x: &Conflict, y: &Conflict| (x.a, x.b) == (y.a, y.b) || (x.a, x.b) == (y.b, y.a);
    for c in now.iter_mut() {
        let Some(old) = before.iter().find(|o| same(o, c)) else {
            c.change = Some(Change::New);
            continue;
        };
        c.comment.clone_from(&old.comment);
        if c.kind == Kind::Unknown {
            // Cancelled: what was said stays.
            *c = Conflict {
                change: Some(Change::Unknown),
                ..(*old).clone()
            };
            continue;
        }
        let how = change(old, c);
        c.change = Some(how);
        if how.keeps_word() {
            (c.status, c.was) = (old.status, old.was);
        } else {
            let last = if old.status.is_open() {
                old.was
            } else {
                old.status
            };
            c.was = last;
        }
    }
    for old in before {
        if now.iter().any(|c| same(old, c)) {
            continue;
        }
        let how = match checked(old.a, old.b) {
            true => Change::Gone,
            false => Change::Unknown,
        };
        now.push(Conflict {
            change: Some(how),
            ..old.clone()
        });
    }
}

/// How many there are of each, in the order of [`Change`]; those with
/// nothing to compare to are left out.
pub fn counts(all: &[Conflict]) -> Vec<(Change, usize)> {
    let mut out: Vec<(Change, usize)> = Vec::new();
    for how in all.iter().filter_map(|c| c.change) {
        match out.iter_mut().find(|o| o.0 == how) {
            Some(o) => o.1 += 1,
            None => out.push((how, 1)),
        }
    }
    out.sort_unstable();
    out
}

/// Said of it before, and no longer so.
pub fn was(c: &Conflict) -> Option<Status> {
    (c.status.is_open() && !c.was.is_open()).then_some(c.was)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    fn row(a: u64, b: u64, kind: Kind, value: f64, x: f64) -> Conflict {
        Conflict {
            a,
            b,
            kind,
            value,
            place: Some(DVec3::new(x, 0.0, 0.0)),
            ..crate::clash::run::unknown()
        }
    }

    #[test]
    fn each_conflict_is_told_against_the_check_before() {
        let (a, b, c, d, e, f) = (1, 2, 3, 4, 5, 6);
        let mut before = vec![
            row(a, b, Kind::Clash, -0.60, 0.0),
            row(a, c, Kind::Clash, -1.0, 0.0),
            row(c, d, Kind::Contact, 0.0, 0.0),
            row(d, e, Kind::Clash, -2.0, 0.0),
            row(a, f, Kind::Clash, -1.0, 0.0),
        ];
        for c in &mut before {
            c.status = Status::Irrelevant;
        }
        let mut now = vec![
            row(b, a, Kind::Clash, -0.62, 0.2),
            row(a, c, Kind::Clash, -1.5, 0.0),
            row(c, d, Kind::Clash, -0.5, 0.0),
            row(b, e, Kind::Clash, -0.2, 0.0),
        ];
        // Part f is not there this time.
        compare(&before, &mut now, &|x, y| x != f && y != f);
        let got: Vec<_> = now.iter().map(|c| (c.change.unwrap(), c.status)).collect();
        let (open, irrelevant) = (Status::NotInspected, Status::Irrelevant);
        assert_eq!(
            got,
            [
                (Change::Same, irrelevant),
                (Change::Worse, open),
                (Change::Kind, open),
                (Change::New, open),
                (Change::Gone, irrelevant),
                (Change::Unknown, irrelevant),
            ]
        );
        assert_eq!(was(&now[1]), Some(irrelevant));
        assert_eq!(was(&now[0]), None);
        assert_eq!(counts(&now)[0], (Change::New, 1));
        // What is gone is not told twice.
        let mut again = vec![];
        compare(&now[4..5], &mut again, &|_, _| true);
        assert!(again.is_empty());
    }

    #[test]
    fn a_crossing_at_the_limit_does_not_flicker_and_another_place_is_told() {
        let of = |kind, value, volume, x| Conflict {
            volume,
            ..row(1, 2, kind, value, x)
        };
        let contact = of(Kind::Contact, 0.0, 100.0, 0.0);
        let clash = of(Kind::Clash, -0.401, 100.5, 0.0);
        assert_eq!(change(&contact, &clash), Change::Same);
        let near = of(Kind::Clash, -0.6, 10.0, 0.0);
        assert_eq!(
            change(&near, &of(Kind::Clash, -0.6, 10.0, 1.3)),
            Change::Place
        );
        assert_eq!(
            change(&near, &of(Kind::Clash, -0.6, 10.0, 1.1)),
            Change::Same
        );
    }
}
