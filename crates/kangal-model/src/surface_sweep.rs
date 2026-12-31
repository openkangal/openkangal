// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface Extrude and Surface Revolve (Surface Design's Extrude and Revolve,
//! surfaces S1, docs/design/surface-extrude-revolve.md): a sketch's
//! profile, open or closed, swept into a sheet that lives in a
//! geometrical set (open-bodies.md §6).
//!
//! The profile is the sketch's standard curves cut into paths
//! ([`kangal_kernel::profile::find_paths`], gap G4): open chains, closed
//! loops, several of each; a branching profile is refused. Every face is
//! `Side` of the sketch element that swept it (a whole circle swept
//! obliquely gives two pieces of it); edges are named by their faces.
//!
//! docs/design/surface-options.md §3: in place of a whole
//! sketch the profile may be any curves (sketch elements, edges, boundaries,
//! space curves). Their faces are `Side` with the number of the curve, 1, 2,
//! ... in the order the references give them.

use crate::body::{number_pieces, Body, Detail, Failure, Word};
use crate::build::{Build, SKETCH_TOL};
use crate::doc::{Document, FeatureId, Reference, Revolution};
use crate::naming::{FaceName, Role};
use crate::sketch::{ElementId, SketchEntity};
use crate::surface_ends::Ends;
use crate::surface_turn_ends::TurnEnds;
use glam::DVec3;
use kangal_kernel::body::{extrude_sheet, BodyError};
use kangal_kernel::geom::Plane;
use kangal_kernel::gsd_surface::{extrude_curves, revolve_curves, CarryError};
use kangal_kernel::profile::{find_paths, Path, PathError};
use kangal_kernel::revolve::{revolve_sheet, RevolveError};
use kangal_kernel::wireframe::Piece;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use std::sync::Arc;

/// A Surface Extrude: the profile of `sketch` swept along a direction between
/// two lengths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfaceExtrude {
    /// The sketch whose whole profile is swept; `None` with `curves`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<FeatureId>,
    /// Curves swept in place of a sketch's profile.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<Reference>,
    /// Limit 1 (mm, parameter `FirstLimit\Length`): along the direction.
    pub first: f64,
    /// Limit 2 (mm, `SecondLimit\Length`): against it. Negative values
    /// start or end the surface on the same side as Limit 1.
    pub second: f64,
    /// Reverse Direction.
    pub reversed: bool,
    /// Mirrored Extent: Limit 1 on both sides.
    #[serde(default)]
    pub mirrored: bool,
    /// The direction: a line, an edge, a plane (its normal) or an axis;
    /// `None`: the sketch normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    /// Limit 1 ends at this plane, planar face or surface in place of its
    /// length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to: Option<Reference>,
    /// Limit 2 likewise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to_second: Option<Reference>,
}

impl SurfaceExtrude {
    /// Limit 1 of `length` along the sketch normal.
    pub fn new(sketch: FeatureId, length: f64) -> SurfaceExtrude {
        SurfaceExtrude {
            sketch: Some(sketch),
            curves: Vec::new(),
            first: length,
            second: 0.0,
            reversed: false,
            mirrored: false,
            direction: None,
            up_to: None,
            up_to_second: None,
        }
    }

    /// Limit 2 as it applies: Limit 1 when the extent is mirrored.
    pub fn second_length(&self) -> f64 {
        if self.mirrored {
            self.first
        } else {
            self.second
        }
    }

    /// The features it reads: the profile's, the direction's and the limits'.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.sketch
            .into_iter()
            .chain(self.curves.iter().flat_map(|r| r.features()))
            .chain(self.boxes().flat_map(|r| r.features()))
    }

    fn boxes(&self) -> impl Iterator<Item = &Reference> {
        self.direction
            .iter()
            .chain(self.up_to.iter())
            .chain(self.up_to_second.iter())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.curves
            .iter_mut()
            .chain(self.direction.iter_mut())
            .chain(self.up_to.iter_mut())
            .chain(self.up_to_second.iter_mut())
    }
}

/// A Surface Revolve: the profile of a sketch turned about an axis, or any
/// curves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfaceRevolve {
    /// The angles, the axis and the sketch (unused, 0, with `curves`).
    #[serde(flatten)]
    pub revolution: Revolution,
    /// Curves turned in place of a sketch's profile; the axis is then a line,
    /// an edge or an axis outside a sketch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<Reference>,
    /// Angle 1 ends at this plane, planar face or surface in place of its
    /// value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to: Option<Reference>,
    /// Angle 2 likewise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to_second: Option<Reference>,
}

