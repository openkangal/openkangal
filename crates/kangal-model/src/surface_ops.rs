// SPDX-License-Identifier: AGPL-3.0-or-later
//! Offset, Extrapolate and Blend of Surface Design
//! (docs/design/gsd-offset-extrapolate-blend.md): geometry features whose
//! result is a sheet (or a wire for a curve extrapolation) in a geometrical
//! set, built on [`kangal_kernel::gsd_ops`].
//!
//! - **Offset** ([`GsdOffset`], Offset, Variable Offset and Rough
//!   Offset): a surface moved along its normal. Faces of the surface can
//!   be left out (Sub-elements to remove); in Variable mode faces get
//!   their own constant distance or run smoothly between their
//!   neighbours'; Rough fits every free-form face within a deviation.
//! - **Extrapolate** ([`GsdExtrapolate`]): a surface grown past boundary
//!   edges, or a curve past an end, by a length or up to a plane or a
//!   surface.
//! - **Blend** ([`GsdBlend`]): the surface between two curves, each side
//!   point, tangent or curvature continuous with its support.
//!
//! Names: an offset face is the input face copied (copy 1); an
//! extrapolated sheet keeps its input faces copied and names the
//! extensions `Side` 1, 2, ...; a blend's faces are `Side` 1, 2, ...

mod offset_folds;
mod offset_law;
mod offset_plies;
pub use offset_folds::{offset_folds, OffsetFolds};
pub use offset_law::OffsetLaw;

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::gsd_surface::SweepLaw;
use crate::naming::{FaceName, Role, SubRef};
use crate::sketch::ElementId;
use crate::wireframe::BodyOf;
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::gsd_ops::{
    self as ops, BlendError, Continuity, ExtrapolateError, ExtrapolateSpec, Extremities,
    FaceOffset, Limit, SheetOffsetError,
};
use serde::{Deserialize, Serialize};

/// Which offset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OffsetMode {
    /// One distance for the whole surface (Sub-elements to remove).
    #[default]
    Offset,
    /// A distance per face, constant or variable (Variable Offset).
    Variable,
    /// Free-form faces fitted within a deviation (Rough Offset).
    Rough,
}

impl OffsetMode {
    pub const ALL: [OffsetMode; 3] = [OffsetMode::Offset, OffsetMode::Variable, OffsetMode::Rough];
    pub const LABELS: &'static [&'static str] = &[
        "opt_offset_constant",
        "opt_offset_variable",
        "opt_offset_rough",
    ];
}

/// One face of a Variable Offset with its own distance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OffsetPart {
    /// A face of the offset surface.
    pub face: Reference,
    /// The distance runs between the neighbours' (the value is unused).
    #[serde(default)]
    pub variable: bool,
    /// mm, along the surface's normal (the offset's own side).
    #[serde(default)]
    pub distance: f64,
}

/// An Offset: a surface moved along its normal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdOffset {
    #[serde(default)]
    pub mode: OffsetMode,
    /// A surface (a whole sheet) or a face.
    pub surface: Option<Reference>,
    /// mm.
    pub distance: f64,
    /// The other side of the surface.
    #[serde(default)]
    pub reversed: bool,
    /// Both sides at once (Offset and Rough modes).
    #[serde(default)]
    pub both_sides: bool,
    /// Faces of the surface left out (Offset mode).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<Reference>,
    /// Faces with their own distance (Variable mode); the others take
    /// `distance`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<OffsetPart>,
    /// The deviation of a Rough Offset, mm.
    #[serde(default = "rough_deviation")]
    pub deviation: f64,
    /// The distance runs along a curve (Variable mode); the faces of `parts`
    /// have no say then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<OffsetLaw>,
    /// The distance is the height of the plies of a layup on this surface, made
    /// smooth (Variable mode, before `along`); `distance` comes on top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<Reference>,
}

fn rough_deviation() -> f64 {
    1.0
}

