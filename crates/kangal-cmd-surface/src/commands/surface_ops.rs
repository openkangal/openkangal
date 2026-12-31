// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Offset (with Variable and Rough), Extrapolate and Blend dialogs of
//! Surface Design (docs/design/gsd-offset-extrapolate-blend.md),
//! one command type with the tool as its kind.
//!
//! Every dialog opens at once with its selection boxes; an empty box
//! waits (the prompt says what to pick, OK says what is missing). A click
//! on a face of a surface result takes the whole surface into a Surface
//! box (the surface is what is selected); the Faces boxes keep the face. The
//! note row says why the values make nothing; the preview shows the
//! result.

use super::feature::{self, Outcome};
use crate::body::{Body, Failure};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::gsd_surface::SweepLaw;
use crate::i18n::Lang;
use crate::naming::SubName;
use crate::reference::final_body;
use crate::surface_ops::{
    BlendEnd, ExtrapolateBend, ExtrapolateLimit, GsdBlend, GsdExtrapolate, GsdOffset, OffsetFolds,
    OffsetLaw, OffsetMode, OffsetPart, SurfaceContinuity,
};
use crate::wireframe as wf;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

/// The note row of every dialog here.
const NOTE: &str = "f_gsd_state";

const SURFACE: &str = "f_offset_surface";
const REMOVED: &str = "f_offset_removed";
const FACES: &str = "f_offset_faces";
const ALONG: &str = "f_offset_along";
const BY: &str = "f_offset_by";
/// A layup whose plies the offset follows.
const OVER: &str = "f_offset_over";
/// Leaves out the faces the offset cannot follow.
const LEAVE_OUT: &str = "f_offset_leave_out";
const BOUNDARY: &str = "f_extrapolate_boundary";
const EXTRAPOLATED: &str = "f_extrapolate_extrapolated";
const UP_TO: &str = "f_extrapolate_up_to";
const CURVE1: &str = "f_blend_curve1";
const SUPPORT1: &str = "f_blend_support1";
const CURVE2: &str = "f_blend_curve2";
const SUPPORT2: &str = "f_blend_support2";
const CLOSING1: &str = "f_blend_closing1";
const CLOSING2: &str = "f_blend_closing2";
const COUPLED1: &str = "f_blend_coupled1";
const COUPLED2: &str = "f_blend_coupled2";

/// The boxes that may stay empty.
const OPTIONAL: &[&str] = &[
    REMOVED, FACES, ALONG, BY, OVER, SUPPORT1, SUPPORT2, CLOSING1, CLOSING2, COUPLED1, COUPLED2,
];

/// What a box takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Want {
    /// A whole surface (a click on a face of a surface result takes it
    /// all), or a face of a solid.
    Surface,
    /// One face of the surface in the Surface box.
    Face,
    /// A boundary edge, or a point (the end of a curve).
    Boundary,
    /// A whole surface or curve.
    Element,
    /// A plane, a planar face or a surface.
    Limit,
    Curve,
    /// A Law of the tree.
    Law,
    /// A Layup of the tree.
    Layup,
    Point,
}

fn want(key: &str) -> Want {
    match key {
        SURFACE | SUPPORT1 | SUPPORT2 => Want::Surface,
        REMOVED | FACES => Want::Face,
        BOUNDARY => Want::Boundary,
        EXTRAPOLATED => Want::Element,
        UP_TO => Want::Limit,
        CURVE1 | CURVE2 | ALONG => Want::Curve,
        BY => Want::Law,
        OVER => Want::Layup,
        _ => Want::Point,
    }
}

/// Which dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceOp {
    Offset(OffsetMode),
    Extrapolate,
    Blend,
}

impl SurfaceOp {
    fn id(self) -> &'static str {
        match self {
            SurfaceOp::Offset(OffsetMode::Offset) => "gsd_offset",
            SurfaceOp::Offset(OffsetMode::Variable) => "gsd_variable_offset",
            SurfaceOp::Offset(OffsetMode::Rough) => "gsd_rough_offset",
            SurfaceOp::Extrapolate => "gsd_extrapolate",
            SurfaceOp::Blend => "gsd_blend",
        }
    }

    /// The base of the tree name.
    fn base(self) -> &'static str {
        match self {
            SurfaceOp::Offset(OffsetMode::Offset) => "Offset",
            SurfaceOp::Offset(OffsetMode::Variable) => "VarOffset",
            SurfaceOp::Offset(OffsetMode::Rough) => "RoughOffset",
            SurfaceOp::Extrapolate => "Extrapol",
            SurfaceOp::Blend => "Blend",
        }
    }
}

