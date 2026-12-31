// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cutting-surface tools (docs/design/cutting-tools.md):
//!
//! - **Split** of Surface Design ([`SurfaceSplit`]): a surface or a
//!   curve cut by a cutting element, one side kept. A geometry feature.
//! - **Trim** ([`Trim`]): two surfaces (or two curves) cut by each other,
//!   each keeping one side, the kept pieces joined into one surface (or
//!   curve). A geometry feature.
//! - **Split** of Part Design ([`Split`]): the body's solid cut by a plane,
//!   a planar face or a surface, one side kept.
//! - **Thick Surface** ([`ThickSurface`]): a surface thickened into a solid
//!   added to the body.
//! - **Close Surface** ([`CloseSurface`]): a closed surface (or one whose
//!   openings are planar) filled into a solid added to the body.
//!
//! Sides, as measured: the side a cutter's
//! normal points to is the kept side by default (a surface's orientation
//! 1, Part Design's positive side); `other_side` keeps the other. A plane
//! cuts as a square sheet larger than the element. A curve split by a
//! plane keeps, by default, the side opposite the plane's normal; a curve
//! split by a surface keeps the piece that holds the curve's start (both
//! are measured). A curve split by curves or points keeps the piece from its
//! start to the first cut, or with Other side the piece from the last cut
//! to its end ([`cut::split_curve`], measured: a line cut at two points
//! keeps neither the middle piece).
//!
//! Names: a kept face (or edge) is the input face copied by the feature
//! ([`FaceName::copied`]: copy 1 the element, copy 2 the cutter or the
//! second element), so it keeps its name while the inputs change. The
//! faces a Part Design Split closes the solid with are the cutter's faces,
//! copied; a plane's face is `Side` 0 of the feature. A thick surface's
//! faces are `EndCap` (the offset along the normal) and `StartCap` (the
//! other) of element `k + 1` for surface face `k`, its walls `Side` of
//! element `1000 (k + 1) + j`; a closed surface's caps `EndCap` of element
//! `k + 1`.

use crate::body::{self, Body, Detail, Failure};
use crate::build::Build;
use crate::command::SelItem;
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::{FaceName, Role};
use crate::operations::BodyOf;
use crate::sketch::ElementId;
use crate::transformation::Geometry;
use kangal_kernel::boolean::split::{self as cut, Keep, SplitError};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::gsd_ops::{self as ops, CutAlongError};
use kangal_kernel::surface_solid::{self, CloseError, SlabFace, ThickenError};
use kangal_kernel::wall_corners::WallCorners;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use crate::surface_trim::{trim, Trim, TrimNext, TrimPiece, TrimPieces};

/// Part Design's Split: the body's solid cut by `cutter`, the side its normal
/// points to kept (the positive side), or the other.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Split {
    /// A plane, a planar face or a whole surface; `None` until one is
    /// picked.
    pub cutter: Option<Reference>,
    /// Keep the side the cutter's normal points away from (the arrow
    /// clicked, the negative side).
    pub other_side: bool,
    /// More cutting elements, each cutting what the others leave.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<crate::pieces::SplitTool>,
    /// Every piece is kept, each in a body of its own; this body keeps the one
    /// the sides say (docs/adr/0013-several-bodies.md).
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub all: bool,
    /// With `all`: the width the cut takes away (mm), half on each side.
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub gap: f64,
    /// The keys of the pieces that were given a body, also of those whose body
    /// was deleted since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<Vec<u32>>,
}

impl Split {
    pub fn new() -> Split {
        Split::default()
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let more = self.more.iter().map(|t| &t.cutter);
        self.cutter.iter().chain(more).flat_map(|r| r.features())
    }
}

