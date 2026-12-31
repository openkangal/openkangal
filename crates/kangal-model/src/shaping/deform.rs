// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deform: an element bent, twisted, tapered, stretched, sheared, pulled or
//! set onto a curve
//! (docs/design/surface-options.md §6).

use super::*;
use crate::body::bounds;
use glam::DVec3;
use kangal_kernel::body::extract_faces;
use kangal_kernel::brep::Solid;
use kangal_kernel::curve::Curve;
use kangal_kernel::deform::{deformed, deformed_by, Axis, DeformError, Deformation};
use serde::{Deserialize, Serialize};
use std::f64::consts::FRAC_PI_4;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeformKind {
    /// The axis becomes an arc of `angle`.
    #[default]
    Bend,
    /// Turned about the axis by `angle` at its end.
    Twist,
    /// `factor` times as wide at the end of the axis.
    Taper,
    /// `factor` times as long along the axis.
    Stretch,
    /// Moved sideways by `distance` at the end of the axis.
    Shear,
    /// Moved by `distance` at a point, fading out within `radius`.
    Pull,
    /// Set from its axis, or from the curve `base`, onto the curve `onto`.
    Flow,
    /// `sizes` times as large along each part axis, about a point (format
    /// 102).
    Size,
    /// Set from a flat rectangle, or from the face `base`, onto the face
    /// `onto`.
    FlowSurface,
    /// Follows the moved points of the box round it.
    Cage,
    /// The area inside `outline` moved off its face by `distance`, the edge
    /// coming up softly over `soft`.
    Raise,
    /// Carried along by the curves `from`, each onto its one of `to`.
    Carry,
    /// The tool of a part of plies: bends opened by what they close (`cure`).
    Cure,
    /// Moved by `distance` in the middle, its border kept in place, slope and
    /// bend.
    Bulge,
}

impl DeformKind {
    pub const ALL: [DeformKind; 14] = [
        DeformKind::Bend,
        DeformKind::Twist,
        DeformKind::Taper,
        DeformKind::Stretch,
        DeformKind::Shear,
        DeformKind::Pull,
        DeformKind::Flow,
        DeformKind::Size,
        DeformKind::FlowSurface,
        DeformKind::Cage,
        DeformKind::Raise,
        DeformKind::Carry,
        DeformKind::Cure,
        DeformKind::Bulge,
    ];
    pub const LABELS: &'static [&'static str] = &[
        "opt_deform_bend",
        "opt_deform_twist",
        "opt_deform_taper",
        "opt_deform_stretch",
        "opt_deform_shear",
        "opt_deform_pull",
        "opt_deform_flow",
        "opt_deform_size",
        "opt_deform_flow_surface",
        "opt_deform_cage",
        "opt_deform_raise",
        "opt_deform_carry",
        "opt_deform_cure",
        "opt_deform_bulge",
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// Is `angle` the value of this kind?
    pub fn turns(self) -> bool {
        matches!(self, DeformKind::Bend | DeformKind::Twist)
    }

    /// Is `factor` the value of this kind?
    pub fn scales(self) -> bool {
        matches!(self, DeformKind::Taper | DeformKind::Stretch)
    }

    /// Does `direction` say where it goes?
    pub fn directed(self) -> bool {
        matches!(
            self,
            DeformKind::Bend
                | DeformKind::Shear
                | DeformKind::Pull
                | DeformKind::Flow
                | DeformKind::FlowSurface
                | DeformKind::Bulge
        )
    }
}