/// An Offset, Extrapolate or Blend dialog.
pub struct SurfaceOpCommand {
    tool: SurfaceOp,
    editing: Option<FeatureId>,
    offset: GsdOffset,
    extrapolate: GsdExtrapolate,
    blend: GsdBlend,
    /// The box the next pick fills.
    active: usize,
    /// What each box shows, as of the last update.
    picks: Vec<Vec<Pick>>,
    /// The face of a Variable Offset whose distance is shown.
    part: usize,
    result: Outcome<Mesh>,
    /// What is in the way of this offset, as it was last looked for.
    folds: Option<(GsdOffset, Option<OffsetFolds>)>,
}

impl SurfaceOpCommand {
    pub fn new(tool: SurfaceOp) -> SurfaceOpCommand {
        let offset = match tool {
            SurfaceOp::Offset(mode) => GsdOffset {
                mode,
                ..GsdOffset::default()
            },
            _ => GsdOffset::default(),
        };
        SurfaceOpCommand {
            tool,
            editing: None,
            offset,
            extrapolate: GsdExtrapolate::default(),
            blend: GsdBlend::default(),
            active: 0,
            picks: Vec::new(),
            part: 0,
            result: Outcome::Missing("err_gsd_missing"),
            folds: None,
        }
    }

    /// What is in the way of the offset shown.
    fn in_the_way(&self) -> Option<&OffsetFolds> {
        self.folds.as_ref()?.1.as_ref()
    }

    /// Looks for the faces the offset cannot follow and says so in the note:
    /// where it was refused for a bend, and where it was made but meets
    /// itself.
    fn look_for_folds(&mut self, cx: &Cx) {
        let made = match &self.result {
            Outcome::Made(_) => true,
            Outcome::Failed(f) if f.key == "err_offset_curvature" => false,
            _ => {
                self.folds = None;
                return;
            }
        };
        if !matches!(self.tool, SurfaceOp::Offset(OffsetMode::Offset)) {
            return;
        }
        let same = (self.folds.as_ref()).is_some_and(|(of, _)| *of == self.offset);
        if !same {
            let body = |f: FeatureId| cx.build.body(cx.build.home(f));
            let found =
                crate::surface_ops::offset_folds(&cx.doc, &cx.build, &self.offset, made, &body);
            if kangal_kernel::interrupt::stopped() {
                return;
            }
            self.folds = Some((self.offset.clone(), found));
        }
        let Some(note) = self.in_the_way().map(|f| f.note.clone()) else {
            return;
        };
        let before = std::mem::replace(&mut self.result, Outcome::Missing("err_gsd_missing"));
        self.result = match before {
            Outcome::Made(mesh) => Outcome::Noted(mesh, note),
            _ => Outcome::Failed(note),
        };
    }

    /// The dialog redefining feature `id`; `None` for another kind.
    pub fn edit(id: FeatureId, kind: &FeatureKind) -> Option<SurfaceOpCommand> {
        let mut c = match kind {
            FeatureKind::SurfaceOffset(x) => SurfaceOpCommand {
                offset: x.clone(),
                ..SurfaceOpCommand::new(SurfaceOp::Offset(x.mode))
            },
            FeatureKind::Extrapolate(x) => SurfaceOpCommand {
                extrapolate: x.clone(),
                ..SurfaceOpCommand::new(SurfaceOp::Extrapolate)
            },
            FeatureKind::Blend(x) => SurfaceOpCommand {
                blend: x.clone(),
                ..SurfaceOpCommand::new(SurfaceOp::Blend)
            },
            _ => return None,
        };
        c.editing = Some(id);
        Some(c)
    }