impl Default for GsdOffset {
    fn default() -> Self {
        GsdOffset {
            mode: OffsetMode::Offset,
            surface: None,
            distance: 1.0,
            reversed: false,
            both_sides: false,
            removed: Vec::new(),
            parts: Vec::new(),
            deviation: rough_deviation(),
            along: None,
            over: None,
        }
    }
}

impl GsdOffset {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.surface
            .iter()
            .chain(self.removed.iter())
            .chain(self.parts.iter().map(|p| &p.face))
            .chain(&self.over)
            .flat_map(|r| r.features())
            .chain(offset_law::features(&self.along))
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.surface
            .iter_mut()
            .chain(self.removed.iter_mut())
            .chain(self.parts.iter_mut().map(|p| &mut p.face))
            .chain(self.along.iter_mut().flat_map(OffsetLaw::references_mut))
            .chain(&mut self.over)
    }
}

/// How an extrapolation or a blend side meets its surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceContinuity {
    Point,
    #[default]
    Tangent,
    Curvature,
}

impl SurfaceContinuity {
    pub const ALL: [SurfaceContinuity; 3] = [
        SurfaceContinuity::Point,
        SurfaceContinuity::Tangent,
        SurfaceContinuity::Curvature,
    ];
    pub const LABELS: &'static [&'static str] =
        &["opt_cont_point", "opt_cont_tangent", "opt_cont_curvature"];
    /// An extrapolation is tangent or curvature continuous.
    pub const EXTRAPOLATE: [SurfaceContinuity; 2] =
        [SurfaceContinuity::Tangent, SurfaceContinuity::Curvature];
    pub const EXTRAPOLATE_LABELS: &'static [&'static str] =
        &["opt_cont_tangent", "opt_cont_curvature"];

    fn kernel(self) -> Continuity {
        match self {
            SurfaceContinuity::Point => Continuity::Point,
            SurfaceContinuity::Tangent => Continuity::Tangent,
            SurfaceContinuity::Curvature => Continuity::Curvature,
        }
    }
}

/// Where an extrapolation stops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtrapolateLimit {
    #[default]
    Length,
    UpTo,
}

impl ExtrapolateLimit {
    pub const ALL: [ExtrapolateLimit; 2] = [ExtrapolateLimit::Length, ExtrapolateLimit::UpTo];
    pub const LABELS: &'static [&'static str] =
        &["opt_extrapolate_length", "opt_extrapolate_up_to"];
}

/// How a curvature continuous extrapolation bends on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtrapolateBend {
    /// On the circle of the bend at the border.
    #[default]
    Even,
    /// Ever less, straight at the end.
    Fading,
    /// As the surface or the curve goes on by itself.
    Own,
}

impl ExtrapolateBend {
    pub const ALL: [ExtrapolateBend; 3] = [
        ExtrapolateBend::Even,
        ExtrapolateBend::Fading,
        ExtrapolateBend::Own,
    ];
    pub const LABELS: &'static [&'static str] = &[
        "opt_extrapolate_bend_even",
        "opt_extrapolate_bend_fading",
        "opt_extrapolate_bend_own",
    ];

    fn kernel(self) -> ops::Bending {
        match self {
            ExtrapolateBend::Even => ops::Bending::Even,
            ExtrapolateBend::Fading => ops::Bending::Fading,
            ExtrapolateBend::Own => ops::Bending::Own,
        }
    }
}

/// An Extrapolate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdExtrapolate {
    /// Boundary edges of the surface, or the end (a point or vertex) of
    /// the curve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boundary: Vec<Reference>,
    /// The surface or curve extrapolated.
    pub extrapolated: Option<Reference>,
    #[serde(default)]
    pub limit: ExtrapolateLimit,
    /// mm.
    pub length: f64,
    /// A plane, a planar face or a surface (Up to element).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to: Option<Reference>,
    #[serde(default)]
    pub continuity: SurfaceContinuity,
    /// With curvature continuity.
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub bend: ExtrapolateBend,
    /// Square to the boundary at its ends, else along the side edges.
    #[serde(default)]
    pub normal_extremities: bool,
    /// The result holds the input (Assemble result).
    #[serde(default = "yes")]
    pub assemble: bool,
}