/// An element with a smooth map of space applied to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deform {
    /// A surface, a curve, a sketch, a face or an edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<Reference>,
    /// A face stands for the whole skin of its body.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skin: bool,
    pub kind: DeformKind,
    /// A line or a straight edge: its direction and, unless `to_ends`, where
    /// the deformation starts and ends. Absent: the part axis the element is
    /// longest along, through its middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<Reference>,
    /// From one end of the element to the other along the axis, whatever
    /// length the axis has.
    #[serde(default = "yes")]
    pub to_ends: bool,
    /// The axis run the other way; for Pull, the other direction.
    #[serde(default)]
    pub reversed: bool,
    /// Bend and Twist: half to each side of the middle of the axis.
    #[serde(default)]
    pub from_middle: bool,
    /// Bend, Shear, Pull and Bulge: where to. Absent: the part axis most square
    /// to the axis; for Pull and Bulge, off the surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    /// Pull: the point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Reference>,
    /// Parameter `Angle` (Bend, Twist).
    pub angle: f64,
    /// Parameter `Factor` (Taper, Stretch).
    pub factor: f64,
    /// Parameter `Distance` (Shear, Pull, Raise, Bulge).
    pub distance: f64,
    /// Parameter `Radius` (Pull; Cage with held borders and Carry: how far from
    /// the curves).
    pub radius: f64,
    /// Flow: the curve the element is set onto; FlowSurface: the face (as those
    /// that follow).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onto: Option<Reference>,
    /// Flow: the curve it is taken from; absent: its axis. FlowSurface: the
    /// face; absent: the rectangle it stands on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<Reference>,
    /// Flow: the way it is taken from is spread over all of `onto`; else
    /// lengths along it stay.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stretch: bool,
    /// Size: the factor along X, Y and Z about `center`, else the part
    /// origin (parameters `FactorX`, `FactorY`, `FactorZ`).
    #[serde(default = "as_it_is", skip_serializing_if = "is_as_it_is")]
    pub sizes: [f64; 3],
    /// Cage: the points that moved, by number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cage: Vec<super::CagePoint>,
    /// Cage: how many points it has along X, Y and Z.
    #[serde(default = "usual_sides", skip_serializing_if = "are_usual_sides")]
    pub cage_sides: [usize; 3],
    /// Cure: how the part changes; `base` is then the face that is held, and
    /// `reversed` asks for the part a tool gives.
    #[serde(default, skip_serializing_if = "super::cure::is_none")]
    pub cure: super::Cure,
    /// Cage: a moved point acts on the part near it only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cage_local: bool,
    /// Cage: a plane whose axes and normal the box lies along; absent: the axes
    /// of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cage_frame: Option<Reference>,
    /// Cage: borders that stay, the change growing from them within `radius`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<Reference>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hold: Hold,
    /// Raise: a closed run of curves on one face of the element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Reference>,
    /// Raise: how wide the soft edge is, mm (parameter `Soft`).
    #[serde(default = "usual_soft", skip_serializing_if = "is_usual_soft")]
    pub soft: f64,
    /// Carry: the start curves, and as many targets in the same order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<Reference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<Reference>,
    /// Carry: nothing moves farther than `radius` from the start curves.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fades: bool,
}

/// What of a held border stays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hold {
    Point,
    /// The slope across it too.
    Tangent,
    /// The bend too.
    #[default]
    Curvature,
}

impl Hold {
    pub const ALL: [Hold; 3] = [Hold::Point, Hold::Tangent, Hold::Curvature];
    pub const LABELS: &'static [&'static str] =
        &["opt_fill_point", "opt_fill_tangent", "opt_fill_curvature"];

    /// The share of the change a share `q` of the reach away from the border.
    pub(super) fn grows(self, q: f64) -> f64 {
        let q = q.clamp(0.0, 1.0);
        match self {
            Hold::Point => q * (2.0 - q),
            Hold::Tangent => q * q * (3.0 - 2.0 * q),
            Hold::Curvature => kangal_kernel::deform::soft(q),
        }
    }
}

fn is_default<T: Default + PartialEq>(x: &T) -> bool {
    *x == T::default()
}

fn usual_soft() -> f64 {
    6.0
}

fn is_usual_soft(x: &f64) -> bool {
    *x == usual_soft()
}

fn usual_sides() -> [usize; 3] {
    super::CAGE_SIDES
}

fn are_usual_sides(sides: &[usize; 3]) -> bool {
    *sides == super::CAGE_SIDES
}

fn as_it_is() -> [f64; 3] {
    [1.0; 3]
}

fn is_as_it_is(sizes: &[f64; 3]) -> bool {
    *sizes == as_it_is()
}

fn yes() -> bool {
    true
}

impl Default for Deform {
    fn default() -> Deform {
        Deform {
            element: None,
            skin: false,
            kind: DeformKind::Bend,
            axis: None,
            to_ends: true,
            reversed: false,
            from_middle: false,
            direction: None,
            center: None,
            angle: FRAC_PI_4,
            factor: 0.8,
            distance: 5.0,
            radius: 30.0,
            onto: None,
            base: None,
            stretch: false,
            sizes: as_it_is(),
            cage: Vec::new(),
            cage_sides: usual_sides(),
            cage_local: false,
            cage_frame: None,
            held: Vec::new(),
            hold: Hold::default(),
            outline: None,
            soft: usual_soft(),
            from: Vec::new(),
            to: Vec::new(),
            fades: false,
            cure: super::Cure::default(),
        }
    }
}