    /// The boxes: row key and whether it takes several elements.
    fn defs(&self) -> &'static [(&'static str, bool)] {
        match self.tool {
            SurfaceOp::Offset(OffsetMode::Offset) => &[(SURFACE, false), (REMOVED, true)],
            SurfaceOp::Offset(OffsetMode::Variable) => match &self.offset.along {
                _ if self.offset.over.is_some() => &[(SURFACE, false), (OVER, false)],
                None => &[
                    (SURFACE, false),
                    (ALONG, false),
                    (FACES, true),
                    (OVER, false),
                ],
                Some(_) => &[(SURFACE, false), (ALONG, false), (BY, false)],
            },
            SurfaceOp::Offset(OffsetMode::Rough) => &[(SURFACE, false)],
            SurfaceOp::Extrapolate => match self.extrapolate.limit {
                ExtrapolateLimit::Length => &[(BOUNDARY, true), (EXTRAPOLATED, false)],
                ExtrapolateLimit::UpTo => {
                    &[(BOUNDARY, true), (EXTRAPOLATED, false), (UP_TO, false)]
                }
            },
            SurfaceOp::Blend => &[
                (CURVE1, false),
                (SUPPORT1, false),
                (CURVE2, false),
                (SUPPORT2, false),
                (CLOSING1, false),
                (CLOSING2, false),
                (COUPLED1, true),
                (COUPLED2, true),
            ],
        }
    }

    /// How the tension of a side runs, and where to.
    fn tension_rows(keys: [&'static str; 2], end: &BlendEnd) -> Vec<Field> {
        let at = SweepLaw::ALL.iter().position(|l| *l == end.tension_law);
        let mut rows = vec![Field {
            key: keys[0],
            value: FieldValue::Choice {
                options: SweepLaw::LABELS,
                selected: at.unwrap_or(0),
            },
        }];
        if end.tension_law != SweepLaw::Constant {
            rows.push(Field {
                key: keys[1],
                value: FieldValue::Number(end.tension_end),
            });
        }
        rows
    }

    fn end(&mut self, second: bool) -> &mut BlendEnd {
        if second {
            &mut self.blend.second
        } else {
            &mut self.blend.first
        }
    }

    /// What box `key` holds.
    fn holds(&self, key: &str) -> Vec<Reference> {
        let one = |r: &Option<Reference>| r.iter().cloned().collect();
        match key {
            SURFACE => one(&self.offset.surface),
            REMOVED => self.offset.removed.clone(),
            FACES => self.offset.parts.iter().map(|p| p.face.clone()).collect(),
            ALONG => (self.offset.along.iter().map(|l| l.along.clone())).collect(),
            BY => (self.offset.along.iter())
                .filter_map(|l| l.by.clone())
                .collect(),
            OVER => one(&self.offset.over),
            BOUNDARY => self.extrapolate.boundary.clone(),
            EXTRAPOLATED => one(&self.extrapolate.extrapolated),
            UP_TO => one(&self.extrapolate.up_to),
            CURVE1 => one(&self.blend.first.curve),
            SUPPORT1 => one(&self.blend.first.support),
            CURVE2 => one(&self.blend.second.curve),
            SUPPORT2 => one(&self.blend.second.support),
            CLOSING1 => one(&self.blend.first.closing),
            CLOSING2 => one(&self.blend.second.closing),
            COUPLED1 => self.blend.first.coupled.clone(),
            COUPLED2 => self.blend.second.coupled.clone(),
            _ => Vec::new(),
        }
    }

    /// Box `key` emptied.
    fn clear(&mut self, key: &str) {
        match key {
            SURFACE => self.offset.surface = None,
            REMOVED => self.offset.removed.clear(),
            ALONG => self.offset.along = None,
            OVER => self.offset.over = None,
            BY => {
                if let Some(l) = &mut self.offset.along {
                    l.by = None;
                }
            }
            FACES => {
                self.offset.parts.clear();
                self.part = 0;
            }
            BOUNDARY => self.extrapolate.boundary.clear(),
            EXTRAPOLATED => self.extrapolate.extrapolated = None,
            UP_TO => self.extrapolate.up_to = None,
            CURVE1 => self.blend.first.curve = None,
            SUPPORT1 => self.blend.first.support = None,
            CURVE2 => self.blend.second.curve = None,
            SUPPORT2 => self.blend.second.support = None,
            CLOSING1 => self.blend.first.closing = None,
            CLOSING2 => self.blend.second.closing = None,
            COUPLED1 => self.blend.first.coupled.clear(),
            COUPLED2 => self.blend.second.coupled.clear(),
            _ => {}
        }
    }

    /// `r` into box `key`: a single box takes it (or empties when it held
    /// it), a list box takes it or, when it is there already, takes it out.
    fn put(&mut self, key: &str, r: Reference) {
        fn toggle(list: &mut Vec<Reference>, r: Reference) {
            match list.iter().position(|x| *x == r) {
                Some(i) => {
                    list.remove(i);
                }
                None => list.push(r),
            }
        }
        let slot = match key {
            REMOVED => return toggle(&mut self.offset.removed, r),
            BOUNDARY => return toggle(&mut self.extrapolate.boundary, r),
            COUPLED1 => return toggle(&mut self.blend.first.coupled, r),
            COUPLED2 => return toggle(&mut self.blend.second.coupled, r),
            FACES => {
                let parts = &mut self.offset.parts;
                match parts.iter().position(|p| p.face == r) {
                    Some(i) => {
                        parts.remove(i);
                    }
                    None => parts.push(OffsetPart {
                        face: r,
                        variable: true,
                        distance: self.offset.distance,
                    }),
                }
                self.part = self.offset.parts.len().saturating_sub(1);
                return;
            }
            ALONG => {
                let from = self.offset.distance;
                match &mut self.offset.along {
                    Some(l) if l.along == r => self.offset.along = None,
                    Some(l) => l.along = r,
                    none => *none = Some(OffsetLaw::new(r, from)),
                }
                return;
            }
            BY => match &mut self.offset.along {
                Some(l) => &mut l.by,
                None => return,
            },
            SURFACE => &mut self.offset.surface,
            OVER => &mut self.offset.over,
            EXTRAPOLATED => &mut self.extrapolate.extrapolated,
            UP_TO => &mut self.extrapolate.up_to,
            CURVE1 => &mut self.end(false).curve,
            SUPPORT1 => &mut self.end(false).support,
            CURVE2 => &mut self.end(true).curve,
            SUPPORT2 => &mut self.end(true).support,
            CLOSING1 => &mut self.end(false).closing,
            CLOSING2 => &mut self.end(true).closing,
            _ => return,
        };
        *slot = if slot.as_ref() == Some(&r) {
            None
        } else {
            Some(r)
        };
    }

    fn data(&self) -> FeatureKind {
        match self.tool {
            SurfaceOp::Offset(_) => FeatureKind::SurfaceOffset(self.offset.clone()),
            SurfaceOp::Extrapolate => FeatureKind::Extrapolate(self.extrapolate.clone()),
            SurfaceOp::Blend => FeatureKind::Blend(self.blend.clone()),
        }
    }

    /// What the dialog makes, as the model is now.
    fn outcome(&self, cx: &Cx) -> Outcome<Body> {
        let kind = self.data();
        let editing = self.editing;
        if kind
            .depends_on()
            .iter()
            .any(|&f| editing.is_some_and(|me| f == me || cx.doc.is_downstream(f, me)))
        {
            return Outcome::Failed("err_ref_later".into());
        }
        if self
            .defs()
            .iter()
            .any(|(key, _)| !OPTIONAL.contains(key) && self.holds(key).is_empty())
        {
            return Outcome::Missing("err_gsd_missing");
        }
        let feature = editing.unwrap_or(FeatureId(0));
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let (doc, built) = (&cx.doc, &cx.build);
        Outcome::of(match &kind {
            FeatureKind::SurfaceOffset(x) => {
                crate::surface_ops::offset(doc, built, x, feature, &body)
            }
            FeatureKind::Extrapolate(x) => {
                crate::surface_ops::extrapolate(doc, built, x, feature, &body)
            }
            FeatureKind::Blend(x) => crate::surface_ops::blend(doc, built, x, feature, &body),
            _ => Err("err_gsd_missing".into()),
        })
    }

    /// Does `r` give what box `key` takes, as the model is now?
    fn fits(&self, cx: &Cx, key: &str, r: &Reference) -> bool {
        let body = final_body(&cx.build);
        let mut geo = wf::Geo::default();
        let gathered = wf::gather(&cx.doc, &cx.build, &body, r, &mut geo).is_ok();
        match want(key) {
            Want::Surface => {
                gathered && !geo.faces.is_empty() && geo.curves.is_empty() && geo.points.is_empty()
            }
            Want::Face => {
                // A face of the surface in the Surface box.
                let Some(Reference::Plane(surface)) = &self.offset.surface else {
                    return false;
                };
                matches!(r, Reference::Sub(SubName::Face(_)))
                    && r.features().last() == Some(surface)
            }
            Want::Boundary => match r {
                Reference::Sub(SubName::Edge(_)) => owner_of(cx, r, BodyKind::Sheet).is_some(),
                _ => wf::point(&cx.doc, &cx.build, &body, r).is_ok(),
            },
            Want::Element => {
                gathered
                    && matches!(r, Reference::Plane(_))
                    && geo.points.is_empty()
                    && (geo.curves.is_empty() != geo.faces.is_empty())
            }
            Want::Limit => super::limit_box::is_limit(cx, r),
            Want::Curve => {
                gathered && !geo.curves.is_empty() && geo.points.is_empty() && !geo.has_surfaces()
            }
            Want::Law => (r.features().last())
                .and_then(|&f| cx.doc.feature(f))
                .is_some_and(|f| matches!(f.kind, FeatureKind::Law(_))),
            Want::Layup => (r.features().last())
                .and_then(|&f| cx.doc.feature(f))
                .is_some_and(|f| matches!(f.kind, FeatureKind::Layup(_))),
            Want::Point => wf::point(&cx.doc, &cx.build, &body, r).is_ok(),
        }
    }

    /// What a pick stands for in box `key`: a whole surface or curve for
    /// the Surface, Extrapolated, Support and Curve boxes (the
    /// element is what is selected), the face, edge or point itself otherwise.
    fn taken(cx: &Cx, key: &str, item: &SelItem) -> Option<Reference> {
        match want(key) {
            Want::Surface | Want::Element | Want::Curve => {
                if let SelItem::Sub { feature, .. } = item {
                    let geometry = cx
                        .doc
                        .feature(*feature)
                        .is_some_and(|f| f.kind.is_geometry_feature());
                    // A Curve box takes an edge of a surface as it is, a
                    // whole curve for an edge of a wire.
                    let wire = final_body(&cx.build)(*feature)
                        .is_some_and(|b| b.solid.kind() == Some(BodyKind::Wire));
                    if geometry && (want(key) != Want::Curve || wire) {
                        return Some(Reference::Plane(*feature));
                    }
                }
                crate::transformation::reference_of(item)
            }
            Want::Limit => super::limit_box::limit_of(cx, item),
            _ => crate::transformation::reference_of(item),
        }
    }

    fn continuity_row(key: &'static str, c: SurfaceContinuity) -> Field {
        Field {
            key,
            value: FieldValue::Choice {
                options: SurfaceContinuity::LABELS,
                selected: SurfaceContinuity::ALL
                    .iter()
                    .position(|x| *x == c)
                    .unwrap_or(1),
            },
        }
    }
}