/// Thick Surface: a surface thickened into a solid added to the body: `first`
/// along the surface's normal (the first offset, the top), `second` against
/// it; `flip` swaps the direction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThickSurface {
    /// mm (parameter `First`).
    pub first: f64,
    /// mm (parameter `Second`).
    pub second: f64,
    /// A whole surface; `None` until one is picked.
    pub surface: Option<Reference>,
    /// The first offset goes against the normal (the flipped arrow).
    pub flip: bool,
    /// Faces of the surface with offsets of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<FaceOffsets>,
    /// How the outer side of an edge between two faces is closed.
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub corners: Corners,
}

/// The outer corners of a thickened surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corners {
    /// A notch between the slabs of the two faces.
    #[default]
    Open,
    /// The moved faces run on until they meet.
    Mitred,
    /// A round about the edge.
    Round,
}

impl Corners {
    pub const ALL: [Corners; 3] = [Corners::Open, Corners::Mitred, Corners::Round];

    fn kernel(self) -> WallCorners {
        match self {
            Corners::Open => WallCorners::Open,
            Corners::Mitred => WallCorners::Mitred,
            Corners::Round => WallCorners::Round,
        }
    }
}

/// A face of a thickened surface with offsets of its own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceOffsets {
    pub face: FaceName,
    /// mm (parameter `Face.<n>\First`), directed as the surface's own.
    pub first: f64,
    /// mm (parameter `Face.<n>\Second`).
    pub second: f64,
}

impl ThickSurface {
    /// First offset 1 mm, second 0, the outer corners mitred.
    pub fn new() -> ThickSurface {
        ThickSurface {
            first: 1.0,
            second: 0.0,
            surface: None,
            flip: false,
            others: Vec::new(),
            // A field left out means a notch; new ones have none.
            corners: Corners::Mitred,
        }
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.surface.iter().flat_map(|r| r.features())
    }
}

impl Default for ThickSurface {
    fn default() -> Self {
        ThickSurface::new()
    }
}

/// Close Surface: the solid a surface bounds, added to the body.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CloseSurface {
    /// A whole surface; `None` until one is picked.
    pub surface: Option<Reference>,
}

impl CloseSurface {
    pub fn new() -> CloseSurface {
        CloseSurface::default()
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.surface.iter().flat_map(|r| r.features())
    }
}

/// Surface Design's Split: a surface or curve cut by a cutting
/// element.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SurfaceSplit {
    /// The whole surface or curve cut; `None` until one is picked.
    pub element: Option<Reference>,
    /// A plane, a planar face or a whole surface; `None` until one is
    /// picked.
    pub cutter: Option<Reference>,
    /// Keep the other side (the Other side button).
    pub other_side: bool,
    /// More cutting elements after the first (a list of cutting
    /// elements): the result of the cuts before is cut by each in turn, each
    /// keeping its own side.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<SplitCut>,
    /// Cut with the cutting surfaces as they are: one that ends inside the
    /// element is not carried on past its border.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub as_it_is: bool,
    /// The pieces kept, when they were chosen one by one: the sides then
    /// have no say.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<SplitPiece>,
}

/// A piece a Split keeps: the side of every cutting element it lies on, and
/// a point of it that tells it from others on the same sides.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplitPiece {
    /// For every cutting element whether it is its other side.
    pub sides: Vec<bool>,
    /// mm. The nearest piece on these sides is meant.
    pub at: [f64; 3],
}

/// A cutting element of a Split after the first, with its side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplitCut {
    pub cutter: Reference,
    pub other_side: bool,
}

impl SurfaceSplit {
    pub fn new() -> SurfaceSplit {
        SurfaceSplit::default()
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.element
            .iter()
            .chain(self.cutter.iter())
            .chain(self.more.iter().map(|c| &c.cutter))
            .flat_map(|r| r.features())
    }

    /// Every cutting element with its side, the first one first.
    pub fn cuts(&self) -> Vec<(Reference, bool)> {
        self.cutter
            .iter()
            .map(|r| (r.clone(), self.other_side))
            .chain(self.more.iter().map(|c| (c.cutter.clone(), c.other_side)))
            .collect()
    }

