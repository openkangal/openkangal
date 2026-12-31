// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialogs of the curve laws (docs/design/curve-laws.md): Law (Knowledge),
//! Points Repetition and Connect Curve.
//!
//! Every dialog opens at once; an empty selection box waits (the prompt
//! says what to pick, OK says what is missing). A formula is typed into its
//! row and read with `t` as the formal parameter; the note row says why the
//! values make nothing.

mod connect;
mod law;
mod repetition;

pub use connect::*;
pub use law::*;
pub use repetition::*;

use super::feature::{self, Outcome};
use crate::body::{Body, Detail, Failure};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::i18n::Lang;
use crate::law::{
    ConnectCurve, ConnectEnd, Continuity, FormalKind, Law, LawExpr, PointRepetition, Pull,
    RepetitionMode, MAX_INSTANCES,
};
use crate::params::ParamKind;
use crate::reference::{final_body, PlaneDef};
use crate::wireframe as wf;
use glam::DVec3;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

/// The note row of every dialog here.
const NOTE: &str = "f_gsd_state";

fn failed(text: String) -> Failure {
    Failure {
        key: "err_formula",
        detail: Some(Detail::raw(text)),
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn choice(key: &'static str, options: &'static [&'static str], selected: usize) -> Field {
    row(key, FieldValue::Choice { options, selected })
}

/// `text` read as a formula of `t`, tried at the start of the range.
fn read(
    cx: &Cx,
    text: &str,
    formal: FormalKind,
    out: ParamKind,
    at: f64,
) -> Result<LawExpr, Failure> {
    let say = |e: crate::params::expr::FormulaError| failed(e.text(Lang::En));
    let e = LawExpr::parse(&cx.doc, text).map_err(say)?;
    e.compile(formal, out).and_then(|c| c.at(at)).map_err(say)?;
    Ok(e)
}

/// Does `kind` read the feature being redefined or one after it?
fn upstream(cx: &Cx, editing: Option<FeatureId>, kind: &FeatureKind) -> bool {
    kind.depends_on()
        .iter()
        .any(|&f| editing.is_some_and(|me| f == me || cx.doc.is_downstream(f, me)))
}

/// A pick that would make the edited feature read itself.
fn cyclic(cx: &Cx, editing: Option<FeatureId>, r: &Reference) -> bool {
    editing.is_some_and(|me| {
        r.features()
            .iter()
            .any(|&f| f == me || cx.doc.is_downstream(f, me))
    })
}

/// The curve a click stands for: the whole curve for an edge of a curve
/// result, and only what has curves and nothing else.
fn curve_pick(cx: &Cx, item: &SelItem) -> Option<Reference> {
    if let SelItem::Sub { feature, .. } = item {
        let geometry = cx
            .doc
            .feature(*feature)
            .is_some_and(|f| f.kind.is_geometry_feature());
        let wire = final_body(&cx.build)(*feature).and_then(|b| b.solid.kind());
        if geometry && wire == Some(BodyKind::Wire) {
            return Some(Reference::Plane(*feature));
        }
    }
    let r = crate::transformation::reference_of(item)?;
    let body = final_body(&cx.build);
    let mut geo = wf::Geo::default();
    let ok = wf::gather(&cx.doc, &cx.build, &body, &r, &mut geo).is_ok()
        && !geo.curves.is_empty()
        && geo.points.is_empty()
        && !geo.has_surfaces();
    ok.then_some(r)
}