/// The owner of a sub-element reference, when it is a geometry feature
/// whose result is of kind `kind`.
pub(super) fn owner_of(cx: &Cx, r: &Reference, kind: BodyKind) -> Option<FeatureId> {
    let &owner = r.features().last()?;
    let geometry = cx
        .doc
        .feature(owner)
        .is_some_and(|f| f.kind.is_geometry_feature());
    (geometry
        && cx
            .build
            .body(owner)
            .is_some_and(|b| b.solid.kind() == Some(kind)))
    .then_some(owner)
}

impl Command for SurfaceOpCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        self.tool.id()
    }

    fn prompt(&self) -> &'static str {
        match self.defs().get(self.active).map(|d| d.0) {
            Some(SURFACE) => "prompt_offset_surface",
            Some(REMOVED) => "prompt_offset_removed",
            Some(FACES) => "prompt_offset_faces",
            Some(ALONG) => "prompt_offset_along",
            Some(BY) => "prompt_gsd_sweep_law",
            Some(OVER) => "prompt_offset_over",
            Some(BOUNDARY) => "prompt_extrapolate_boundary",
            Some(EXTRAPOLATED) => "prompt_extrapolate_extrapolated",
            Some(UP_TO) => "prompt_extrapolate_up_to",
            Some(CURVE1 | CURVE2) => "prompt_blend_curve",
            Some(SUPPORT1 | SUPPORT2) => "prompt_blend_support",
            Some(CLOSING1 | CLOSING2) => "prompt_blend_closing",
            Some(COUPLED1 | COUPLED2) => "prompt_blend_coupled",
            _ => "prompt_gsd_element",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        for (k, (key, _)) in self.defs().iter().enumerate() {
            let filled = match self.picks.get(k).map(Vec::as_slice).unwrap_or(&[]) {
                [] => None,
                [one] => Some(*one),
                many => Some(Pick::Several(many.len())),
            };
            rows.push(Field {
                key,
                value: FieldValue::Slot {
                    filled,
                    active: self.active == k,
                },
            });
        }
        let row = |key, value| Field { key, value };
        match self.tool {
            SurfaceOp::Offset(mode) => {
                rows.push(row(
                    "f_offset_distance",
                    FieldValue::Length(self.offset.distance),
                ));
                if let Some(l) = (self.offset.along.as_ref())
                    .filter(|l| mode == OffsetMode::Variable && l.by.is_none())
                    .filter(|_| self.offset.over.is_none())
                {
                    rows.push(row(
                        "f_offset_law",
                        FieldValue::Choice {
                            options: SweepLaw::LABELS,
                            selected: (SweepLaw::ALL.iter())
                                .position(|x| *x == l.law)
                                .unwrap_or(0),
                        },
                    ));
                    if l.law != SweepLaw::Constant {
                        rows.push(row("f_offset_end", FieldValue::Length(l.end)));
                    }
                }
                let by_face = self.offset.along.is_none() && self.offset.over.is_none();
                if mode == OffsetMode::Variable && by_face {
                    if let Some(p) = self.offset.parts.get(self.part) {
                        rows.push(row(
                            "f_offset_part",
                            FieldValue::Integer {
                                value: self.part as i64 + 1,
                                min: 1,
                                max: self.offset.parts.len() as i64,
                            },
                        ));
                        rows.push(row("f_offset_part_variable", FieldValue::Bool(p.variable)));
                        if !p.variable {
                            rows.push(row(
                                "f_offset_part_distance",
                                FieldValue::Length(p.distance),
                            ));
                        }
                    }
                }
                if mode == OffsetMode::Rough {
                    rows.push(row(
                        "f_offset_deviation",
                        FieldValue::Length(self.offset.deviation),
                    ));
                }
                rows.push(row(
                    "f_offset_reverse",
                    FieldValue::Bool(self.offset.reversed),
                ));
                if mode != OffsetMode::Variable {
                    rows.push(row(
                        "f_offset_both",
                        FieldValue::Bool(self.offset.both_sides),
                    ));
                }
                if let Some(folds) = self.in_the_way() {
                    rows.push(row(
                        LEAVE_OUT,
                        FieldValue::Button {
                            enabled: folds.left > 0,
                        },
                    ));
                }
            }
            SurfaceOp::Extrapolate => {
                let x = &self.extrapolate;
                rows.push(row(
                    "f_extrapolate_limit",
                    FieldValue::Choice {
                        options: ExtrapolateLimit::LABELS,
                        selected: usize::from(x.limit == ExtrapolateLimit::UpTo),
                    },
                ));
                if x.limit == ExtrapolateLimit::Length {
                    rows.push(row("f_extrapolate_length", FieldValue::Length(x.length)));
                }
                rows.push(row(
                    "f_extrapolate_continuity",
                    FieldValue::Choice {
                        options: SurfaceContinuity::EXTRAPOLATE_LABELS,
                        selected: usize::from(x.continuity == SurfaceContinuity::Curvature),
                    },
                ));
                if x.continuity == SurfaceContinuity::Curvature {
                    rows.push(row(
                        "f_extrapolate_bend",
                        FieldValue::Choice {
                            options: ExtrapolateBend::LABELS,
                            selected: x.bend as usize,
                        },
                    ));
                }
                rows.push(row(
                    "f_extrapolate_extremities",
                    FieldValue::Choice {
                        options: &["opt_extremities_tangent", "opt_extremities_normal"],
                        selected: usize::from(x.normal_extremities),
                    },
                ));
                rows.push(row("f_extrapolate_assemble", FieldValue::Bool(x.assemble)));
            }
            SurfaceOp::Blend => {
                let (a, b) = (&self.blend.first, &self.blend.second);
                rows.push(Self::continuity_row("f_blend_continuity1", a.continuity));
                rows.push(row("f_blend_tension1", FieldValue::Number(a.tension)));
                rows.extend(Self::tension_rows(
                    ["f_blend_tension_law1", "f_blend_end_tension1"],
                    a,
                ));
                rows.extend(super::blend_rows::rows(0, a));
                rows.push(row("f_blend_flip1", FieldValue::Bool(a.flip)));
                rows.push(row("f_blend_trim1", FieldValue::Bool(a.trim)));
                rows.push(Self::continuity_row("f_blend_continuity2", b.continuity));
                rows.push(row("f_blend_tension2", FieldValue::Number(b.tension)));
                rows.extend(Self::tension_rows(
                    ["f_blend_tension_law2", "f_blend_end_tension2"],
                    b,
                ));
                rows.extend(super::blend_rows::rows(1, b));
                rows.push(row("f_blend_flip2", FieldValue::Bool(b.flip)));
                rows.push(row("f_blend_trim2", FieldValue::Bool(b.trim)));
            }
        }
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.picks = self
            .defs()
            .iter()
            .map(|(key, _)| {
                self.holds(key)
                    .iter()
                    .map(|r| crate::transformation::pick_of(cx, r))
                    .collect()
            })
            .collect();
        self.result = self.outcome(cx).map(|b| preview_mesh(&b.solid));
        self.look_for_folds(cx);
    }

    /// The faces in the way of an offset are drawn highlighted.
    fn at_fault(&self) -> Option<&Failure> {
        self.in_the_way().map(|f| &f.note)
    }

    fn overlay(&self) -> Overlay {
        Overlay {
            points: self.in_the_way().map(|f| f.at).into_iter().collect(),
            ..Default::default()
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == LEAVE_OUT {
            let faces = self.in_the_way().map(|f| f.faces.clone());
            for face in faces.into_iter().flatten() {
                if !self.offset.removed.contains(&face) {
                    self.offset.removed.push(face);
                }
            }
        }
        Ok(Flow::Continue)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let defs = self.defs();
        let choice = |v: &FieldValue| match v {
            FieldValue::Choice { selected, .. } => Some(*selected),
            _ => None,
        };
        match (key, value) {
            (_, FieldValue::Slot { filled, active }) => {
                if let Some(k) = defs.iter().position(|d| d.0 == key) {
                    if filled.is_none() {
                        self.clear(key);
                    }
                    if active {
                        self.active = k;
                    }
                }
            }
            ("f_offset_distance", FieldValue::Length(v)) => self.offset.distance = v,
            ("f_offset_law", v) => {
                let law = choice(&v).and_then(|i| SweepLaw::ALL.get(i));
                if let (Some(l), Some(law)) = (&mut self.offset.along, law) {
                    l.law = *law;
                }
            }
            ("f_offset_end", FieldValue::Length(v)) => {
                if let Some(l) = &mut self.offset.along {
                    l.end = v;
                }
            }
            ("f_offset_deviation", FieldValue::Length(v)) => self.offset.deviation = v,
            ("f_offset_reverse", FieldValue::Bool(b)) => self.offset.reversed = b,
            ("f_offset_both", FieldValue::Bool(b)) => self.offset.both_sides = b,
            ("f_offset_part", FieldValue::Integer { value, .. }) => {
                let n = self.offset.parts.len();
                self.part = (value.max(1) as usize - 1).min(n.saturating_sub(1));
            }
            ("f_offset_part_variable", FieldValue::Bool(b)) => {
                if let Some(p) = self.offset.parts.get_mut(self.part) {
                    p.variable = b;
                }
            }
            ("f_offset_part_distance", FieldValue::Length(v)) => {
                if let Some(p) = self.offset.parts.get_mut(self.part) {
                    p.distance = v;
                }
            }
            ("f_extrapolate_limit", v) => {
                if let Some(i) = choice(&v) {
                    self.extrapolate.limit = ExtrapolateLimit::ALL[i.min(1)];
                }
            }
            ("f_extrapolate_length", FieldValue::Length(v)) => self.extrapolate.length = v,
            ("f_extrapolate_continuity", v) => {
                if let Some(i) = choice(&v) {
                    self.extrapolate.continuity = SurfaceContinuity::EXTRAPOLATE[i.min(1)];
                }
            }
            ("f_extrapolate_bend", v) => {
                if let Some(i) = choice(&v) {
                    self.extrapolate.bend = ExtrapolateBend::ALL[i.min(2)];
                }
            }
            ("f_extrapolate_extremities", v) => {
                if let Some(i) = choice(&v) {
                    self.extrapolate.normal_extremities = i == 1;
                }
            }
            ("f_extrapolate_assemble", FieldValue::Bool(b)) => self.extrapolate.assemble = b,
            ("f_blend_continuity1" | "f_blend_continuity2", v) => {
                if let Some(i) = choice(&v) {
                    let c = SurfaceContinuity::ALL[i.min(2)];
                    self.end(key.ends_with('2')).continuity = c;
                }
            }
            ("f_blend_tension1" | "f_blend_tension2", FieldValue::Number(v)) => {
                self.end(key.ends_with('2')).tension = v;
            }
            ("f_blend_tension_law1" | "f_blend_tension_law2", v) => {
                if let Some(law) = choice(&v).and_then(|i| SweepLaw::ALL.get(i)) {
                    self.end(key.ends_with('2')).tension_law = *law;
                }
            }
            ("f_blend_end_tension1" | "f_blend_end_tension2", FieldValue::Number(v)) => {
                self.end(key.ends_with('2')).tension_end = v;
            }
            ("f_blend_flip1" | "f_blend_flip2", FieldValue::Bool(b)) => {
                self.end(key.ends_with('2')).flip = b;
            }
            ("f_blend_trim1" | "f_blend_trim2", FieldValue::Bool(b)) => {
                self.end(key.ends_with('2')).trim = b;
            }
            (_, v) => {
                super::blend_rows::set(key, &v, |second| self.end(second));
            }
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let defs = self.defs();
        let Some(&(key, many)) = defs.get(self.active) else {
            return Flow::Continue;
        };
        let Some(r) = Self::taken(cx, key, item) else {
            return Flow::Continue;
        };
        // The feature being redefined and what comes after it cannot be
        // inputs.
        if let Some(me) = self.editing {
            if r.features()
                .iter()
                .any(|&f| f == me || cx.doc.is_downstream(f, me))
            {
                return Flow::Continue;
            }
        }
        if !self.fits(cx, key, &r) {
            return Flow::Continue;
        }
        // A boundary edge names the surface it bounds (it fills the
        // Extrapolated box).
        if key == BOUNDARY && self.extrapolate.extrapolated.is_none() {
            if let Some(owner) = owner_of(cx, &r, BodyKind::Sheet) {
                self.extrapolate.extrapolated = Some(Reference::Plane(owner));
            }
        }
        // So does an edge taken as a curve of a Blend: its support is the
        // surface it bounds, until another one is picked.
        let support = match key {
            CURVE1 => Some(SUPPORT1),
            CURVE2 => Some(SUPPORT2),
            _ => None,
        }
        .zip(match r {
            Reference::Sub(SubName::Edge(_)) => owner_of(cx, &r, BodyKind::Sheet),
            _ => None,
        });
        if let Some((support, owner)) = support {
            self.put(support, Reference::Plane(owner));
        }
        // A point picks the end of a curve: the curve comes next.
        let point_end = key == BOUNDARY && !matches!(r, Reference::Sub(SubName::Edge(_)));
        self.put(key, r);
        if point_end && self.extrapolate.extrapolated.is_none() {
            if let Some(k) = defs.iter().position(|d| d.0 == EXTRAPOLATED) {
                self.active = k;
            }
        } else if self.tool == SurfaceOp::Blend {
            // First curve, first support, second curve, second support.
            // A support found from its curve is passed over.
            let on = self.active + 1 + usize::from(support.is_some());
            // Closing points one after the other; coupled points in turn.
            self.active = match key {
                CLOSING1 | CLOSING2 | COUPLED1 | COUPLED2 => {
                    let next = match key {
                        CLOSING1 | CLOSING2 => CLOSING2,
                        COUPLED1 => COUPLED2,
                        _ => COUPLED1,
                    };
                    defs.iter().position(|d| d.0 == next).unwrap_or(on)
                }
                _ => on.min(3),
            };
        } else if !many {
            if let Some(next) = (0..defs.len())
                .find(|&j| !OPTIONAL.contains(&defs[j].0) && self.holds(defs[j].0).is_empty())
            {
                // On to the next empty box.
                self.active = next;
            }
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().cloned()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome(cx).ready()?;
        super::hiding::commit(cx, self.editing, self.tool.base(), self.data());
        Ok(Flow::Finish)
    }
}
