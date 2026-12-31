// SPDX-License-Identifier: AGPL-3.0-or-later
//! Healing of Surface Design: gaps closed, edges made tangent, and
//! what was done (docs/design/join.md, docs/design/gsd-depth.md §4).

use super::{input, join_failed, sewn};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::wireframe::BodyOf;
use kangal_kernel::brep::{BodyKind, EdgeId, Solid};
use kangal_kernel::curve::Curve;
use kangal_kernel::gsd_ops::Continuity;
use kangal_kernel::heal::faults::{self, Skin};
use kangal_kernel::heal::{heal_clean, heal_with, HealReport, HealSpec};
use serde::{Deserialize, Serialize};

/// How far a Healing goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HealContinuity {
    /// The gaps are closed.
    #[default]
    Point,
    /// Edges under the tangency angle are made tangent too.
    Tangent,
}

impl HealContinuity {
    pub const ALL: [HealContinuity; 2] = [HealContinuity::Point, HealContinuity::Tangent];
    pub const LABELS: &'static [&'static str] = &["opt_fill_point", "opt_fill_tangent"];
}

/// Healing: surfaces with gaps up to the merging distance between them moved
/// onto each other and sewn into one sheet (Healing;
/// `kangal_kernel::heal`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Healing {
    /// Whole surface features, in order; the result is oriented like the
    /// first.
    pub elements: Vec<Reference>,
    /// Gaps up to this are closed, mm (Merging distance).
    pub distance: f64,
    /// Gaps up to this are closed but not named in the report, mm (Distance
    /// objective; the result is exact whatever it is). Parameter
    /// `DistanceObjective`.
    #[serde(default, skip_serializing_if = "crate::gsd_surface::is_zero")]
    pub distance_objective: f64,
    /// Gaps along part of an edge are closed wherever they are; false: only
    /// where the elements cannot be healed otherwise.
    #[serde(default = "super::yes", skip_serializing_if = "super::is_yes")]
    pub partial: bool,
    /// How far it goes: gaps only, or sharp edges too.
    #[serde(default, skip_serializing_if = "is_point")]
    pub continuity: HealContinuity,
    /// Edges up to this angle are made tangent, radians; sharper ones stay.
    /// Parameter `TangencyAngle`.
    #[serde(default = "tangency_angle", skip_serializing_if = "is_tangency_angle")]
    pub tangency_angle: f64,
    /// Edges under this angle count as tangent, radians. Parameter
    /// `TangencyObjective`.
    #[serde(
        default = "tangency_objective",
        skip_serializing_if = "is_tangency_objective"
    )]
    pub tangency_objective: f64,
    /// Edges of the elements that stay sharp.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sharp: Vec<Reference>,
    /// Elements that keep their shape and place: the others come to them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frozen: Vec<Reference>,
    /// Faces that lie on another one and slivers no wider than the merging
    /// distance are left out first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clean: bool,
}

fn is_point(c: &HealContinuity) -> bool {
    *c == HealContinuity::Point
}

fn tangency_angle() -> f64 {
    HealSpec::default().tangency_angle
}

fn is_tangency_angle(x: &f64) -> bool {
    *x == tangency_angle()
}

fn tangency_objective() -> f64 {
    HealSpec::default().tangency_objective
}

fn is_tangency_objective(x: &f64) -> bool {
    *x == tangency_objective()
}

impl Default for Healing {
    fn default() -> Self {
        Healing {
            elements: Vec::new(),
            distance: HealSpec::default().distance,
            distance_objective: 0.0,
            partial: true,
            continuity: HealContinuity::Point,
            tangency_angle: tangency_angle(),
            tangency_objective: tangency_objective(),
            sharp: Vec::new(),
            frozen: Vec::new(),
            clean: false,
        }
    }
}

impl Healing {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.elements
            .iter()
            .chain(&self.sharp)
            .chain(&self.frozen)
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.elements
            .iter_mut()
            .chain(&mut self.sharp)
            .chain(&mut self.frozen)
    }
}

