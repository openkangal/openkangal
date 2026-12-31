// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a feature's boolean changed (docs/design/features.md, "A feature
//! that changes nothing"). A pocket beside the part, a pad inside it, a copy
//! of a pattern that falls off the plate: all give the body they were given.
//! The feature is kept, for the part may change later, and says so in a
//! warning.
//!
//! It is read from the boolean's own history, so it costs nothing. The skin
//! of a changed body has a piece it had not before, which is a piece of the
//! tool's, or it has lost a face whole (a plug flush in its hole, a lump cut
//! off).

mod pieces;

use crate::body::{self, Body, Detail, Failure, Word};
use crate::doc::Document;
use glam::DVec3;
use kangal_kernel::boolean::{self, BooleanResult, History, Operand, Operation};
use kangal_kernel::brep::Solid;
use std::collections::BTreeSet;

/// What `a op b` made of `a`.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    /// Per face of `b`: is a piece of it in the skin of the result?
    tool: Vec<bool>,
    /// The faces of `a` of which nothing is left.
    lost: Vec<usize>,
}

impl Effect {
    fn read(history: &History, a: &Body, b: &Body) -> Effect {
        let (mut kept, mut tool) = (vec![false; a.faces.len()], vec![false; b.faces.len()]);
        for origin in &history.faces {
            for r in std::iter::once(&origin.source).chain(&origin.merged) {
                let seen = match r.operand {
                    Operand::A => &mut kept,
                    Operand::B => &mut tool,
                };
                if let Some(seen) = seen.get_mut(r.face) {
                    *seen = true;
                }
            }
        }
        let lost = (0..kept.len()).filter(|&f| !kept[f]).collect();
        Effect { tool, lost }
    }

    /// Is the result another body than `a`?
    pub fn any(&self) -> bool {
        !self.lost.is_empty() || self.tool.contains(&true)
    }

    /// A point in the middle of every face `before` lost.
    fn gone(&self, before: &Body) -> Vec<DVec3> {
        (self.lost.iter())
            .map(|&f| body::face_center(&before.solid, f))
            .collect()
    }
}

/// `a op b` with names, and what it made of `a`. `Ok(None)` when no
/// material is left.
pub fn combine(
    doc: &Document,
    op: Operation,
    a: &Body,
    b: &Body,
) -> Result<Option<(Body, Effect)>, Failure> {
    match boolean::boolean(op, &a.solid, &b.solid) {
        Ok(BooleanResult::Empty) => Ok(None),
        Ok(BooleanResult::Solid { solid, history }) => {
            let effect = Effect::read(&history, a, b);
            Ok(Some((body::from_history(solid, &history, a, b), effect)))
        }
        Err(e) => Err(body::failure(doc, &e, a, b)),
    }
}

/// [`combine`] for a feature with the tool `b`: when it changed nothing, or
/// some pieces of a cut (circles of one sketch, points of a hole) met no
/// material, `note` says so, unless it says something already.
pub fn noted(
    doc: &Document,
    op: Operation,
    a: &Body,
    b: &Body,
    note: &mut Option<Failure>,
) -> Result<Option<Body>, Failure> {
    Ok(combine(doc, op, a, b)?.map(|(body, effect)| {
        if note.is_none() {
            *note = match effect.any() {
                false => Some(nothing(op).into()),
                true if op == Operation::Subtract => idle_pieces(a, b, &effect),
                true => None,
            };
        }
        body
    }))
}

/// The warning of an operation that changed nothing.
fn nothing(op: Operation) -> &'static str {
    match op {
        Operation::Unite => "warn_adds_nothing",
        Operation::Subtract => "warn_removes_nothing",
        Operation::Intersect => "warn_intersects_nothing",
    }
}

/// The warning when some pieces of the cut `tool` met no material.
fn idle_pieces(before: &Body, tool: &Body, effect: &Effect) -> Option<Failure> {
    let all = pieces::of(&tool.solid);
    let gone = effect.gone(before);
    let works = |piece: &pieces::Piece| {
        piece
            .faces
            .iter()
            .any(|&f| effect.tool.get(f) == Some(&true))
            || holds(piece.room, &gone)
    };
    let idle = all.iter().filter(|piece| !works(piece)).count();
    (idle > 0).then(|| Failure {
        key: "warn_removes_partly",
        detail: Some(how_many(idle, all.len())),
    })
}

/// Does the box hold one of the points?
fn holds((lo, hi): (DVec3, DVec3), points: &[DVec3]) -> bool {
    let slack = DVec3::splat(1e-6 * (hi - lo).length() + 1e-6);
    (points.iter()).any(|p| p.cmpge(lo - slack).all() && p.cmple(hi + slack).all())
}

/// "90 of 99".
fn how_many(idle: usize, all: usize) -> Detail {
    Detail(vec![
        Word::Raw(format!("{idle} ")),
        Word::Key("copies_of"),
        Word::Raw(format!(" {all}")),
    ])
}

/// Which copies of a pattern changed the body, by their numbers.
#[derive(Default)]
pub struct Copies {
    worked: BTreeSet<u32>,
}

impl Copies {
    /// Copy `number` changed the body.
    pub fn mark(&mut self, number: u32) {
        self.worked.insert(number);
    }

    /// `tool`, made of copies, met `before` with `effect`. Its faces carry
    /// the number of their copy, also where several copies are one body.
    /// `each` gives the solid of every copy in the tool: a face of `before`
    /// that is gone was taken by those that hold it.
    pub fn met<'a>(
        &mut self,
        before: &Body,
        tool: &Body,
        effect: &Effect,
        each: impl Iterator<Item = (u32, &'a Solid)>,
    ) {
        let used = |f: usize| effect.tool.get(f) == Some(&true);
        let own = tool.faces.iter().copied().enumerate();
        for (_, name) in own.chain(tool.merged.iter().copied()).filter(|n| used(n.0)) {
            self.worked.extend(name.instance.map(|i| i.number));
        }
        let gone = effect.gone(before);
        if gone.is_empty() {
            return;
        }
        for (number, solid) in each {
            // Any doubt is a change.
            let changed = || body::room(solid).is_none_or(|room| holds(room, &gone));
            if !self.worked.contains(&number) && changed() {
                self.mark(number);
            }
        }
    }

    /// The warning when some of the `all` copies changed nothing: how many.
    pub fn note(&self, all: usize) -> Option<Failure> {
        let idle = all.saturating_sub(self.worked.len());
        let key = match idle {
            0 => return None,
            _ if idle == all => "warn_copies_nothing",
            _ => "warn_copies_some_nothing",
        };
        // One copy (a mirrored part) needs no count.
        let detail = (all > 1).then(|| how_many(idle, all));
        Some(Failure { key, detail })
    }
}

/// The number of the copy that `tool` is.
pub fn number_of(tool: &Body) -> Option<u32> {
    tool.faces.first()?.instance.map(|i| i.number)
}