    /// Sets the cutting elements and their sides, the first one first.
    pub fn set_cuts(&mut self, cuts: &[(Reference, bool)]) {
        match cuts.split_first() {
            None => {
                self.cutter = None;
                self.more.clear();
            }
            Some(((r, side), rest)) => {
                self.cutter = Some(r.clone());
                self.other_side = *side;
                self.more = rest
                    .iter()
                    .map(|(cutter, other_side)| SplitCut {
                        cutter: cutter.clone(),
                        other_side: *other_side,
                    })
                    .collect();
            }
        }
    }

    /// The same Split keeping the other side of every cutting element
    /// (Keep both sides makes it as a second feature).
    pub fn other_sides(&self) -> SurfaceSplit {
        let cuts: Vec<(Reference, bool)> = self.cuts().into_iter().map(|(r, s)| (r, !s)).collect();
        let mut out = self.clone();
        out.set_cuts(&cuts);
        out
    }
}

/// The inputs a new feature hides, as usual: the element of a Split,
/// every element of a Trim, the supports a Blend or a Fillet trims. The owner of
/// a face is one of them: a solid among them is not to be hidden.
pub fn hidden_inputs(kind: &crate::doc::FeatureKind) -> Vec<FeatureId> {
    use crate::doc::FeatureKind;
    let whole = |r: &Option<Reference>| match r {
        Some(Reference::Plane(id)) => Some(*id),
        _ => None,
    };
    match kind {
        FeatureKind::SurfaceSplit(x) => whole(&x.element).into_iter().collect(),
        FeatureKind::Trim(x) => x
            .elements()
            .filter_map(|r| whole(&Some(r.clone())))
            .collect(),
        FeatureKind::Blend(x) => [&x.first, &x.second]
            .into_iter()
            .filter(|e| e.trim)
            .filter_map(|e| whole(&e.support))
            .collect(),
        // Both change: the result holds the two of them.
        FeatureKind::MatchSurface(x) if x.both => [&x.edge, &x.target]
            .into_iter()
            .flatten()
            .filter_map(|r| r.features().last().copied())
            .collect(),
        FeatureKind::SurfaceFillet(x) => x.taken(),
        FeatureKind::SkinFillet(x) => whole(&x.surface).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// What a pick in a box stands for. A face or edge of a surface or curve
/// result stands for the result that was clicked (a click selects the whole
/// surface), whatever feature its name comes from: a joined or copied face
/// is named after an input, which may be hidden. A plane, a face of a
/// solid (Part Design's planar cutters) and a sketch element are
/// themselves.
#[doc(hidden)]
pub fn whole(cx: &dyn crate::command::ModelCx, item: &SelItem) -> Option<Reference> {
    if let SelItem::Sub { feature, .. } = item {
        if cx
            .doc()
            .feature(*feature)
            .is_some_and(|f| f.kind.is_geometry_feature())
        {
            return Some(Reference::Plane(*feature));
        }
    }
    crate::transformation::reference_of(item)
}

pub(crate) fn keep(other: bool) -> Keep {
    if other {
        Keep::Back
    } else {
        Keep::Front
    }
}

/// A kernel refusal as the feature's message.
pub(crate) fn split_failed(e: SplitError) -> Failure {
    match e {
        SplitError::Kind => "err_cut_kind".into(),
        SplitError::InvalidInput { .. } => "err_cut_invalid".into(),
        SplitError::NoIntersection => "err_cut_no_intersection".into(),
        SplitError::Empty => "err_cut_empty".into(),
        SplitError::NotThrough => "err_cut_not_through".into(),
        SplitError::Undecided => "err_cut_undecided".into(),
        SplitError::Boolean(e) => Failure {
            key: "err_cut_failed",
            detail: Some(Detail::raw(e.to_string())),
        },
    }
}

/// A cutting element: the sheet with its face names, and whether it is a
/// plane (made as a square sheet around `around`).
pub(crate) struct Cutter {
    pub body: Body,
    pub plane: bool,
}

/// The cutter `r` of feature `me`: a whole surface (its faces copied as
/// copy 2), or a plane, a reference plane or a planar face, made a square
/// sheet larger than `around`.
pub(crate) fn cutter(
    doc: &Document,
    built: &Build,
    r: &Reference,
    me: Option<FeatureId>,
    body_of: BodyOf,
    around: &Solid,
) -> Result<Cutter, Failure> {
    let feature = me.unwrap_or(FeatureId(0));
    if let Reference::Plane(id) = r {
        if doc
            .feature(*id)
            .is_some_and(|f| f.kind.is_geometry_feature())
        {
            let b = body_of(*id).ok_or("err_upstream")?;
            if b.solid.kind() != Some(BodyKind::Sheet) {
                return Err("err_cut_cutter_kind".into());
            }
            let faces = crate::operations::copied(b.faces.iter().map(|n| (*n, 2)), feature);
            return Ok(Cutter {
                body: Body::new(b.solid.clone(), faces),
                plane: false,
            });
        }
    }
    // A face or edge of a surface result stands for the surface; a face of
    // a solid is a plane when it is planar.
    let owner = match r {
        Reference::Sub(_) => r.features().last().and_then(|&o| body_of(o)),
        _ => None,
    };
    if let (Some(o), Some(&id)) = (&owner, r.features().last()) {
        if matches!(o.solid.kind(), Some(BodyKind::Sheet))
            && doc
                .feature(id)
                .is_some_and(|f| f.kind.is_geometry_feature())
        {
            return cutter(doc, built, &Reference::Plane(id), me, body_of, around);
        }
    }
    let g = crate::transformation::resolve(doc, built, owner.as_deref(), me, r)?;
    let Geometry::Plane(p) = g else {
        return Err("err_cut_cutter_kind".into());
    };
    let sheet = cut::plane_cutter(p.origin, p.x.cross(p.y), around).ok_or("err_cut_failed")?;
    let names = vec![FaceName::new(feature, Role::Side, ElementId(0), 0); sheet.faces.len()];
    Ok(Cutter {
        body: Body::new(sheet, names),
        plane: true,
    })
}

/// The whole surface or curve `r` stands for (a face or edge of a result
/// stands for the result).
pub(crate) fn element(
    doc: &Document,
    built: &Build,
    r: &Reference,
    body_of: BodyOf,
) -> Result<Arc<Body>, Failure> {
    let whole = match r {
        Reference::Sub(_) => match r.features().last() {
            Some(&id)
                if doc
                    .feature(id)
                    .is_some_and(|f| f.kind.is_geometry_feature()) =>
            {
                Reference::Plane(id)
            }
            _ => return Err("err_gsd_op_input".into()),
        },
        r => r.clone(),
    };
    crate::operations::input(doc, built, &whole, body_of)
}

/// `element` cut by `cutter`, the side `side` kept (a sheet), or the side
/// the curve rule gives (a wire; `plane`: the cutter is one): the kept sheet or wire with its names.
fn cut_element(
    element: &Body,
    cutter: &Body,
    plane: bool,
    other: bool,
    feature: FeatureId,
) -> Result<Body, Failure> {
    match element.solid.kind() {
        Some(BodyKind::Sheet) => {
            let made =
                cut::split(&element.solid, &cutter.solid, keep(other)).map_err(split_failed)?;
            let names = made.history.faces.iter().map(|o| match o.source.operand {
                kangal_kernel::boolean::Operand::A => (element.faces[o.source.face], 1),
                kangal_kernel::boolean::Operand::B => (cutter.faces[o.source.face], 2),
            });
            let faces = crate::operations::copied(names, feature);
            Ok(Body::new(made.body, faces))
        }
        Some(BodyKind::Wire) => {
            // A plane keeps the side opposite its normal; a surface the
            // piece that holds the curve's start (measured).
            let side = if plane {
                keep(!other)
            } else {
                let e = element.solid.edges.first().ok_or("err_cut_kind")?;
                let start = cut::side_of(&cutter.solid, e.eval(e.t0))
                    .or_else(|| cut::side_of(&cutter.solid, e.eval(e.t1)).map(Keep::other))
                    .ok_or("err_cut_undecided")?;
                if other {
                    start.other()
                } else {
                    start
                }
            };
            let pieces =
                cut::split_wire(&element.solid, &cutter.solid, side).map_err(split_failed)?;
            kept_wire(element, pieces, feature)
        }
        _ => Err("err_cut_kind".into()),
    }
}

/// The kept pieces of a curve as one wire, each edge named after the input
/// edge it is a piece of, copied by `feature`.
pub(crate) fn kept_wire(
    input: &Body,
    pieces: cut::WirePieces,
    feature: FeatureId,
) -> Result<Body, Failure> {
    let curves: Vec<_> = pieces.iter().map(|(c, t, _)| (c.clone(), *t)).collect();
    let wire = kangal_kernel::body::wire(&curves).map_err(|_| Failure::from("err_cut_failed"))?;
    let names = pieces
        .iter()
        .map(|p| (crate::operations::edge_name(input, p.2, feature), 1));
    Ok(crate::operations::named_wire(wire, names, feature))
}

/// The curves and points `r` stands for when it cuts a curve (a
/// Split by a curve or a point): a curve result, a sketch, a
/// reference line or point, a point result, an edge or a vertex. `None`
/// when `r` is a plane, a face or a surface, which cut as a sheet
/// ([`cutter`]).
fn curve_cutter(
    doc: &Document,
    built: &Build,
    r: &Reference,
    body_of: BodyOf,
) -> Option<crate::wireframe::Geo> {
    let mut geo = crate::wireframe::Geo::default();
    crate::wireframe::gather(doc, built, body_of, r, &mut geo).ok()?;
    let curves = geo.planes.is_empty()
        && geo.faces.is_empty()
        && !(geo.curves.is_empty() && geo.points.is_empty());
    curves.then_some(geo)
}

/// The surface or curve a Surface Design Split makes.
pub fn surface_split(
    doc: &Document,
    built: &Build,
    def: &SurfaceSplit,
    feature: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let er = def.element.as_ref().ok_or("err_gsd_split_no_element")?;
    let cuts = def.cuts();
    if cuts.is_empty() {
        return Err("err_gsd_split_no_cutter".into());
    }
    for (k, (cr, _)) in cuts.iter().enumerate() {
        if er.features() == cr.features() || cuts[..k].iter().any(|(c, _)| c == cr) {
            return Err("err_cut_same".into());
        }
    }
    let element = element(doc, built, er, body_of)?;
    let cut = Cut {
        doc,
        built,
        def,
        feature,
        body_of,
    };
    if !def.pieces.is_empty() {
        return crate::cut_pieces::kept(&cut, element);
    }
    // Each cutting element cuts what the ones before it kept.
    let mut kept = element;
    for (cr, other) in &cuts {
        kept = Arc::new(cut.by(&kept, cr, *other)?);
    }
    Ok(Arc::unwrap_or_clone(kept))
}

/// What a Split cuts with, for its cuts one by one.
pub(crate) struct Cut<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) built: &'a Build,
    pub(crate) def: &'a SurfaceSplit,
    pub(crate) feature: Option<FeatureId>,
    pub(crate) body_of: BodyOf<'a>,
}

