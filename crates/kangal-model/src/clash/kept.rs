// SPDX-License-Identifier: AGPL-3.0-or-later
//! The clash checks of a product, kept in its file (docs/design/
//! clash.md, "Kept results"): what was checked, the conflicts, and what the
//! user said of each. The shared solids are not kept: they are worked out
//! again when a row is looked at.

use super::rules::{Parts, Rule};
use super::{Change, Conflict, Kind, Scope, Status};
use crate::absent::Missed;
use crate::product::{ComponentId, Product};
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// A check and what it found.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeptCheck {
    /// Its number in the product, from `next_id`; 0 for the one check older
    /// files have.
    #[serde(default, skip_serializing_if = "is_none")]
    pub id: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub scope: Scope,
    /// The components of the two selections of the scope; a missing one is
    /// the product itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub one: Option<ComponentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub two: Option<ComponentId>,
    /// What is done with some of the pairs: the first that fits counts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
    /// A screw in its thread is told as a clash.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub as_drawn: bool,
    /// Hidden components are left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub without_hidden: bool,
    /// The parts as they were then (`clash::state_of`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub made_of: String,
    /// Clearance + Contact + Clash: up to this distance; absent: Contact +
    /// Clash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<KeptConflict>,
    /// The components that could not be checked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_checked: Vec<Missed>,
}

/// One conflict of a kept check.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptConflict {
    /// The parts, `product::part_id`.
    pub a: ComponentId,
    pub b: ComponentId,
    pub kind: Kind,
    pub value: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub volume: f64,
    /// How far off its lengths may be, mm; absent: it is exact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accuracy: Option<f64>,
    /// Not decided for want of time ([`Conflict::late`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub late: bool,
    #[serde(default, skip_serializing_if = "Status::is_open")]
    pub status: Status,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// The components from the top down to each part. A part keeps them when
    /// others come before it, which its number does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paths: Option<[Vec<ComponentId>; 2]>,
    /// The middle of what they share, in the axes of `a`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<[f64; 3]>,
    /// How it stood to the check before that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
    /// The status it had before it changed.
    #[serde(default, skip_serializing_if = "Status::is_open")]
    pub was: Status,
}

