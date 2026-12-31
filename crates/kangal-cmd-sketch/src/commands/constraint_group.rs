// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constraints over three or more elements of a kind at once, for the
//! dialog of constraints: all lines equal, all circles concentric, every line
//! horizontal (docs/design/sketch-dimensions.md, "Several elements").
//!
//! A relation between two is made from the first element to each of the
//! others; one the sketch follows already is left out, so four sides of a
//! rectangle made equal do not over-constrain it.

use super::constraint::{class, Class};
use crate::auto_constraint;
use crate::sketch::{ConstraintId, ConstraintKind, Ref, Sketch};
use std::mem::discriminant;

/// What every element gets, or each has to the first.
#[derive(Clone, Copy)]
enum Relation {
    Each(fn(Ref) -> ConstraintKind),
    Between(fn(Ref, Ref) -> ConstraintKind),
}

pub(super) struct GroupRow {
    pub key: &'static str,
    relation: Relation,
    /// It holds now for all of them, by constraints of its kind.
    was: bool,
    pub wanted: bool,
}

fn relations(kind: Class) -> Vec<(&'static str, Relation)> {
    use ConstraintKind as K;
    use Relation::{Between, Each};
    let fix = Each(|geom| K::Fix {
        geom,
        values: Vec::new(),
    });
    let equal = Between(|a, b| K::Equal { a, b });
    let concentric = Between(|a, b| K::Concentric { a, b });
    match kind {
        Class::Point => vec![
            ("c_coincident", Between(|a, b| K::Coincident { a, b })),
            ("c_fix", fix),
        ],
        Class::Line => vec![
            ("c_equal", equal),
            (
                "c_parallel",
                Between(|a, b| K::Parallel {
                    a,
                    b,
                    reversed: false,
                }),
            ),
            ("c_horizontal", Each(|line| K::Horizontal { line })),
            ("c_vertical", Each(|line| K::Vertical { line })),
            ("c_fix", fix),
        ],
        Class::Circle => vec![
            ("c_equal", equal),
            ("c_concentric", concentric),
            ("c_fix", fix),
        ],
        Class::Ellipse => vec![("c_concentric", concentric), ("c_fix", fix)],
        Class::Spline => Vec::new(),
    }
}

/// The constraints of the kind of `like` that hold elements of `refs`, all
/// of them within it.
fn within(sketch: &Sketch, like: &ConstraintKind, refs: &[Ref]) -> Vec<(ConstraintId, Vec<Ref>)> {
    let kind = discriminant(like);
    let same = sketch.constraints.iter();
    same.filter(|c| discriminant(&c.kind) == kind)
        .map(|c| (c.id, c.kind.refs()))
        .filter(|(_, held)| held.iter().all(|r| refs.contains(r)))
        .collect()
}

/// Which of `refs` are held to the first by the constraints `of`, over any
/// number of steps.
fn reached(refs: &[Ref], of: &[(ConstraintId, Vec<Ref>)]) -> Vec<bool> {
    let mut there: Vec<bool> = (0..refs.len()).map(|k| k == 0).collect();
    loop {
        let known = |r: &Ref| refs.iter().zip(&there).any(|(x, on)| *on && x == r);
        let next: Vec<bool> = (refs.iter().zip(&there))
            .map(|(r, on)| {
                *on || (of.iter()).any(|(_, held)| held.contains(r) && held.iter().any(known))
            })
            .collect();
        if next == there {
            return there;
        }
        there = next;
    }
}

impl GroupRow {
    /// What fits three or more elements of one kind; axes and the origin have
    /// no size and stay where they are, so they are not for a group.
    pub fn offered(sketch: &Sketch, refs: &[Ref]) -> Vec<GroupRow> {
        let Some(kind) = refs.first().and_then(|r| class(sketch, r)) else {
            return Vec::new();
        };
        let same = |r: &Ref| r.element().is_some() && class(sketch, r) == Some(kind);
        if refs.len() < 3 || !refs.iter().all(same) {
            return Vec::new();
        }
        let row = |(key, relation)| {
            let was = Self::missing(sketch, relation, refs).is_empty();
            GroupRow {
                key,
                relation,
                was,
                wanted: was,
            }
        };
        relations(kind).into_iter().map(row).collect()
    }

    /// The constraints still to make for all of `refs`.
    fn missing(sketch: &Sketch, relation: Relation, refs: &[Ref]) -> Vec<ConstraintKind> {
        match relation {
            Relation::Each(make) => {
                let held = within(sketch, &make(refs[0]), refs);
                let free = |r: &&Ref| !held.iter().any(|(_, h)| h.contains(r));
                refs.iter().filter(free).map(|r| make(*r)).collect()
            }
            Relation::Between(make) => {
                let held = within(sketch, &make(refs[0], refs[1]), refs);
                let there = reached(refs, &held);
                let free = refs.iter().zip(there).filter(|(_, on)| !on);
                free.map(|(r, _)| make(refs[0], *r)).collect()
            }
        }
    }

    pub fn changes(&self) -> bool {
        self.was != self.wanted
    }

    /// Makes or removes what the tick asks for. Returns how many constraints
    /// were made or removed.
    pub fn apply(&self, sketch: &mut Sketch, refs: &[Ref]) -> usize {
        if !self.changes() {
            return 0;
        }
        if self.wanted {
            let missing = Self::missing(sketch, self.relation, refs);
            let made = missing
                .into_iter()
                .filter_map(|kind| auto_constraint::add(sketch, kind));
            return made.count();
        }
        let like = match self.relation {
            Relation::Each(make) => make(refs[0]),
            Relation::Between(make) => make(refs[0], refs[1]),
        };
        let held = within(sketch, &like, refs);
        for (id, _) in &held {
            sketch.unconstrain(*id);
        }
        held.len()
    }
}