impl Cut<'_> {
    /// The curves and points `r` stands for when it cuts as such.
    pub(crate) fn curves(&self, r: &Reference) -> Option<crate::wireframe::Geo> {
        curve_cutter(self.doc, self.built, r, self.body_of)
    }

    /// `element` cut by `r`, one side kept.
    pub(crate) fn by(&self, element: &Body, r: &Reference, other: bool) -> Result<Body, Failure> {
        let me = self.feature.unwrap_or(FeatureId(0));
        let geo = self.curves(r);
        if element.solid.kind() == Some(BodyKind::Wire) {
            if let Some(geo) = geo {
                let pieces = cut::split_curve(&element.solid, &geo.curves, &geo.points, other)
                    .map_err(split_failed)?;
                return kept_wire(element, pieces, me);
            }
        } else if let Some(geo) = geo.filter(|g| !g.curves.is_empty() && g.points.is_empty()) {
            // A curve on the surface.
            let sheet = ops::curve_cutter(&element.solid, &geo.curves, !self.def.as_it_is)
                .map_err(along_failed)?;
            let names = vec![FaceName::new(me, Role::Side, ElementId(0), 0); sheet.faces.len()];
            return cut_element(element, &Body::new(sheet, names), false, other, me);
        }
        let (doc, built, body_of) = (self.doc, self.built, self.body_of);
        let cutter = cutter(doc, built, r, self.feature, body_of, &element.solid)?;
        let cut = |sheet: &Body| cut_element(element, sheet, cutter.plane, other, me);
        if cutter.plane || self.def.as_it_is {
            cut(&cutter.body)
        } else {
            crate::cutter_reach::cut_through(element, &cutter.body, me, cut)
        }
    }
}

