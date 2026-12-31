// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Fill of Surface Design (docs/design/surfaces.md §4; a
//! continuity per boundary curve, docs/design/gsd-depth.md §2).

use super::{chain_with_owners, failure, named, support_faces};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::wireframe::{self as wf, BodyOf};
use glam::DVec3;
use kangal_kernel::bspline::BsplineCurve;
use kangal_kernel::gsd_ops::Continuity;
use kangal_kernel::gsd_surface::{self as ks, SideReading, SupportFace};
use serde::{Deserialize, Serialize};

/// How near a boundary curve must run to its support, mm.
const ON_SUPPORT: f64 = kangal_kernel::sew::MERGE_DISTANCE;

/// The places at which the fill meets a curve inside it.
const PLACES: usize = 9;

/// How a Fill meets the supports of its boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillContinuity {
    /// Through the boundary only.
    Point,
    /// Tangent to the supports.
    #[default]
    Tangent,
    /// The supports' curvature too.
    Curvature,
}

impl FillContinuity {
    pub const ALL: [FillContinuity; 3] = [
        FillContinuity::Point,
        FillContinuity::Tangent,
        FillContinuity::Curvature,
    ];
    /// The dialog's Continuity list.
    pub const LABELS: &'static [&'static str] =
        &["opt_fill_point", "opt_fill_tangent", "opt_fill_curvature"];
    /// The list for one boundary curve: as the whole fill, or its own.
    pub const SIDE_LABELS: &'static [&'static str] = &[
        "opt_fill_as_fill",
        "opt_fill_point",
        "opt_fill_tangent",
        "opt_fill_curvature",
    ];

    fn kernel(self) -> Continuity {
        match self {
            FillContinuity::Point => Continuity::Point,
            FillContinuity::Tangent => Continuity::Tangent,
            FillContinuity::Curvature => Continuity::Curvature,
        }
    }
}

/// What one boundary curve of a Fill has of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FillSide {
    /// The boundary curve.
    pub curve: Reference,
    /// The surface it lies on; `None`: whichever of the fill's supports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<Reference>,
    /// `None`: the continuity of the whole fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuity: Option<FillContinuity>,
    /// `None`: the tension of the whole fill; parameter
    /// `Side.<n>\\Tension`, `n` its place in the boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tension: Option<f64>,
}

/// A Fill: the surface inside a closed boundary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdFill {
    /// The boundary curves, in any order, end to end.
    pub boundary: Vec<Reference>,
    /// Surfaces the boundary lies on (faces, sheets, planes): each side of the
    /// fill on one is tangent to it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supports: Vec<Reference>,
    #[serde(default)]
    pub continuity: FillContinuity,
    /// A point or a curve the fill passes through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passing: Option<Reference>,
    /// Further points and curves it passes through, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_passing: Vec<Reference>,
    /// Boundary curves with a support or a continuity of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sides: Vec<FillSide>,
    /// One patch whatever the boundary, its tangency fading out at the
    /// corners.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub one_face: bool,
    /// How long the fill keeps to its supports, 1 as by itself; parameter
    /// `Tension`.
    #[serde(default = "super::one", skip_serializing_if = "super::is_one")]
    pub tension: f64,
    /// One patch with a net of a wanted size between two, three or four of the
    /// boundary's curves, or four points; supports and passing points are not
    /// read then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<FillNet>,
    /// One sheet that bends as little as it can, whatever the number of sides;
    /// the tension is not read then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub even: Option<super::EvenFill>,
    /// The joint of three or more ducts: the boundary holds their rims, the
    /// supports the ducts themselves.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joint: bool,
}

/// The control net of a light patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FillNet {
    /// Control points along the first side, and across.
    pub count: [u32; 2],
    pub degree: [u32; 2],
}

impl Default for FillNet {
    fn default() -> FillNet {
        FillNet {
            count: [6, 6],
            degree: [3, 3],
        }
    }
}

impl Default for GsdFill {
    fn default() -> GsdFill {
        GsdFill {
            boundary: Vec::new(),
            supports: Vec::new(),
            continuity: FillContinuity::default(),
            passing: None,
            more_passing: Vec::new(),
            sides: Vec::new(),
            one_face: false,
            tension: 1.0,
            light: None,
            even: None,
            joint: false,
        }
    }
}

impl GsdFill {
    /// The points and curves the fill passes through.
    pub fn points(&self) -> impl Iterator<Item = &Reference> {
        self.passing.iter().chain(&self.more_passing)
    }