fn is_none(id: &u64) -> bool {
    *id == 0
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl KeptConflict {
    pub fn of(c: &Conflict, parts: &Parts) -> KeptConflict {
        let path = |c: ComponentId| Some(parts.get(&c)?.path.clone());
        KeptConflict {
            a: c.a,
            b: c.b,
            kind: c.kind,
            value: c.value,
            volume: c.volume,
            accuracy: c.accuracy,
            late: c.late,
            status: c.status,
            comment: c.comment.clone(),
            paths: path(c.a).zip(path(c.b)).map(|(a, b)| [a, b]),
            place: c.place.map(|p| p.to_array()),
            change: c.change,
            was: c.was,
        }
    }

    /// The conflict with the numbers its parts have now; `None` when one of
    /// them is gone.
    pub fn found(&self, parts: &Parts) -> Option<Conflict> {
        let there = |part: ComponentId, path: Option<&Vec<ComponentId>>| match path {
            Some(path) => {
                let own = parts.get(&part).is_some_and(|p| p.path == *path);
                let mut all = parts.iter();
                if own {
                    Some(part)
                } else {
                    all.find(|(_, p)| p.path == *path).map(|(part, _)| *part)
                }
            }
            None => parts.contains_key(&part).then_some(part),
        };
        let path = |i: usize| self.paths.as_ref().map(|p| &p[i]);
        Some(Conflict {
            a: there(self.a, path(0))?,
            b: there(self.b, path(1))?,
            ..self.conflict()
        })
    }

    pub fn conflict(&self) -> Conflict {
        Conflict {
            a: self.a,
            b: self.b,
            kind: self.kind,
            value: self.value,
            volume: self.volume,
            accuracy: self.accuracy,
            points: None,
            common: Vec::new(),
            late: self.late,
            status: self.status,
            comment: self.comment.clone(),
            place: self.place.map(DVec3::from_array),
            change: self.change,
            was: self.was,
        }
    }
}

/// The number of a check that is not kept yet.
pub const NEW_CHECK: u64 = u64::MAX;

impl Product {
    /// The checks kept with it.
    pub fn checks(&self) -> impl Iterator<Item = &KeptCheck> {
        self.clash.iter().chain(&self.more_checks)
    }

    /// Keeps `check` in the place of the one with its number, or as a new one
    /// when there is none ([`NEW_CHECK`]). Gives its number.
    pub fn keep_check(&mut self, mut check: KeptCheck) -> u64 {
        let mut all = self.clash.iter_mut().chain(&mut self.more_checks);
        if let Some(old) = all.find(|k| k.id == check.id) {
            let id = check.id;
            *old = check;
            return id;
        }
        check.id = 0;
        if self.clash.is_some() {
            check.id = self.next_id.max(1);
            self.next_id = check.id + 1;
        }
        let id = check.id;
        match self.clash {
            None => self.clash = Some(check),
            Some(_) => self.more_checks.push(check),
        }
        id
    }

    pub fn drop_check(&mut self, id: u64) {
        self.more_checks.retain(|k| k.id != id);
        if self.clash.as_ref().is_some_and(|k| k.id == id) {
            // A product with checks always has one there.
            self.clash = match self.more_checks.is_empty() {
                true => None,
                false => Some(self.more_checks.remove(0)),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conflict(a: u64, b: u64, kind: Kind) -> Conflict {
        KeptConflict {
            a,
            b,
            kind,
            value: 0.0,
            volume: 0.0,
            accuracy: None,
            late: false,
            status: Status::NotInspected,
            comment: String::new(),
            paths: None,
            place: None,
            change: None,
            was: Status::NotInspected,
        }
        .conflict()
    }

    /// A pair whose time was over is not called one that was cancelled, also
    /// when it is read again; an older file has only the latter.
    #[test]
    fn a_pair_out_of_time_is_kept_as_one() {
        let late = Conflict {
            late: true,
            ..conflict(1, 2, Kind::Unknown)
        };
        let kept = serde_json::to_string(&KeptConflict::of(&late, &Parts::new())).unwrap();
        let read: KeptConflict = serde_json::from_str(&kept).unwrap();
        assert_eq!(read.conflict().type_key(), "clash_kind_late");
        let old = kept.replace(",\"late\":true", "");
        assert_ne!(old, kept);
        let read: KeptConflict = serde_json::from_str(&old).unwrap();
        assert_eq!(read.conflict().type_key(), "clash_kind_unknown");
    }

    #[test]
    fn a_kept_check_reads_back() {
        let mut c = conflict(1, 2, Kind::Clash);
        (c.value, c.volume) = (-3.0, 12.5);
        let check = KeptCheck {
            name: "Screws".into(),
            scope: Scope::AgainstAll,
            clearance: Some(2.0),
            conflicts: vec![KeptConflict::of(&c, &Parts::new())],
            not_checked: vec![Missed {
                component: "Pin.1".into(),
                reason: "no file".into(),
            }],
            ..KeptCheck::default()
        };
        let text = serde_json::to_string(&check).unwrap();
        assert_eq!(serde_json::from_str::<KeptCheck>(&text).unwrap(), check);
        assert_eq!(check.conflicts[0].conflict(), c);
    }

    #[test]
    fn a_product_keeps_several_checks_and_parts_are_found_by_their_way() {
        let mut p = Product::new();
        let check = |name: &str| KeptCheck {
            name: name.into(),
            ..KeptCheck::default()
        };
        // The first one is where older files have theirs.
        assert_eq!(p.keep_check(check("All")), 0);
        let screws = p.keep_check(KeptCheck {
            id: NEW_CHECK,
            ..check("Screws")
        });
        assert_eq!(p.checks().count(), 2);
        p.keep_check(KeptCheck {
            id: screws,
            ..check("Bolts")
        });
        let names = |p: &Product| p.checks().map(|k| k.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&p), ["All", "Bolts"]);
        p.drop_check(0);
        assert_eq!(names(&p), ["Bolts"]);

        let about = |path: &[u64]| crate::clash::rules::About {
            path: path.to_vec(),
            ..Default::default()
        };
        let then = Parts::from([(1, about(&[1])), (2, about(&[2, 7]))]);
        let kept = KeptConflict::of(&conflict(1, 2, Kind::Clash), &then);
        // Another part of the sub-product comes before it.
        let now = Parts::from([(1, about(&[1])), (2, about(&[2, 9])), (5, about(&[2, 7]))]);
        let found = kept.found(&now).unwrap();
        assert_eq!((found.a, found.b), (1, 5));
        assert!(kept.found(&Parts::from([(1, about(&[1]))])).is_none());
    }
}