/// Why a surface is not cut along a curve, as the feature's message.
fn along_failed(e: CutAlongError) -> Failure {
    let detail = |key, text: String| Failure {
        key,
        detail: Some(Detail::raw(text)),
    };
    match e {
        CutAlongError::EndsInside => "err_cut_curve_ends".into(),
        CutAlongError::NoRibbon => "err_cut_curve_corner".into(),
        CutAlongError::Several => "err_cut_curve_runs".into(),
        CutAlongError::Off { gap, .. } if gap.is_finite() => {
            detail("err_cut_curve_off", format!("{gap:.3} mm"))
        }
        CutAlongError::Off { .. } => "err_cut_curve_off".into(),
        CutAlongError::Split(e) => split_failed(e),
    }
}

/// The body's solid after a Part Design Split; `note` tells what was left out.
pub fn split_noted(
    doc: &Document,
    built: &Build,
    def: &Split,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    if def.is_plain() {
        split(doc, built, def, feature, input, body_of)
    } else {
        crate::pieces::own(doc, built, def, feature, input, body_of, note)
    }
}

/// One cut by the first cutting element, one side kept.
fn split(
    doc: &Document,
    built: &Build,
    def: &Split,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let input = input.ok_or("err_pd_split_no_body")?;
    let r = def.cutter.as_ref().ok_or("err_pd_split_no_cutter")?;
    let cutter = cutter(doc, built, r, feature, body_of, &input.solid)?;
    let made =
        cut::split(&input.solid, &cutter.body.solid, keep(def.other_side)).map_err(split_failed)?;
    Ok(body::from_history(
        made.body,
        &made.history,
        input,
        &cutter.body,
    ))
}