    pub fn set_points(&mut self, points: Vec<Reference>) {
        let mut points = points.into_iter();
        self.passing = points.next();
        self.more_passing = points.collect();
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.boundary
            .iter()
            .chain(self.supports.iter())
            .chain(self.points())
            .chain(self.even.iter().flat_map(|e| e.free.iter().chain(&e.holes)))
            .chain(
                self.sides
                    .iter()
                    .flat_map(|s| std::iter::once(&s.curve).chain(s.support.iter())),
            )
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.boundary
            .iter_mut()
            .chain(self.supports.iter_mut())
            .chain(self.passing.iter_mut())
            .chain(self.more_passing.iter_mut())
            .chain(
                self.even
                    .iter_mut()
                    .flat_map(|e| e.free.iter_mut().chain(&mut e.holes)),
            )
            .chain(
                self.sides
                    .iter_mut()
                    .flat_map(|s| std::iter::once(&mut s.curve).chain(s.support.iter_mut())),
            )
    }
}

/// The faces of `faces` the curve lies on; `None` when it leaves them.
pub(super) fn under(curve: &BsplineCurve, faces: &[SupportFace]) -> Option<Vec<SupportFace>> {
    let [a, b] = curve.domain();
    let mut used = vec![false; faces.len()];
    for k in 0..=8 {
        let p = curve.eval(a + (b - a) * f64::from(k) / 8.0);
        let mut found = false;
        for (f, used) in faces.iter().zip(&mut used) {
            if f.surface.closest(p).1.distance(p) <= ON_SUPPORT {
                *used = true;
                found = true;
            }
        }
        if !found {
            return None;
        }
    }
    Some(
        faces
            .iter()
            .zip(used)
            .filter(|(_, u)| *u)
            .map(|(f, _)| f.clone())
            .collect(),
    )
}

