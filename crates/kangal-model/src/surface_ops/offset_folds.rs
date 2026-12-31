// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which faces an Offset cannot follow, by name, with the distance that
//! still goes (docs/design/gsd-offset-extrapolate-blend.md, "Where an offset
//! folds").

use super::{offset_input, GsdOffset, OffsetMode};
use crate::body::{face_words, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, Reference};
use crate::naming::SubName;
use crate::wireframe::BodyOf;
use kangal_kernel::gsd_ops::folds::folds;

/// A surface of more faces is not looked at when its offset was made.
const MOST: usize = 64;

/// The faces in the way of an Offset.
#[derive(Clone, Debug, PartialEq)]
pub struct OffsetFolds {
    pub faces: Vec<Reference>,
    /// Faces of the surface that are not in the way.
    pub left: usize,
    /// The largest distance that goes, to the same side (mm).
    pub reach: f64,
    /// The worst place.
    pub at: glam::DVec3,
    /// What the note says of it.
    pub note: Failure,
}

/// What is in the way of the Offset `def`, `made` or refused; `None` when
/// nothing is, or for a mode without one distance.
pub fn offset_folds(
    doc: &Document,
    built: &Build,
    def: &GsdOffset,
    made: bool,
    body_of: BodyOf,
) -> Option<OffsetFolds> {
    if def.mode != OffsetMode::Offset || !def.distance.is_finite() {
        return None;
    }
    let surface = offset_input(doc, built, def, body_of).ok()?;
    let count = surface.sheet.faces.len();
    if made && count > MOST {
        return None;
    }
    let one = if def.reversed {
        -def.distance
    } else {
        def.distance
    };
    let sides: &[f64] = if def.both_sides { &[1.0, -1.0] } else { &[1.0] };
    let mut found: Vec<_> = (sides.iter())
        .flat_map(|s| folds(&surface.sheet, s * one).faces)
        .collect();
    let worst = *found.iter().min_by(|a, b| a.reach.total_cmp(&b.reach))?;
    found.sort_by_key(|f| f.face);
    found.dedup_by_key(|f| f.face);
    let names = found.iter().map(|f| surface.names[f.face]);
    let words = Detail::join(names.clone().map(|n| face_words(doc, &n)), "; ");
    // A little less than the place found: the grid may pass by the worst.
    let goes = format!("{:.3} mm", 0.995 * worst.reach);
    let mut detail = words.because_key("offset_folds_goes");
    detail.0.push(crate::body::Word::Raw(format!(" {goes}")));
    Some(OffsetFolds {
        faces: names.map(|n| Reference::Sub(SubName::Face(n))).collect(),
        left: count - found.len(),
        reach: worst.reach,
        at: worst.at,
        note: Failure {
            key: if made {
                "warn_offset_meets"
            } else {
                "err_offset_curvature"
            },
            detail: Some(detail),
        },
    })
}