/// The edges of `parts` that run along `curve` over `range`.
fn edges_along(parts: &[&Solid], curve: &Curve, range: [f64; 2]) -> Vec<(usize, EdgeId)> {
    let near = kangal_kernel::tol::LINEAR * 10.0;
    let points = [0.2, 0.5, 0.8].map(|x| curve.eval(range[0] + (range[1] - range[0]) * x));
    let mut out = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        for (e, edge) in part.edges.iter().enumerate() {
            let on = points.iter().all(|&p| {
                edge.eval(edge.curve.project_in(p, edge.t0, edge.t1))
                    .distance(p)
                    <= near
            });
            if on {
                out.push((k, e));
            }
        }
    }
    out
}

/// The sheet a Healing makes.
pub fn healing(
    doc: &Document,
    built: &Build,
    def: &Healing,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    Ok(healed(doc, built, def, feature, body_of)?.0)
}

/// The faults of the elements as they are given, for the merging distance, and
/// the lines each is drawn with. Nothing when an element is no surface.
pub fn skin_faults(
    doc: &Document,
    built: &Build,
    def: &Healing,
    body_of: BodyOf,
) -> Option<(Skin, Vec<Drawn>)> {
    let bodies: Vec<_> = (def.elements.iter())
        .map(|r| input(doc, built, r, body_of).ok())
        .collect::<Option<_>>()?;
    let solids: Vec<&Solid> = bodies.iter().map(|b| &b.solid).collect();
    let sheets = solids.iter().all(|s| s.kind() == Some(BodyKind::Sheet));
    if solids.is_empty() || !sheets {
        return None;
    }
    let skin = faults::faults(&solids, def.distance);
    let lines = (skin.faults.iter())
        .map(|f| faults::drawn(&solids, f))
        .collect();
    Some((skin, lines))
}

/// Segments a fault is drawn with.
pub type Drawn = Vec<[glam::DVec3; 2]>;

/// The same with the report of what was closed and smoothed.
pub fn healed(
    doc: &Document,
    built: &Build,
    def: &Healing,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, HealReport), Failure> {
    if def.elements.is_empty() {
        return Err("err_gsd_missing".into());
    }
    let mut seen: Vec<&Reference> = Vec::new();
    for r in &def.elements {
        if seen.contains(&r) {
            return Err("err_gsd_join_twice".into());
        }
        seen.push(r);
    }
    let bodies = def
        .elements
        .iter()
        .map(|r| input(doc, built, r, body_of))
        .collect::<Result<Vec<_>, _>>()?;
    if bodies
        .iter()
        .any(|b| b.solid.kind() != Some(BodyKind::Sheet))
    {
        return Err("err_gsd_heal_input".into());
    }
    let angle = |x: f64| x.is_finite() && x >= 0.0;
    if ![
        def.tangency_angle,
        def.tangency_objective,
        def.distance_objective,
    ]
    .into_iter()
    .all(angle)
    {
        return Err("err_bad_value".into());
    }
    let solids: Vec<&Solid> = bodies.iter().map(|b| &b.solid).collect();
    let mut sharp = Vec::new();
    for r in &def.sharp {
        let mut geo = crate::wireframe::Geo::default();
        crate::wireframe::gather(doc, built, body_of, r, &mut geo)?;
        let found: Vec<_> = geo
            .curves
            .iter()
            .flat_map(|(c, range)| edges_along(&solids, c, *range))
            .collect();
        if found.is_empty() {
            return Err("err_gsd_heal_sharp".into());
        }
        sharp.extend(found);
    }
    let frozen = def
        .frozen
        .iter()
        .map(|r| {
            def.elements
                .iter()
                .position(|e| e == r)
                .ok_or_else(|| Failure::from("err_gsd_heal_frozen"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let spec = HealSpec {
        distance: def.distance,
        distance_objective: def.distance_objective,
        partial: def.partial,
        continuity: match def.continuity {
            HealContinuity::Point => Continuity::Point,
            HealContinuity::Tangent => Continuity::Tangent,
        },
        tangency_angle: def.tangency_angle,
        tangency_objective: def.tangency_objective,
        sharp,
        frozen,
    };
    let made = match def.clean {
        true => heal_clean(&solids, &spec),
        false => heal_with(&solids, &spec),
    }
    .map_err(join_failed)?;
    Ok((sewn(&bodies, made.joined, feature), made.report))
}