/// The sheet `r` stands for as a replacing or cutting surface of feature
/// `me` (a whole surface, a plane or a planar face made a square sheet
/// larger than `around`), with the names of its faces copied by the
/// feature (Replace Face).
pub(crate) fn cutter_sheet(
    doc: &Document,
    built: &Build,
    r: &Reference,
    me: Option<FeatureId>,
    body_of: BodyOf,
    around: &Solid,
) -> Result<Body, Failure> {
    Ok(cutter(doc, built, r, me, body_of, around)?.body)
}

/// The whole surface of a thick or close surface.
fn surface(
    doc: &Document,
    built: &Build,
    r: Option<&Reference>,
    missing: &'static str,
    body_of: BodyOf,
) -> Result<Arc<Body>, Failure> {
    let body = element(doc, built, r.ok_or(missing)?, body_of)?;
    if body.solid.kind() != Some(BodyKind::Sheet) {
        return Err("err_cut_not_surface".into());
    }
    Ok(body)
}

/// The solid a Thick Surface adds to the body.
pub fn thick_tool(
    doc: &Document,
    built: &Build,
    def: &ThickSurface,
    feature: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let me = feature.unwrap_or(FeatureId(0));
    let sheet = surface(
        doc,
        built,
        def.surface.as_ref(),
        "err_pd_thick_surface_no_surface",
        body_of,
    )?;
    let directed = |first: f64, second: f64| {
        if def.flip {
            [second, first]
        } else {
            [first, second]
        }
    };
    let [front, back] = directed(def.first, def.second);
    let mut own = Vec::new();
    for o in &def.others {
        let faces = sheet
            .resolve_faces(&o.face)
            .map_err(|_| Failure::from("err_thick_surface_face"))?;
        let sides = directed(o.first, o.second);
        own.extend(faces.into_iter().map(|f| (f, sides)));
    }
    let made = surface_solid::thicken_faces(&sheet.solid, front, back, &own, def.corners.kernel())
        .map_err(|e| match e {
            ThickenError::BadThickness => Failure::from("err_thick_surface_zero"),
            ThickenError::Unsupported { .. } => Failure::from("err_thick_surface_unsupported"),
            ThickenError::TooThick { .. } => Failure::from("err_thick_surface_too_thick"),
            ThickenError::Corner { what, .. } => Failure {
                key: "err_thick_surface_corner",
                detail: Some(Detail::raw(what.to_string())),
            },
            ThickenError::DoesNotFit { faces } => Failure {
                key: "err_thick_surface_fit",
                detail: Some(Detail::join(
                    (faces.iter())
                        .filter_map(|&f| sheet.faces.get(f))
                        .map(|n| crate::body::face_words(doc, n)),
                    "; ",
                )),
            },
            ThickenError::NotSheet | ThickenError::InvalidInput(_) => {
                Failure::from("err_cut_not_surface")
            }
            ThickenError::Boolean(e) => Failure {
                key: "err_cut_failed",
                detail: Some(Detail::raw(e.to_string())),
            },
        })?;
    let element = |k: usize| ElementId(k as u32 + 1);
    let faces: Vec<FaceName> = made
        .faces
        .iter()
        .map(|t| match *t {
            SlabFace::Front { face } => FaceName::new(me, Role::EndCap, element(face), 0),
            SlabFace::Back { face } => FaceName::new(me, Role::StartCap, element(face), 0),
            SlabFace::Side { face, k } => FaceName::new(
                me,
                Role::Side,
                ElementId(1000 * (face as u32 + 1) + k as u32),
                0,
            ),
        })
        .collect::<Vec<_>>();
    let mut faces = faces;
    number(&mut faces);
    Ok(Body::new(made.solid, faces))
}