fn yes() -> bool {
    true
}

impl Default for GsdExtrapolate {
    fn default() -> Self {
        GsdExtrapolate {
            boundary: Vec::new(),
            extrapolated: None,
            limit: ExtrapolateLimit::Length,
            length: 20.0,
            up_to: None,
            continuity: SurfaceContinuity::Tangent,
            bend: ExtrapolateBend::Even,
            normal_extremities: false,
            assemble: true,
        }
    }
}

impl GsdExtrapolate {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.boundary
            .iter()
            .chain(self.extrapolated.iter())
            .chain(self.up_to.iter())
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.boundary
            .iter_mut()
            .chain(self.extrapolated.iter_mut())
            .chain(self.up_to.iter_mut())
    }
}

/// One side of a Blend.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlendEnd {
    pub curve: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<Reference>,
    #[serde(default)]
    pub continuity: SurfaceContinuity,
    /// The tangent's share of the distance between the curves.
    pub tension: f64,
    /// Leave the support the other way.
    #[serde(default)]
    pub flip: bool,
    /// The closing point of a closed curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closing: Option<Reference>,
    /// The support loses its part on the blend's side of the curve and is
    /// joined to the blend (Trim first / second support).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trim: bool,
    /// Points of the curve, each joined to the point of the other side with
    /// the same place in its list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coupled: Vec<Reference>,
    /// How the tension runs along the curve, from `tension` to
    /// `tension_end`; on a closed curve there and back.
    #[serde(default, skip_serializing_if = "is_constant")]
    pub tension_law: SweepLaw,
    #[serde(
        default = "crate::gsd_surface::one",
        skip_serializing_if = "crate::gsd_surface::is_one"
    )]
    pub tension_end: f64,
    /// With curvature: the rate at which the support's bend changes is met too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rate: bool,
    /// How much longer the blend runs on before it turns; 0 as the tension
    /// gives it.
    #[serde(default, skip_serializing_if = "is_nothing")]
    pub bulge: f64,
    /// The start and the end of the curve: the blend's border goes on along the
    /// border of the support there.
    #[serde(default, skip_serializing_if = "is_square")]
    pub led: [bool; 2],
}

fn is_nothing(x: &f64) -> bool {
    *x == 0.0
}

fn is_square(x: &[bool; 2]) -> bool {
    *x == [false; 2]
}

fn is_constant(x: &SweepLaw) -> bool {
    *x == SweepLaw::Constant
}

impl BlendEnd {
    fn form(&self) -> ops::BlendForm {
        ops::BlendForm {
            rate: self.rate,
            bulge: self.bulge,
            ends: self.led.map(|b| match b {
                true => ops::Led::Border,
                false => ops::Led::Square,
            }),
        }
    }

    fn pull(&self) -> Option<(f64, kangal_kernel::gsd_surface::AngleLaw)> {
        (!is_constant(&self.tension_law)).then(|| (self.tension_end, self.tension_law.kernel()))
    }
}

impl Default for BlendEnd {
    fn default() -> Self {
        BlendEnd {
            curve: None,
            support: None,
            continuity: SurfaceContinuity::Tangent,
            tension: 1.0,
            flip: false,
            closing: None,
            trim: false,
            coupled: Vec::new(),
            tension_law: SweepLaw::Constant,
            tension_end: 1.0,
            rate: false,
            bulge: 0.0,
            led: [false; 2],
        }
    }
}

/// A Blend.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GsdBlend {
    pub first: BlendEnd,
    pub second: BlendEnd,
}