/// The element: its shape, and the body whose names the result copies when
/// it is a whole result.
pub(super) fn element(
    doc: &Document,
    built: &Build,
    def: &Deform,
    body_of: BodyOf,
) -> Result<(Solid, Option<Arc<Body>>), Failure> {
    let r = def.element.as_ref().ok_or("err_gsd_missing")?;
    if let Reference::Plane(_) = r {
        let body = crate::operations::input(doc, built, r, body_of)?;
        return Ok((body.solid.clone(), Some(body)));
    }
    let mut geo = Geo::default();
    wf::gather(doc, built, body_of, r, &mut geo)?;
    if let [(b, f)] = &geo.faces[..] {
        let faces: Vec<usize> = if def.skin {
            (0..b.solid.faces.len()).collect()
        } else {
            vec![*f]
        };
        let sheet = extract_faces(&b.solid, &faces)
            .map_err(|e| with("err_gsd_failed", e.to_string()))?
            .sheet;
        return Ok((sheet, None));
    }
    if geo.curves.is_empty() {
        return Err("err_gsd_op_input".into());
    }
    let wire = wf::wire_body(FeatureId(0), &geo.curves)?;
    Ok((wire.solid, None))
}

/// The part axis with the largest `value`, the later one of equals.
pub(super) fn best_axis(value: impl Fn(DVec3) -> f64) -> DVec3 {
    let mut best = DVec3::X;
    for a in [DVec3::Y, DVec3::Z] {
        if value(a) >= value(best) - 1e-9 {
            best = a;
        }
    }
    best
}

/// The axis of the deformation, from where it starts to where its value is
/// reached.
fn axis(
    doc: &Document,
    built: &Build,
    def: &Deform,
    solid: &Solid,
    towards: Option<DVec3>,
    body_of: BodyOf,
) -> Result<Axis, Failure> {
    let (lo, hi) = bounds(solid).ok_or("err_gsd_missing")?;
    let (mut a, mut b) = match &def.axis {
        Some(r) => match curves(doc, built, body_of, r)?.as_slice() {
            [(c @ Curve::Line(_), [t0, t1])] => (c.eval(*t0), c.eval(*t1)),
            _ => return Err("err_deform_axis".into()),
        },
        None => {
            let (mid, half) = (0.5 * (lo + hi), 0.5 * (hi - lo));
            let along = best_axis(|x| half.dot(x));
            (mid - along * half.dot(along), mid + along * half.dot(along))
        }
    };
    if def.to_ends {
        let dir = (b - a).try_normalize().ok_or("err_deform_axis")?;
        let mut reach = [f64::INFINITY, f64::NEG_INFINITY];
        let mut take = |p: DVec3| {
            let z = (p - a).dot(dir);
            reach = [reach[0].min(z), reach[1].max(z)];
        };
        solid.vertices.iter().copied().for_each(&mut take);
        for e in &solid.edges {
            for k in 0..=32 {
                take(e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 32.0));
            }
        }
        (a, b) = (a + dir * reach[0], a + dir * reach[1]);
    }
    if def.reversed {
        (a, b) = (b, a);
    }
    if def.from_middle && def.kind.turns() {
        a = 0.5 * (a + b);
    }
    let dir = (b - a).normalize_or_zero();
    // A handle along X bends up along Z.
    let side = towards.unwrap_or_else(|| best_axis(|x| -dir.dot(x).abs()));
    Axis::new(a, b, side).ok_or_else(|| "err_deform_axis".into())
}

