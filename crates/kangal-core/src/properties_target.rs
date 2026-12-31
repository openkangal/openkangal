// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Edit > Properties works on: the objects the selection stands for
//! (docs/design/graphic-properties.md). The session asks it whether the
//! command can start, the dialog works on the answer.

use crate::command::{Cx, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::{FaceName, SubName};
use kangal_kernel::brep::BodyKind;

/// What the dialog works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A body, a solid feature, a surface, a curve or a sketch.
    Feature(FeatureId),
    /// A single face, by its stable name.
    Face(FaceName),
}

/// The kinds of object the dialog tells apart; a selection holds one kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Body,
    Feature,
    Face,
    /// A sketch, a curve, a reference line or a reference plane: line
    /// properties.
    Sketch,
    /// A reference point: its symbol's colour (features.md §16).
    Point,
    /// A geometrical set: its name only.
    Set,
}

/// The object a selected or clicked item stands for.
pub fn target_of(cx: &Cx, item: &SelItem) -> Option<Target> {
    match item {
        SelItem::Feature(id) => cx.doc.feature(*id).and_then(|f| match f.kind {
            FeatureKind::Body | FeatureKind::Sketch(_) => Some(Target::Feature(*id)),
            ref k if k.is_solid_feature() => Some(Target::Feature(*id)),
            ref k if k.is_reference_element() => Some(Target::Feature(*id)),
            ref k if k.is_geometry_feature() => Some(Target::Feature(*id)),
            FeatureKind::GeometricalSet(_) => Some(Target::Feature(*id)),
            _ => None,
        }),
        SelItem::Sub {
            name: SubName::Face(face),
            ..
        } => Some(Target::Face(*face)),
        // A click on a curve takes one of its pieces: the whole is meant.
        SelItem::Sub { feature, .. } if result_kind(cx, *feature) == Some(BodyKind::Wire) => {
            Some(Target::Feature(*feature))
        }
        _ => None,
    }
}

/// The objects the selection stands for, or why the dialog cannot open.
pub fn targets(cx: &Cx) -> Result<Vec<Target>, &'static str> {
    let mut out: Vec<Target> = Vec::new();
    for item in &cx.selection {
        if let Some(t) = target_of(cx, item) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    if out.is_empty() {
        return Err("err_properties_nothing");
    }
    let kinds: Vec<Kind> = out.iter().map(|t| kind_of(cx, *t)).collect();
    if kinds.iter().any(|k| *k != kinds[0]) {
        return Err("err_properties_kinds");
    }
    Ok(out)
}

/// What a surface or curve feature made.
fn result_kind(cx: &Cx, feature: FeatureId) -> Option<BodyKind> {
    let geometry = (cx.doc.feature(feature)).is_some_and(|f| f.kind.is_geometry_feature());
    let body = cx.build.body(feature).filter(|_| geometry)?;
    body.solid.kind()
}

pub fn kind_of(cx: &Cx, target: Target) -> Kind {
    match target {
        Target::Face(_) => Kind::Face,
        Target::Feature(id) => match cx.doc.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::Body) => Kind::Body,
            Some(FeatureKind::Sketch(_) | FeatureKind::RefLine(_) | FeatureKind::RefPlane(_)) => {
                Kind::Sketch
            }
            Some(FeatureKind::RefPoint(_)) => Kind::Point,
            Some(FeatureKind::GeometricalSet(_)) => Kind::Set,
            Some(k) if k.is_geometry_feature() => match result_kind(cx, id) {
                Some(BodyKind::Wire) => Kind::Sketch,
                Some(BodyKind::Point) => Kind::Point,
                _ => Kind::Feature,
            },
            _ => Kind::Feature,
        },
    }
}