impl From<Revolution> for SurfaceRevolve {
    fn from(revolution: Revolution) -> SurfaceRevolve {
        SurfaceRevolve {
            revolution,
            curves: Vec::new(),
            up_to: None,
            up_to_second: None,
        }
    }
}

impl SurfaceRevolve {
    /// The sketch whose profile is turned; `None` with `curves`.
    pub fn sketch(&self) -> Option<FeatureId> {
        self.curves.is_empty().then_some(self.revolution.sketch)
    }

    /// The features it reads: its profile's and its axis's.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.sketch()
            .into_iter()
            .chain(self.curves.iter().flat_map(|r| r.features()))
            .chain(self.revolution.axis_features())
            .chain(
                [&self.up_to, &self.up_to_second]
                    .into_iter()
                    .flatten()
                    .flat_map(|r| r.features()),
            )
    }
}

/// Looks up the body a face, edge or vertex of a feature is named in, as
/// it is at this point of the update.
pub type BodyOf<'a> = &'a dyn Fn(FeatureId) -> Option<Arc<Body>>;

/// The open or closed profile of a sketch: its plane, its paths and the
/// element of every kernel curve. `skip`: an element left out (a line used
/// as a revolution axis).
pub struct OpenProfile {
    pub plane: Plane,
    pub paths: Vec<Path>,
    pub elements: Vec<ElementId>,
}

pub fn open_profile(
    doc: &Document,
    built: &Build,
    sketch: FeatureId,
    skip: Option<ElementId>,
) -> Result<OpenProfile, Failure> {
    let sk = doc.sketch(sketch).ok_or("err_no_profile")?;
    let plane = crate::build::profile_plane(doc, built, sketch).map_err(|_| "err_upstream")?;
    if let Some(failure) = crate::sketch_analysis::crossing(sk) {
        return Err(failure);
    }
    let elements: Vec<_> = sk
        .profile_elements()
        .into_iter()
        .filter(|e| Some(e.id) != skip && !matches!(e.curve, SketchEntity::Point { .. }))
        .collect();
    let curves: Vec<_> = elements.iter().map(|e| e.curve.clone()).collect();
    let ids: Vec<ElementId> = elements.iter().map(|e| e.id).collect();
    let paths = find_paths(&curves, SKETCH_TOL).map_err(|e| match e {
        PathError::Empty => Failure::from("err_gsd_no_curves"),
        PathError::Branch { curves, .. } => Failure {
            key: "err_gsd_branch",
            detail: Some(elements_words(&ids, &curves)),
        },
    })?;
    Ok(OpenProfile {
        plane,
        paths,
        elements: ids,
    })
}

/// The sketch elements of kernel curves, as words of a message.
fn elements_words(ids: &[ElementId], curves: &[usize]) -> Detail {
    let mut words = Vec::new();
    for &c in curves {
        if let Some(id) = ids.get(c) {
            if !words.is_empty() {
                words.push(Word::Sep(", "));
            }
            words.push(Word::Element(id.0));
        }
    }
    Detail(words)
}

/// The sheet with its faces named `Side` of the element that swept each.
fn named(
    feature: FeatureId,
    solid: kangal_kernel::brep::Solid,
    src: &[usize],
    ids: &[ElementId],
) -> Body {
    let mut names: Vec<FaceName> = src
        .iter()
        .map(|&c| FaceName {
            feature,
            role: Role::Side,
            element: ids[c],
            piece: 0,
            instance: None,
            seen: None,
        })
        .collect();
    number_pieces(&solid, &mut names);
    Body::new(solid, names)
}