pub fn deform(
    doc: &Document,
    built: &Build,
    def: &Deform,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let (solid, whole) = element(doc, built, def, body_of)?;
    let towards = match &def.direction {
        Some(r) if def.kind.directed() => Some(crate::gsd_surface::direction(
            doc, built, body_of, feature, r,
        )?),
        _ => None,
    };
    let half = if def.from_middle { 0.5 } else { 1.0 };
    let axis_to = |side: Option<DVec3>| axis(doc, built, def, &solid, side, body_of);
    if def.kind == DeformKind::Flow {
        let map = super::flow::flow(doc, built, def, towards, &axis_to, body_of)?;
        let made = deformed_by(&solid, &map).map_err(failed)?;
        return finished(made, whole, feature);
    }
    if def.kind == DeformKind::Cure {
        let made = super::cure::cure(doc, built, def, &solid, body_of)?;
        return finished(made, whole, feature);
    }
    if def.kind == DeformKind::Cage {
        let map = super::cage::cage(doc, built, def, &solid, body_of)?;
        let made = deformed_by(&solid, &map).map_err(failed)?;
        return finished(made, whole, feature);
    }
    if def.kind == DeformKind::Bulge {
        let made = super::bulge::bulge(def, &solid, towards)?;
        return finished(made.body, whole, feature);
    }
    if def.kind == DeformKind::Raise {
        let made = super::raise::raise(doc, built, def, &solid, body_of)?;
        return Ok(crate::gsd_surface::named(feature, made));
    }
    if def.kind == DeformKind::Carry {
        let made = super::carry::carry(doc, built, def, &solid, body_of)?;
        return finished(made, whole, feature);
    }
    if def.kind == DeformKind::FlowSurface {
        let map = super::flow_surface::flow_surface(doc, built, def, &solid, towards, body_of)?;
        let made = deformed_by(&solid, &map).map_err(failed)?;
        return finished(made, whole, feature);
    }
    if def.kind == DeformKind::Size {
        if !def.sizes.iter().all(|k| k.is_finite() && *k > 0.0) {
            return Err("err_deform_value".into());
        }
        let about = match &def.center {
            Some(r) => wf::point(doc, built, body_of, r)?,
            None => DVec3::ZERO,
        };
        let sizes = DVec3::from_array(def.sizes);
        let map = |p: DVec3| about + (p - about) * sizes;
        let made = deformed_by(&solid, &map).map_err(failed)?;
        return finished(made, whole, feature);
    }
    let axis = || axis_to(towards);
    let how = match def.kind {
        DeformKind::Bend => Deformation::Bend {
            axis: axis()?,
            angle: def.angle * half,
        },
        DeformKind::Twist => Deformation::Twist {
            axis: axis()?,
            angle: def.angle * half,
        },
        DeformKind::Taper => Deformation::Taper {
            axis: axis()?,
            factor: def.factor,
        },
        DeformKind::Stretch => Deformation::Stretch {
            axis: axis()?,
            factor: def.factor,
        },
        DeformKind::Shear => Deformation::Shear {
            axis: axis()?,
            offset: def.distance,
        },
        DeformKind::Flow
        | DeformKind::Size
        | DeformKind::FlowSurface
        | DeformKind::Cage
        | DeformKind::Raise
        | DeformKind::Carry
        | DeformKind::Cure
        | DeformKind::Bulge => return Err("err_gsd_missing".into()),
        DeformKind::Pull => {
            let r = def.center.as_ref().ok_or("err_gsd_missing")?;
            let center = wf::point(doc, built, body_of, r)?;
            let dir = match towards {
                Some(d) => d,
                None => outward(&solid, center).ok_or("err_deform_direction")?,
            };
            let dir = if def.reversed { -dir } else { dir };
            Deformation::Pull {
                center,
                radius: def.radius,
                vector: dir * def.distance,
            }
        }
    };
    finished(deformed(&solid, &how).map_err(failed)?, whole, feature)
}

pub(super) fn failed(e: DeformError) -> Failure {
    match e {
        DeformError::Pairs { .. } => "err_deform_pairs".into(),
        DeformError::BadValue => "err_deform_value".into(),
        DeformError::Folds => "err_deform_folds".into(),
        DeformError::NotFitted { deviation } => {
            with("err_gsd_surface_fit", format!("{deviation:.6} mm"))
        }
        e => with("err_gsd_failed", e.to_string()),
    }
}

/// The shape made, named for `feature`: copies of the names of a whole
/// result.
fn finished(made: Solid, whole: Option<Arc<Body>>, feature: FeatureId) -> Result<Body, Failure> {
    if let Some(body) = whole {
        return Ok(crate::operations::renamed(&body, made, feature));
    }
    if made.faces.is_empty() {
        let pieces: Vec<Piece> = (made.edges.iter())
            .map(|e| (e.curve.clone(), [e.t0, e.t1]))
            .collect();
        return wf::wire_body(feature, &pieces);
    }
    Ok(crate::gsd_surface::named(feature, made))
}

/// Off the surface at the point of it nearest `p`.
fn outward(solid: &Solid, p: DVec3) -> Option<DVec3> {
    let (face, (uv, _)) = solid
        .faces
        .iter()
        .map(|f| (f, f.surface.closest(p)))
        .min_by(|x, y| x.1 .1.distance(p).total_cmp(&y.1 .1.distance(p)))?;
    let n = face.surface.normal(uv).try_normalize()?;
    Some(if face.reversed { -n } else { n })
}