impl GsdBlend {
    fn refs(&self) -> impl Iterator<Item = &Reference> {
        [&self.first, &self.second].into_iter().flat_map(|e| {
            e.curve
                .iter()
                .chain(e.support.iter())
                .chain(e.closing.iter())
                .chain(&e.coupled)
        })
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.refs().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [&mut self.first, &mut self.second]
            .into_iter()
            .flat_map(|e| {
                (e.curve.iter_mut())
                    .chain(&mut e.support)
                    .chain(&mut e.closing)
                    .chain(&mut e.coupled)
            })
    }
}

/// The sheet a surface reference stands for: a whole sheet, or one face
/// of any body (as a sheet of its own); with the owner feature and, for
/// every face of the sheet, the face of the owner's body.
pub(crate) struct Surface {
    pub(crate) sheet: Solid,
    /// Face names of the sheet (copied names of the owner's faces).
    pub(crate) names: Vec<FaceName>,
    pub(crate) owner: FeatureId,
    /// For every face of the sheet, the face of the owner's body.
    faces: Vec<usize>,
}

pub(crate) fn surface_of(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<Surface, Failure> {
    match r {
        Reference::Plane(id) => {
            let body = crate::operations::input(doc, built, r, body_of)?;
            if body.solid.kind() != Some(BodyKind::Sheet) {
                return Err("err_offset_not_surface".into());
            }
            Ok(Surface {
                sheet: body.solid.clone(),
                names: body.faces.clone(),
                owner: *id,
                faces: (0..body.solid.faces.len()).collect(),
            })
        }
        Reference::Sub(name) => {
            let owner = *r.features().last().ok_or("err_ref_missing")?;
            let body = body_of(owner).ok_or("err_upstream")?;
            let SubRef::Face(f) = body.resolve(name)? else {
                return Err("err_offset_not_surface".into());
            };
            let one = kangal_kernel::body::extract_faces(&body.solid, &[f])
                .map_err(|_| "err_offset_not_surface")?;
            Ok(Surface {
                sheet: one.sheet,
                names: vec![body.faces[f]],
                owner,
                faces: vec![f],
            })
        }
        _ => Err("err_offset_not_surface".into()),
    }
}

/// The face of `surface` a face reference stands for.
fn face_in(
    surface: &Surface,
    body_of: BodyOf,
    r: &Reference,
    wrong: &'static str,
) -> Result<usize, Failure> {
    let Reference::Sub(name) = r else {
        return Err(wrong.into());
    };
    if r.features().last() != Some(&surface.owner) {
        return Err(wrong.into());
    }
    let body = body_of(surface.owner).ok_or("err_upstream")?;
    let SubRef::Face(f) = body.resolve(name)? else {
        return Err(wrong.into());
    };
    surface
        .faces
        .iter()
        .position(|&x| x == f)
        .ok_or_else(|| wrong.into())
}

fn offset_failure(e: SheetOffsetError) -> Failure {
    let key = match &e {
        SheetOffsetError::SharpEdge { .. } => "err_offset_sharp",
        SheetOffsetError::DistanceJump { .. } => "err_offset_jump",
        SheetOffsetError::Isolated { .. } => "err_offset_isolated",
        SheetOffsetError::Curvature { .. } => "err_offset_curvature",
        SheetOffsetError::BadValue(_) => "err_offset_value",
        SheetOffsetError::InvalidInput(_) => "err_offset_not_surface",
        SheetOffsetError::Unsupported { .. }
        | SheetOffsetError::NotFitted { .. }
        | SheetOffsetError::Edge { .. }
        | SheetOffsetError::Heal(_)
        | SheetOffsetError::InvalidResult(_) => {
            return Failure {
                key: "err_gsd_failed",
                detail: Some(Detail::raw(e.to_string())),
            }
        }
    };
    key.into()
}

/// `sheet` moved face by face. A surface with sharp edges and fixed distances
/// is moved as a whole, its faces run on to where they meet.
fn moved(
    sheet: &Solid,
    per_face: &[FaceOffset],
    deviation: Option<f64>,
) -> Result<ops::OffsetSheet, Failure> {
    let sharp = match ops::offset_sheet(sheet, per_face, deviation) {
        Err(e @ SheetOffsetError::SharpEdge { .. }) => e,
        made => return made.map_err(offset_failure),
    };
    let fixed: Option<Vec<f64>> = (per_face.iter())
        .map(|o| match o {
            FaceOffset::Constant(d) => Some(*d),
            FaceOffset::Variable => None,
        })
        .collect();
    let by = fixed.ok_or_else(|| offset_failure(sharp))?;
    let made = kangal_kernel::shell::offset_corners(sheet, &by).map_err(|e| Failure {
        key: "err_offset_corners",
        detail: Some(Detail::raw(e.to_string())),
    })?;
    Ok(ops::OffsetSheet {
        faces: (0..made.faces.len()).collect(),
        sheet: made,
        deviation: 0.0,
    })
}

/// The surface an Offset moves: its own without the faces left out.
fn offset_input(
    doc: &Document,
    built: &Build,
    def: &GsdOffset,
    body_of: BodyOf,
) -> Result<Surface, Failure> {
    let r = def.surface.as_ref().ok_or("err_gsd_missing")?;
    let mut surface = surface_of(doc, built, body_of, r)?;
    if !def.distance.is_finite() {
        return Err("err_offset_value".into());
    }
    // Sub-elements to remove.
    if def.mode == OffsetMode::Offset && !def.removed.is_empty() {
        let mut gone = Vec::new();
        for r in &def.removed {
            gone.push(face_in(&surface, body_of, r, "err_offset_removed_face")?);
        }
        let kept: Vec<usize> = (0..surface.sheet.faces.len())
            .filter(|f| !gone.contains(f))
            .collect();
        if kept.is_empty() {
            return Err("err_offset_all_removed".into());
        }
        let ex = kangal_kernel::body::extract_faces(&surface.sheet, &kept)
            .map_err(|_| "err_offset_removed_split")?;
        surface.names = ex.faces.iter().map(|&f| surface.names[f]).collect();
        surface.faces = ex.faces.iter().map(|&f| surface.faces[f]).collect();
        surface.sheet = ex.sheet;
    }
    Ok(surface)
}

/// The sheet an Offset makes, named for `feature`.
pub fn offset(
    doc: &Document,
    built: &Build,
    def: &GsdOffset,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let surface = offset_input(doc, built, def, body_of)?;
    let sign = if def.reversed { -1.0 } else { 1.0 };
    if let Some(r) = def
        .over
        .as_ref()
        .filter(|_| def.mode == OffsetMode::Variable)
    {
        let top = offset_plies::top(doc, built, r, body_of)?;
        let by = |p: glam::DVec3| top.along_normal(p) + sign * def.distance;
        let made = ops::offset_sheet_by(&surface.sheet, &by).map_err(offset_failure)?;
        let names = made.faces.iter().map(|&f| (surface.names[f], 1));
        let names = crate::operations::copied(names, feature);
        return Ok(Body::new(made.sheet, names));
    }
    let along = def.along.as_ref();
    if let Some(law) = along.filter(|_| def.mode == OffsetMode::Variable) {
        let distance = law.distance(doc, built, def.distance, body_of)?;
        let made = ops::offset_sheet_by(&surface.sheet, &|p| sign * distance(p))
            .map_err(offset_failure)?;
        let names = made.faces.iter().map(|&f| (surface.names[f], 1));
        let names = crate::operations::copied(names, feature);
        return Ok(Body::new(made.sheet, names));
    }
    let mut per_face = vec![FaceOffset::Constant(sign * def.distance); surface.sheet.faces.len()];
    if def.mode == OffsetMode::Variable {
        for p in &def.parts {
            let f = face_in(&surface, body_of, &p.face, "err_offset_part_face")?;
            per_face[f] = if p.variable {
                FaceOffset::Variable
            } else {
                if !p.distance.is_finite() {
                    return Err("err_offset_value".into());
                }
                FaceOffset::Constant(sign * p.distance)
            };
        }
    }
    let deviation = (def.mode == OffsetMode::Rough).then_some(def.deviation);
    if let Some(d) = deviation {
        if !(d.is_finite() && d > 0.0) {
            return Err("err_offset_deviation".into());
        }
    }
    let both = def.both_sides && def.mode != OffsetMode::Variable;
    if both && def.distance == 0.0 {
        return Err("err_offset_value".into());
    }
    let made = moved(&surface.sheet, &per_face, deviation)?;
    let copy = |faces: &[usize], number: u32| -> Vec<(FaceName, u32)> {
        faces.iter().map(|&f| (surface.names[f], number)).collect()
    };
    if both {
        let other: Vec<FaceOffset> = per_face
            .iter()
            .map(|o| match o {
                FaceOffset::Constant(d) => FaceOffset::Constant(-d),
                v => *v,
            })
            .collect();
        let second = moved(&surface.sheet, &other, deviation)?;
        let solid = Solid::side_by_side(&[&made.sheet, &second.sheet]);
        let mut names = copy(&made.faces, 1);
        names.extend(copy(&second.faces, 2));
        return Ok(Body::new(
            solid,
            crate::operations::copied(names.into_iter(), feature),
        ));
    }
    Ok(Body::new(
        made.sheet,
        crate::operations::copied(copy(&made.faces, 1).into_iter(), feature),
    ))
}

fn extrapolate_failure(e: ExtrapolateError) -> Failure {
    let key = match &e {
        ExtrapolateError::NoEdges => "err_gsd_missing",
        ExtrapolateError::NotBoundary(_) => "err_extrapolate_not_boundary",
        ExtrapolateError::Unreached => "err_extrapolate_unreached",
        ExtrapolateError::NotThrough(_) => "err_extrapolate_not_through",
        ExtrapolateError::NoEnd => "err_extrapolate_no_end",
        ExtrapolateError::TooFar => "err_extrapolate_too_far",
        ExtrapolateError::BadValue(_) => "err_extrapolate_length",
        _ => {
            return Failure {
                key: "err_gsd_failed",
                detail: Some(Detail::raw(e.to_string())),
            }
        }
    };
    key.into()
}

/// An Up to element: a plane goes on for ever, a surface ends at its border.
pub(crate) enum UpTo {
    Plane(kangal_kernel::geom::Plane),
    Surface(Solid),
}

pub(crate) fn up_to(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: Option<&Reference>,
) -> Result<UpTo, Failure> {
    let r = r.ok_or("err_gsd_missing")?;
    if let Ok(plane) = crate::wireframe::plane(doc, built, body_of, r) {
        return Ok(UpTo::Plane(plane));
    }
    let surface = surface_of(doc, built, body_of, r).map_err(|_| "err_extrapolate_up_to")?;
    Ok(UpTo::Surface(surface.sheet))
}

/// The sheet (or wire) an Extrapolate makes, named for `feature`.
pub fn extrapolate(
    doc: &Document,
    built: &Build,
    def: &GsdExtrapolate,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let r = def.extrapolated.as_ref().ok_or("err_gsd_missing")?;
    if def.boundary.is_empty() {
        return Err("err_gsd_missing".into());
    }
    let to = match def.limit {
        ExtrapolateLimit::Length => None,
        ExtrapolateLimit::UpTo => Some(up_to(doc, built, body_of, def.up_to.as_ref())?),
    };
    let limit = match &to {
        None => Limit::Length(def.length),
        Some(UpTo::Plane(plane)) => Limit::UpTo(*plane),
        Some(UpTo::Surface(sheet)) => Limit::UpToSheet(sheet),
    };
    let spec = ExtrapolateSpec {
        limit,
        continuity: def.continuity.kernel(),
        bending: def.bend.kernel(),
        extremities: if def.normal_extremities {
            Extremities::Normal
        } else {
            Extremities::Tangent
        },
        assemble: def.assemble,
    };
    let input = crate::operations::input(doc, built, r, body_of)?;
    let owner = *r.features().last().ok_or("err_ref_missing")?;
    match input.solid.kind() {
        Some(BodyKind::Wire) => {
            let [end] = def.boundary.as_slice() else {
                return Err("err_extrapolate_one_end".into());
            };
            let near = crate::wireframe::point(doc, built, body_of, end)?;
            let made =
                ops::extrapolate_curve(&input.solid, near, &spec).map_err(extrapolate_failure)?;
            let pieces: Vec<_> = made
                .body
                .edges
                .iter()
                .map(|e| (e.curve.clone(), [e.t0, e.t1]))
                .collect();
            crate::wireframe::wire_body(feature, &pieces)
        }
        _ => {
            let mut edges = Vec::new();
            for b in &def.boundary {
                let Reference::Sub(name) = b else {
                    return Err("err_extrapolate_boundary".into());
                };
                if b.features().last() != Some(&owner) {
                    return Err("err_extrapolate_boundary".into());
                }
                match input.resolve(name)? {
                    SubRef::Edge(e) => edges.push(e),
                    _ => return Err("err_extrapolate_boundary".into()),
                }
            }
            let made =
                ops::extrapolate_sheet(&input.solid, &edges, &spec).map_err(extrapolate_failure)?;
            let mut names = Vec::new();
            let mut sides = 0u32;
            for o in &made.origins {
                names.push(match *o {
                    ops::ExtOrigin::Input(f) => input.faces[f].copied(feature, 1),
                    ops::ExtOrigin::Extension(_) => {
                        sides += 1;
                        FaceName::new(feature, Role::Side, ElementId(sides), 0)
                    }
                });
            }
            Ok(Body::new(made.body, names))
        }
    }
}

fn blend_trim_failure(e: ops::TrimError) -> Failure {
    let detail = Some(Detail::raw(e.to_string()));
    let key = match e {
        ops::TrimError::Blend(e) => return blend_failure(e),
        ops::TrimError::NoSupport { .. } => return "err_blend_trim_support".into(),
        ops::TrimError::Cut {
            side,
            error: ops::CutAlongError::EndsInside,
        } => {
            return Failure {
                key: "err_blend_trim_ends",
                detail: Some(Detail::raw(format!("curve {}", side + 1))),
            }
        }
        ops::TrimError::Cut { .. } => "err_blend_trim_cut",
        ops::TrimError::Join(_) => "err_blend_trim_join",
    };
    Failure { key, detail }
}

fn blend_failure(e: BlendError) -> Failure {
    let key = match &e {
        BlendError::NoSupport { .. } => "err_blend_support",
        BlendError::OffSupport { side, distance } => {
            return Failure {
                key: "err_blend_off_support",
                detail: Some(Detail::raw(format!("curve {}: {distance:.4} mm", side + 1))),
            }
        }
        BlendError::NoBorder { side } => {
            return Failure {
                key: "err_blend_no_border",
                detail: Some(Detail::raw(format!("curve {}", side + 1))),
            }
        }
        BlendError::Mixed => "err_blend_mixed",
        BlendError::Coupling { pair } => {
            return Failure {
                key: "err_blend_coupling",
                detail: Some(Detail::raw(format!("pair {}", pair + 1))),
            }
        }
        BlendError::BadValue(_) => "err_blend_tension",
        BlendError::Degenerate => "err_blend_degenerate",
        BlendError::NotFitted { .. } | BlendError::InvalidResult(_) => {
            return Failure {
                key: "err_gsd_failed",
                detail: Some(Detail::raw(e.to_string())),
            }
        }
    };
    key.into()
}

/// The sheet a Blend makes, named for `feature`.
pub fn blend(
    doc: &Document,
    built: &Build,
    def: &GsdBlend,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let side = |e: &BlendEnd| -> Result<
        (
            kangal_kernel::gsd_surface::Chain,
            Option<Surface>,
            Option<DVec3>,
        ),
        Failure,
    > {
        let r = e.curve.as_ref().ok_or("err_gsd_missing")?;
        let mut geo = crate::wireframe::Geo::default();
        crate::wireframe::gather(doc, built, body_of, r, &mut geo)?;
        if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
            return Err("err_blend_curve".into());
        }
        let chain = kangal_kernel::gsd_surface::chain(&geo.curves)
            .map_err(|_| Failure::from("err_gsd_surface_chain"))?;
        let support = match &e.support {
            Some(s) if e.trim || e.continuity != SurfaceContinuity::Point => {
                Some(surface_of(doc, built, body_of, s)?)
            }
            _ => None,
        };
        let closing = match &e.closing {
            Some(p) => Some(crate::wireframe::point(doc, built, body_of, p)?),
            None => None,
        };
        Ok((chain, support, closing))
    };
    let (c1, s1, p1) = side(&def.first)?;
    let (c2, s2, p2) = side(&def.second)?;
    // Without a support a side is point continuous.
    let continuity = |e: &BlendEnd, s: &Option<Surface>| {
        if s.is_some() {
            e.continuity.kernel()
        } else {
            Continuity::Point
        }
    };
    let a = ops::BlendSide {
        curve: &c1,
        support: s1.as_ref().map(|s| &s.sheet),
        continuity: continuity(&def.first, &s1),
        tension: def.first.tension,
        tension_end: def.first.pull(),
        flip: def.first.flip,
        closing: p1,
        form: def.first.form(),
    };
    let b = ops::BlendSide {
        curve: &c2,
        support: s2.as_ref().map(|s| &s.sheet),
        continuity: continuity(&def.second, &s2),
        tension: def.second.tension,
        tension_end: def.second.pull(),
        flip: def.second.flip,
        closing: p2,
        form: def.second.form(),
    };
    let (first, second) = (&def.first.coupled, &def.second.coupled);
    if first.len() != second.len() {
        return Err("err_blend_coupled_count".into());
    }
    let at = |r: &Reference| crate::wireframe::point(doc, built, body_of, r);
    let pairs = (first.iter().zip(second))
        .map(|(p, q)| Ok([at(p)?, at(q)?]))
        .collect::<Result<Vec<_>, Failure>>()?;
    let coupling = if pairs.is_empty() {
        ops::BlendSpec::Ratio
    } else {
        ops::BlendSpec::Points(pairs)
    };
    let own = |i: usize| FaceName::new(feature, Role::Side, ElementId(i as u32 + 1), 0);
    let trim = [def.first.trim, def.second.trim];
    if trim == [false; 2] {
        let solid = ops::blend([&a, &b], coupling).map_err(blend_failure)?;
        let names = (0..solid.faces.len()).map(own).collect();
        return Ok(Body::new(solid, names));
    }
    let made = ops::blend_trimmed([&a, &b], coupling, trim).map_err(blend_trim_failure)?;
    // The blend's faces are named as without trimming; those of a support
    // are copies of its own.
    let supports = [&s1, &s2];
    let left = made.faces.iter().filter_map(|f| match *f {
        ops::BlendFace::Support { side, face } => {
            let names = &supports[side].as_ref()?.names;
            Some((names[face], side as u32 + 1))
        }
        ops::BlendFace::Blend(_) => None,
    });
    let mut left = crate::operations::copied(left, feature).into_iter();
    let names = made
        .faces
        .iter()
        .filter_map(|f| match *f {
            ops::BlendFace::Blend(i) => Some(own(i)),
            ops::BlendFace::Support { .. } => left.next(),
        })
        .collect();
    Ok(Body::new(made.joined, names))
}