/// The unit direction the Direction box gives, before Reverse Direction;
/// `None` while it is empty.
fn given_direction(
    doc: &Document,
    built: &Build,
    def: &SurfaceExtrude,
    feature: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Option<DVec3>, Failure> {
    let Some(r) = &def.direction else {
        return Ok(None);
    };
    let body = match r {
        Reference::Sub(_) => r.features().last().and_then(|&f| body_of(f)),
        _ => None,
    };
    let geometry = crate::transformation::resolve(doc, built, body.as_deref(), feature, r)?;
    let dir = geometry
        .direction()
        .ok_or("err_ref_not_direction")?
        .normalize_or_zero();
    if dir == DVec3::ZERO {
        return Err("err_ref_not_direction".into());
    }
    Ok(Some(dir))
}

/// The curves `refs` stand for; `err_gsd_profile_curve` for anything else.
pub fn profile_curves(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    refs: &[Reference],
) -> Result<Vec<Piece>, Failure> {
    let geo = crate::wireframe::gather_all(doc, built, body_of, refs)?;
    if geo.curves.is_empty() || geo.has_surfaces() {
        return Err("err_gsd_profile_curve".into());
    }
    Ok(geo.curves)
}

/// The sheet of curves that are no whole sketch: the faces of the curve
/// with number `k` are `Side` of element `k`.
fn named_curves(
    feature: FeatureId,
    (solid, src): (kangal_kernel::brep::Solid, Vec<usize>),
) -> Body {
    let most = src.iter().max().map_or(0, |m| m + 1);
    let ids: Vec<ElementId> = (0..most).map(|k| ElementId(k as u32 + 1)).collect();
    named(feature, solid, &src, &ids)
}

/// Why curves cannot be carried, in the user's words.
fn carry_failure(e: CarryError) -> Failure {
    let with = |key, piece: usize| Failure {
        key,
        detail: Some(Detail::raw(format!("{}", piece + 1))),
    };
    match e {
        CarryError::Empty => "err_gsd_no_curves".into(),
        CarryError::Branch { piece } => with("err_gsd_curves_branch", piece),
        CarryError::Along { piece } => with("err_gsd_curve_along", piece),
        CarryError::InPlane => "err_gsd_dir_in_plane".into(),
        CarryError::MeetsAxis { piece } => with("err_gsd_curve_meets_axis", piece),
        CarryError::Range => "err_gsd_extrude_limits".into(),
        CarryError::Direction => "err_ref_not_direction".into(),
        CarryError::Failed(why) => Failure {
            key: "err_gsd_failed",
            detail: Some(Detail::raw(why)),
        },
    }
}

/// The sheet a Surface Extrude makes, named for `feature`.
pub fn extrude(
    doc: &Document,
    built: &Build,
    def: &SurfaceExtrude,
    feature: FeatureId,
    editing: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let sense = if def.reversed { -1.0 } else { 1.0 };
    let range = |ends: &Ends| -> Result<[f64; 2], Failure> {
        let [first, second] = ends.lengths(def);
        if !first.is_finite() || !second.is_finite() {
            return Err("err_bad_value".into());
        }
        if first + second <= kangal_kernel::tol::LINEAR {
            return Err("err_gsd_extrude_limits".into());
        }
        Ok([-second, first])
    };
    if !def.curves.is_empty() {
        let pieces = profile_curves(doc, built, body_of, &def.curves)?;
        let normal = || {
            curves_plane_normal(doc, built, &def.curves, &pieces)
                .ok_or_else(|| Failure::from("err_gsd_curve_direction"))
        };
        let dir = given_direction(doc, built, def, editing, body_of)?.map_or_else(normal, Ok)?;
        let ends = Ends::of(doc, built, body_of, def, &pieces, dir * sense)?;
        let [from, to] = range(&ends)?;
        let made = extrude_curves(&pieces, dir * sense, from, to).map_err(carry_failure)?;
        return Ok(named_curves(feature, ends.cut(made)?));
    }
    let sketch = def.sketch.ok_or("err_no_profile")?;
    let profile = open_profile(doc, built, sketch, None)?;
    let dir = given_direction(doc, built, def, editing, body_of)?
        .unwrap_or_else(|| profile.plane.normal());
    let whole = [Reference::Plane(sketch)];
    let pieces = profile_curves(doc, built, body_of, &whole)?;
    let ends = Ends::of(doc, built, body_of, def, &pieces, dir * sense)?;
    let [from, to] = range(&ends)?;
    let made = extrude_sheet(&profile.plane, &profile.paths, dir * sense, from, to)
        .map_err(extrude_failure)?;
    let (solid, src) = ends.cut(made)?;
    Ok(named(feature, solid, &src, &profile.elements))
}

/// The direction curves are extruded along without one given: the normal of
/// the sketch they are drawn in, else of the plane they lie in.
fn curves_plane_normal(
    doc: &Document,
    built: &Build,
    refs: &[Reference],
    pieces: &[Piece],
) -> Option<DVec3> {
    if let Some(Reference::Element { sketch, .. }) = refs.first() {
        return crate::build::profile_plane(doc, built, *sketch)
            .ok()
            .map(|p| p.normal());
    }
    kangal_kernel::gsd_wire::plane_normal(pieces)
}

/// A kernel refusal of an extrusion in the user's words.
fn extrude_failure(e: BodyError) -> Failure {
    match e {
        BodyError::BadValue(what) if what.contains("plane") => "err_gsd_dir_in_plane".into(),
        BodyError::BadValue(what) if what.contains("range") => "err_gsd_extrude_limits".into(),
        BodyError::Empty => "err_gsd_no_curves".into(),
        e => Failure {
            key: "err_gsd_failed",
            detail: Some(Detail::raw(e.to_string())),
        },
    }
}

/// The sheet a Surface Revolve makes, named for `feature`.
pub fn revolve(
    doc: &Document,
    built: &Build,
    def: &SurfaceRevolve,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let rev = &def.revolution;
    let input = rev
        .axis_ref
        .as_ref()
        .and_then(|r| r.features().last().copied())
        .and_then(body_of);
    if !def.curves.is_empty() {
        let pieces = profile_curves(doc, built, body_of, &def.curves)?;
        let (start, end) =
            crate::revolution::outside_axis(doc, built, rev, feature, input.as_deref())?
                .ok_or("err_no_axis")?;
        let ends = TurnEnds::of(doc, built, body_of, def, &pieces, start, end - start)?;
        let made = turned_curves(&ends.angles(rev), &pieces, start, end - start)?;
        return Ok(named_curves(feature, ends.cut(made)?));
    }
    let skip = (!rev.axis_outside_sketch()).then_some(rev.axis);
    let profile = open_profile(doc, built, rev.sketch, skip)?;
    let (origin, dir) =
        crate::revolution::axis(doc, built, rev, &profile.plane, feature, input.as_deref())?;
    let pieces = || -> Result<Vec<Piece>, Failure> {
        let sketch = doc.sketch(rev.sketch).ok_or("err_no_profile")?;
        Ok(sketch
            .profile_elements()
            .into_iter()
            .filter(|e| Some(e.id) != skip)
            .filter_map(|e| crate::wireframe::lift(&profile.plane, &e.curve))
            .collect())
    };
    let p = &profile.plane;
    let (at, along) = (p.point(origin, 0.0), p.x * dir.x + p.y * dir.y);
    let ends = TurnEnds::of(doc, built, body_of, def, &pieces()?, at, along)?;
    let rev = &ends.angles(rev);
    let (plane, angle) = crate::revolution::start_plane(rev, &profile.plane, origin, dir)?;
    let made = match revolve_sheet(&plane, &profile.paths, origin, dir, angle) {
        // An arc whose circle reaches the axis: a B-spline face in place of
        // a torus, as long as the arc itself stays clear.
        Err(RevolveError::SpindleTorus { curve }) => {
            return match turned_curves(rev, &pieces()?, at, along) {
                Ok(made) => {
                    let (solid, src) = ends.cut(made)?;
                    Ok(named(feature, solid, &src, &profile.elements))
                }
                Err(_) => Err(crate::revolution::failure(
                    RevolveError::SpindleTorus { curve },
                    &profile.elements,
                )),
            };
        }
        made => made,
    };
    let (solid, src) = made.map_err(|e| {
        let element = |curve: usize| {
            profile
                .elements
                .get(curve)
                .map(|id| Detail(vec![Word::Element(id.0)]))
        };
        match e {
            RevolveError::TouchesAxis { curve } => Failure {
                key: "err_gsd_revolve_touches_axis",
                detail: element(curve),
            },
            RevolveError::InvalidResult(d) => Failure {
                key: "err_gsd_failed",
                detail: Some(Detail::raw(kangal_kernel::check::said(&d))),
            },
            e => crate::revolution::failure(e, &profile.elements),
        }
    })?;
    let (solid, src) = ends.cut((solid, src))?;
    Ok(named(feature, solid, &src, &profile.elements))
}

/// The curves turned about the axis by the angles of `rev`.
fn turned_curves(
    rev: &Revolution,
    pieces: &[Piece],
    origin: DVec3,
    axis: DVec3,
) -> Result<(kangal_kernel::brep::Solid, Vec<usize>), Failure> {
    let (first, second) = (rev.first, rev.second);
    let total = first + second;
    if !(total.is_finite() && total > 0.0 && total <= TAU + 1e-9) {
        return Err("err_revolve_angle".into());
    }
    let axis = if rev.reversed { -axis } else { axis };
    revolve_curves(pieces, origin, axis, -second, first).map_err(carry_failure)
}