/// The points `r` stands for inside a fill: a point, or places at equal
/// distances along a curve, its ends left out.
fn places(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<Vec<DVec3>, Failure> {
    let mut geo = wf::Geo::default();
    wf::gather(doc, built, body_of, r, &mut geo)?;
    if geo.curves.is_empty() {
        return Ok(vec![wf::point(doc, built, body_of, r)?]);
    }
    let chain = ks::chain(&geo.curves).map_err(|_| Failure::from("err_gsd_surface_chain"))?;
    let mut run: Vec<(f64, DVec3)> = Vec::new();
    for c in &chain.curves {
        let [a, b] = c.domain();
        for k in 0..=64 {
            let p = c.eval(a + (b - a) * f64::from(k) / 64.0);
            let at = run.last().map_or(0.0, |(l, q)| l + q.distance(p));
            run.push((at, p));
        }
    }
    let length = run.last().map_or(0.0, |x| x.0);
    let spaces = if chain.closed { PLACES } else { PLACES + 1 };
    Ok((1..=PLACES)
        .filter_map(|k| {
            let at = length * k as f64 / spaces as f64;
            run.iter().find(|x| x.0 >= at).map(|x| x.1)
        })
        .collect())
}

/// The light patch of a fill: its largest distance from the exact blend of the
/// sides is read as the gap.
fn light(
    doc: &Document,
    built: &Build,
    def: &GsdFill,
    net: FillNet,
    body_of: BodyOf,
) -> Result<(kangal_kernel::brep::Solid, SideReading), Failure> {
    let mut sides = Vec::new();
    let mut corners = Vec::new();
    for r in &def.boundary {
        let mut geo = wf::Geo::default();
        wf::gather(doc, built, body_of, r, &mut geo)?;
        if geo.curves.is_empty() {
            corners.push(wf::point(doc, built, body_of, r)?);
            continue;
        }
        let chain = ks::chain(&geo.curves).map_err(|_| Failure::from("err_gsd_surface_chain"))?;
        let breaks: Vec<f64> = (0..=chain.curves.len()).map(|k| k as f64).collect();
        let whole = kangal_kernel::bspline::join_chain(&chain.curves, &breaks, ON_SUPPORT);
        sides.push(whole.map_err(|_| Failure::from("err_gsd_surface_chain"))?);
    }
    if !corners.is_empty() {
        if corners.len() != 4 || !sides.is_empty() {
            return Err("err_gsd_fill_light_count".into());
        }
        sides = (0..4)
            .map(|k| ks::side_between(corners[k], corners[(k + 1) % 4]))
            .collect::<Option<_>>()
            .ok_or("err_gsd_fill_light_closed")?;
    }
    let size = |v: [u32; 2]| v.map(|x| x as usize);
    let made = ks::light_patch(&sides, size(net.count), size(net.degree)).map_err(|e| match e {
        ks::LightError::Count => "err_gsd_fill_light_count".into(),
        ks::LightError::Closed => "err_gsd_fill_light_closed".into(),
        ks::LightError::Net => "err_ff_count".into(),
        ks::LightError::Apart(gap) => Failure {
            key: "err_gsd_fill_light_apart",
            detail: Some(crate::body::Detail::raw(format!("{gap:.3} mm"))),
        },
        ks::LightError::Surface(e) => failure(e),
    })?;
    let reading = SideReading {
        distance: made.deviation,
        ..SideReading::default()
    };
    Ok((made.sheet, reading))
}

/// The sheet a Fill makes, named for `feature`.
pub fn fill(
    doc: &Document,
    built: &Build,
    def: &GsdFill,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    Ok(filled(doc, built, def, feature, body_of)?.0)
}

/// The same with how it meets its supports: the worst reading of all the
/// boundary curves.
pub fn filled(
    doc: &Document,
    built: &Build,
    def: &GsdFill,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, SideReading), Failure> {
    if def.boundary.is_empty() {
        return Err("err_gsd_missing".into());
    }
    if def.joint {
        return super::fill_joint::fill_joint(doc, built, def, feature, body_of);
    }
    if let Some(net) = def.light {
        let (sheet, reading) = light(doc, built, def, net, body_of)?;
        return Ok((named(feature, sheet), reading));
    }
    let shared = def
        .supports
        .iter()
        .map(|r| support_faces(doc, built, body_of, r))
        .collect::<Result<Vec<_>, _>>()?
        .concat();
    let passing = def
        .points()
        .map(|r| places(doc, built, body_of, r))
        .collect::<Result<Vec<_>, _>>()?
        .concat();
    if let Some(even) = &def.even {
        return super::fill_even::fill_even(doc, built, (def, even), &passing, feature, body_of);
    }
    let (chain, owners) =
        chain_with_owners(doc, built, body_of, &def.boundary, "err_gsd_fill_curve")?;
    let mut sides = Vec::with_capacity(chain.curves.len());
    let mut tensions = Vec::with_capacity(chain.curves.len());
    for (curve, &owner) in chain.curves.iter().zip(&owners) {
        let of = &def.boundary[owner];
        let side = asked(doc, built, body_of, def, Some(of), curve, &shared)?;
        // A side that follows nothing has nothing to keep to.
        let free = side.faces.is_empty() || side.continuity == Continuity::Point;
        let own = def.sides.iter().find(|s| s.curve == *of);
        let tension = own.and_then(|s| s.tension).unwrap_or(def.tension);
        tensions.push(if free { 1.0 } else { tension });
        sides.push(side);
    }
    let made = ks::fill_pulled(&chain, &sides, &tensions, &passing, def.one_face).map_err(|e| {
        if passing.len() > 1 && matches!(e, ks::SurfError::FillCorners) {
            "err_gsd_fill_points".into()
        } else {
            failure(e)
        }
    })?;
    Ok((named(feature, made.sheet), worst_of(&made.sides)))
}

/// The largest of every reading.
pub(super) fn worst_of(sides: &[SideReading]) -> SideReading {
    (sides.iter()).fold(SideReading::default(), |a, b| SideReading {
        distance: a.distance.max(b.distance),
        angle: a.angle.max(b.angle),
        curvature: a.curvature.max(b.curvature),
    })
}

/// What `curve` asks for: the piece of the boundary curve `of`, which may have a
/// support and a continuity of its own, or of an opening.
pub(super) fn asked(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    def: &GsdFill,
    of: Option<&Reference>,
    curve: &BsplineCurve,
    shared: &[SupportFace],
) -> Result<ks::FillSide, Failure> {
    let own = def.sides.iter().find(|s| Some(&s.curve) == of);
    let continuity = own.and_then(|s| s.continuity).unwrap_or(def.continuity);
    let faces = match own.and_then(|s| s.support.as_ref()) {
        Some(r) => under(curve, &support_faces(doc, built, body_of, r)?)
            .ok_or("err_gsd_fill_support_off")?,
        None => under(curve, shared).unwrap_or_default(),
    };
    if faces.is_empty()
        && own.is_some_and(|s| s.continuity.is_some_and(|c| c != FillContinuity::Point))
    {
        return Err("err_gsd_fill_no_support".into());
    }
    Ok(ks::FillSide {
        continuity: continuity.kernel(),
        faces,
    })
}