/// Names that are the same told apart by their piece number.
pub(crate) fn number(faces: &mut [FaceName]) {
    for i in 0..faces.len() {
        while faces[..i].contains(&faces[i]) {
            faces[i].piece += 1;
        }
    }
}

/// The solid a Close Surface adds to the body.
pub fn close_tool(
    doc: &Document,
    built: &Build,
    def: &CloseSurface,
    feature: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let me = feature.unwrap_or(FeatureId(0));
    let sheet = surface(
        doc,
        built,
        def.surface.as_ref(),
        "err_pd_close_surface_no_surface",
        body_of,
    )?;
    let made = surface_solid::close(&sheet.solid).map_err(|e| match e {
        CloseError::OpenBoundary => Failure::from("err_close_surface_open"),
        CloseError::NotSheet | CloseError::InvalidInput(_) => Failure::from("err_cut_not_surface"),
        CloseError::InvalidResult(d) => Failure {
            key: "err_cut_failed",
            detail: Some(Detail::raw(kangal_kernel::check::said(&d))),
        },
    })?;
    let mut faces = crate::operations::copied(sheet.faces.iter().map(|n| (*n, 1)), me);
    for k in 0..made.caps {
        faces.push(FaceName::new(me, Role::EndCap, ElementId(k as u32 + 1), 0));
    }
    Ok(Body::new(made.solid, faces))
}
