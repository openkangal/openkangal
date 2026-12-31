// SPDX-License-Identifier: AGPL-3.0-or-later
//! Multi-sections solid (Multi-sections Solid and Removed
//! Multi-sections Solid, docs/design/multi_sections.md): a closed solid
//! through closed planar sections, bounded by the skin through them and
//! the planar caps of the first and last sections.
//!
//! - **Sections** are closed chains of B-spline curves (lines and arcs in
//!   their exact NURBS form), each in a plane. Two or more, in order.
//! - **Orientation.** Every section is first run counter-clockwise about
//!   the direction of travel (from the section before to the section
//!   after); [`LoftSection::reversed`] turns it from there. All sections
//!   must end up the same way (`Orientation` otherwise); reversing them all
//!   gives the same solid.
//! - **Closing points.** [`Closing::Vertex`] starts a section at the start
//!   of one of its curves. [`Closing::Auto`] chooses the point that lines up
//!   with the closing point of the neighbouring section, seen from the
//!   section centres: a corner where the section has corners, the point on
//!   the curve the direction from its centre meets where it is smooth. The chain of choices
//!   starts at the first section that has an explicit closing point or
//!   corners (its first corner), else at the start of the first section,
//!   and runs from there to both ends.
//! - **Skin** by [`crate::bspline::skin`] with the given coupling and end
//!   directions (tangent surfaces).
//! - **Held.** Where the smooth skin through three or more sections swings
//!   past them and folds (a wide section close to a narrow one), the skin is
//!   made again held between its sections (`SkinSpec::held`): tangent across
//!   every section, but with a new bend there.
//! - **Twist.** Cross-sections of the skin between the sections must stay
//!   simple closed curves that keep their orientation; a skin that folds
//!   onto itself (closing points far apart, sections turned against each
//!   other) is refused as `Twisted` instead of making a self-intersecting
//!   solid. Sections turned against each other (a twisted tower) are
//!   fine as long as the cross-sections stay simple; samples of a straight
//!   side lie on one line and are not taken for a crossing (the crossing
//!   test decides with a tolerance scaled to the section).
//! - **Faces.** The skin is cut along the rows through the corners of the
//!   sections (and at its seam, the closing points) into side faces, one
//!   per segment, numbered from the closing point in the direction of the
//!   first section, also where a segment is a strip of a fraction of a
//!   millimetre; a skin of smooth sections only is cut in two halves.
//!   The caps are planar faces bounded by the edges of the first and last
//!   rows.

mod pieces;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_union;
#[cfg(test)]
mod tests_wing_root;

pub use pieces::cut_at_corners;

use crate::brep::{CoEdge, Solid};
use crate::bspline::{
    skin, BsplineCurve, BsplineSurface, Coupling, EndCondition, Section, Skin, SkinError, SkinSpec,
    SECTION_JOIN,
};
use crate::check::{check_solid, Defect};
use crate::curve::Curve;
use crate::geom::Plane;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// Where a closed section starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Closing {
    /// Lined up with the neighbouring sections (see the module docs).
    #[default]
    Auto,
    /// At the start of curve `i` of the section as given.
    Vertex(usize),
}

/// One section of a multi-sections solid.
#[derive(Clone, Debug, PartialEq)]
pub struct LoftSection {
    /// A closed planar chain: every curve starts where the one before ends,
    /// the last ends where the first starts.
    pub curves: Vec<BsplineCurve>,
    pub closing: Closing,
    /// Run the section clockwise about the direction of travel.
    pub reversed: bool,
}

impl LoftSection {
    pub fn new(curves: Vec<BsplineCurve>) -> LoftSection {
        LoftSection {
            curves,
            closing: Closing::Auto,
            reversed: false,
        }
    }

    pub fn with_closing(mut self, closing: Closing) -> LoftSection {
        self.closing = closing;
        self
    }

    pub fn with_reversed(mut self, reversed: bool) -> LoftSection {
        self.reversed = reversed;
        self
    }
}

/// Options of [`loft`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoftSpec {
    pub coupling: Coupling,
    /// The direction the solid leaves the first section along (a tangent
    /// surface there); turned to point into the solid.
    pub start: Option<DVec3>,
    /// The direction the solid reaches the last section along.
    pub end: Option<DVec3>,
}

impl LoftSpec {
    pub fn new(coupling: Coupling) -> LoftSpec {
        LoftSpec {
            coupling,
            start: None,
            end: None,
        }
    }

    pub fn with_ends(mut self, start: Option<DVec3>, end: Option<DVec3>) -> LoftSpec {
        self.start = start;
        self.end = end;
        self
    }
}

/// Where a face of a multi-sections solid comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoftTag {
    /// Side face `segment` (0, 1, ... from the closing point).
    Side { segment: usize },
    /// The cap on the first section.
    StartCap,
    /// The cap on the last section.
    EndCap,
}

/// A multi-sections solid. Passes [`check_solid`].
#[derive(Clone, Debug)]
pub struct Lofted {
    pub solid: Solid,
    /// Per face of `solid`.
    pub tags: Vec<LoftTag>,
    /// The closing point used on every section.
    pub closing: Vec<DVec3>,
    /// The skin through the sections (all side faces are pieces of it).
    pub skin: Arc<BsplineSurface>,
}

/// Why a multi-sections solid cannot be made.
#[derive(Clone, Debug, PartialEq)]
pub enum LoftError {
    /// Fewer than two sections.
    TooFewSections,
    /// Section `section` is not a closed chain of curves.
    NotClosed { section: usize },
    /// Section `section` does not lie in a plane (or encloses no area).
    NotPlanar { section: usize },
    /// Sections `section` and the one before lie at the same place.
    SamePlace { section: usize },
    /// The sections before and after section `section` lie on the same side of
    /// its plane: they are not in the order they are passed.
    OutOfOrder { section: usize },
    /// Section `section` runs the other way round than the first.
    Orientation { section: usize },
    /// The closing point of section `section` is not one of its vertices.
    ClosingPoint { section: usize },
    /// Section `section` has `found` coupling points, the first `expected`.
    Coupling {
        section: usize,
        found: usize,
        expected: usize,
    },
    /// The tangent direction at the first (`start`) or last section lies in
    /// the section's plane.
    Tangent { start: bool },
    /// The skin folds onto itself between the sections.
    Twisted,
    /// The skin could not be made.
    Skin(SkinError),
    /// The solid failed the checker (a kernel bug).
    InvalidResult(Vec<Defect>),
}

impl std::fmt::Display for LoftError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoftError::TooFewSections => write!(f, "at least two sections are needed"),
            LoftError::NotClosed { section } => write!(f, "section {section} is not closed"),
            LoftError::NotPlanar { section } => write!(f, "section {section} is not planar"),
            LoftError::SamePlace { section } => {
                write!(f, "section {section} lies where the one before lies")
            }
            LoftError::OutOfOrder { section } => write!(
                f,
                "the sections before and after section {section} lie on the same side of it: give the sections in the order the solid passes them"
            ),
            LoftError::Orientation { section } => {
                write!(f, "section {section} runs the other way round")
            }
            LoftError::ClosingPoint { section } => {
                write!(
                    f,
                    "the closing point of section {section} is not a vertex of it"
                )
            }
            LoftError::Coupling {
                section,
                found,
                expected,
            } => write!(
                f,
                "section {section} has {found} coupling points, {expected} expected"
            ),
            LoftError::Tangent { start } => write!(
                f,
                "the tangent direction at the {} section lies in its plane",
                if *start { "first" } else { "last" }
            ),
            LoftError::Twisted => write!(f, "the skin twists onto itself"),
            LoftError::Skin(e) => write!(f, "{e}"),
            LoftError::InvalidResult(d) => write!(f, "invalid result: {}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for LoftError {}

/// Rows of the skin nowhere further apart than this make one cut. Every other
/// row through a corner is an edge, however narrow the strip beside it: the skin
/// has a crease there, and a crease within a face cannot be intersected.
const CUT_MERGE: f64 = 10.0 * tol::LINEAR;

/// Cross-sections sampled per span between sections for the twist check.
const TWIST_ROWS: usize = 24;

/// Points per cross-section in the twist check.
const TWIST_POINTS: usize = 96;

/// The geometry of one section that orientation and closing points need.
struct Shape {
    centre: DVec3,
    /// Area vector (normal times area) of the section as given.
    area: DVec3,
    /// Indices `i` whose curve start is a corner (the tangent turns there).
    corners: Vec<usize>,
}

fn samples(curves: &[BsplineCurve], per: usize) -> Vec<DVec3> {
    let mut out = Vec::with_capacity(curves.len() * per);
    for c in curves {
        let [a, b] = c.domain();
        for k in 0..per {
            out.push(c.eval(a + (b - a) * k as f64 / per as f64));
        }
    }
    out
}

/// Area vector of a closed polygon (Newell).
fn area_vector(points: &[DVec3]) -> DVec3 {
    let c = points.iter().fold(DVec3::ZERO, |a, p| a + *p) / points.len().max(1) as f64;
    let n = points.len();
    (0..n)
        .map(|i| (points[i] - c).cross(points[(i + 1) % n] - c))
        .fold(DVec3::ZERO, |a, v| a + v)
        * 0.5
}

fn shape(k: usize, s: &LoftSection) -> Result<Shape, LoftError> {
    let n = s.curves.len();
    if n == 0 || s.curves.iter().any(|c| c.length() <= tol::LINEAR) {
        return Err(LoftError::NotClosed { section: k });
    }
    for i in 0..n {
        let next = &s.curves[(i + 1) % n];
        if s.curves[i].end().distance(next.start()) > SECTION_JOIN {
            return Err(LoftError::NotClosed { section: k });
        }
    }
    let pts = samples(&s.curves, 24);
    let area = area_vector(&pts);
    let size = pts
        .iter()
        .fold(0.0f64, |m, p| m.max(p.distance(pts[0])))
        .max(tol::LINEAR);
    if area.length() <= 1e-9 * size * size {
        return Err(LoftError::NotPlanar { section: k });
    }
    let normal = area.normalize();
    // The centre of the enclosed area is not needed: the mean of the
    // samples is the reference point of the closing-point directions.
    let centre = pts.iter().fold(DVec3::ZERO, |a, p| a + *p) / pts.len() as f64;
    if pts
        .iter()
        .any(|p| (*p - centre).dot(normal).abs() > 10.0 * tol::LINEAR)
    {
        return Err(LoftError::NotPlanar { section: k });
    }
    let corners = (0..n)
        .filter(|&i| {
            let before = s.curves[(i + n - 1) % n].end_tangent().normalize_or_zero();
            let after = s.curves[i].start_tangent().normalize_or_zero();
            before.angle_between(after) > crate::bspline::TANGENT_BREAK
        })
        .collect();
    Ok(Shape {
        centre,
        area,
        corners,
    })
}

/// The corner of `curves` nearest the direction `dir` from `centre`, or,
/// without corners, where the ray from the centre along `dir` leaves the
/// section: equal sections get the same point.
fn lined_up(
    curves: &[BsplineCurve],
    corners: &[usize],
    centre: DVec3,
    normal: DVec3,
    dir: DVec3,
) -> DVec3 {
    if !corners.is_empty() {
        return corners
            .iter()
            .map(|&i| curves[i].start())
            .max_by(|a, b| {
                let ca = (*a - centre).normalize_or_zero().dot(dir);
                let cb = (*b - centre).normalize_or_zero().dot(dir);
                ca.total_cmp(&cb)
            })
            .unwrap_or(curves[0].start());
    }
    let across = normal.cross(dir);
    let mut out: Option<DVec3> = None;
    let mut take = |p: DVec3| {
        let far = (p - centre).dot(dir);
        if far > 0.0 && out.is_none_or(|q| far > (q - centre).dot(dir)) {
            out = Some(p);
        }
    };
    for c in curves {
        // A joint on the ray may lie on neither curve's two sides of it by
        // rounding: equal sections have theirs there.
        for p in [c.start(), c.end()] {
            if (p - centre).dot(across).abs() <= tol::LINEAR {
                take(p);
            }
        }
        let [t0, t1] = c.domain();
        let side = |t: f64| (c.eval(t) - centre).dot(across);
        const STEPS: usize = 64;
        let at = |k: usize| t0 + (t1 - t0) * k as f64 / STEPS as f64;
        for k in 0..STEPS {
            let (mut a, mut b) = (at(k), at(k + 1));
            let (fa, fb) = (side(a), side(b));
            if fa * fb > 0.0 {
                continue;
            }
            for _ in 0..60 {
                let m = 0.5 * (a + b);
                if side(m) * fa > 0.0 {
                    a = m;
                } else {
                    b = m;
                }
            }
            take(c.eval(if fa == 0.0 { a } else { b }));
        }
    }
    out.unwrap_or(curves[0].start())
}

/// Does the closed polygon (in its own plane) cross itself? Only proper
/// crossings count: the orientation tests are decided with a tolerance
/// scaled to the polygon, so that segments lying on one line (the samples
/// of a straight side) do not cross each other by rounding.
fn self_crossing(points: &[DVec3], normal: DVec3) -> bool {
    let x = normal.any_orthonormal_vector();
    let y = normal.cross(x);
    let p: Vec<DVec2> = points
        .iter()
        .map(|q| DVec2::new(q.dot(x), q.dot(y)))
        .collect();
    let n = p.len();
    let size = p
        .iter()
        .fold(0.0f64, |m, q| m.max(q.distance(p[0])))
        .max(tol::LINEAR);
    // Twice the area of a triangle whose height is below the tolerance.
    let eps = tol::LINEAR * size;
    let side = |o: DVec2, a: DVec2, b: DVec2| {
        let c = (a - o).perp_dot(b - o);
        if c > eps {
            1
        } else if c < -eps {
            -1
        } else {
            0
        }
    };
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (p[j], p[(j + 1) % n]);
            if side(c, d, a) * side(c, d, b) < 0 && side(a, b, c) * side(a, b, d) < 0 {
                return true;
            }
        }
    }
    false
}

/// The multi-sections solid through `sections`; see the module docs.
pub fn loft(sections: &[LoftSection], spec: &LoftSpec) -> Result<Lofted, LoftError> {
    crate::diag::refused(module_path!(), "loft", loft_in(sections, spec))
}

/// [`loft`] without the log line of a refusal.
fn loft_in(sections: &[LoftSection], spec: &LoftSpec) -> Result<Lofted, LoftError> {
    let n = sections.len();
    if n < 2 {
        return Err(LoftError::TooFewSections);
    }
    let shapes = sections
        .iter()
        .enumerate()
        .map(|(k, s)| shape(k, s))
        .collect::<Result<Vec<_>, _>>()?;
    for k in 1..n {
        let size = shapes[k].area.length().sqrt();
        if shapes[k].centre.distance(shapes[k - 1].centre) <= 1e-6 * size.max(1.0) {
            return Err(LoftError::SamePlace { section: k });
        }
    }
    // Every section parts the one before it from the one after it.
    for k in 1..n - 1 {
        let normal = shapes[k].area.normalize();
        let side = |j: usize| (shapes[j].centre - shapes[k].centre).dot(normal);
        let (before, after) = (side(k - 1), side(k + 1));
        let clear = before.abs().min(after.abs()) > tol::LINEAR;
        if clear && before * after > 0.0 {
            return Err(LoftError::OutOfOrder { section: k });
        }
    }
    // Directions of travel at every section.
    let travel: Vec<DVec3> = (0..n)
        .map(|k| {
            let (a, b) = (k.saturating_sub(1), (k + 1).min(n - 1));
            (shapes[b].centre - shapes[a].centre).normalize()
        })
        .collect();
    // Orientation: counter-clockwise about the travel, then the user's flip.
    let all_reversed = sections.iter().all(|s| s.reversed);
    let mut flip = Vec::with_capacity(n);
    for k in 0..n {
        let reversed = sections[k].reversed && !all_reversed;
        if k > 0 && reversed != (sections[0].reversed && !all_reversed) {
            return Err(LoftError::Orientation { section: k });
        }
        let ccw = shapes[k].area.dot(travel[k]) >= 0.0;
        flip.push(ccw == reversed);
    }
    // Closing points.
    let mut closing: Vec<Option<DVec3>> = vec![None; n];
    for (k, s) in sections.iter().enumerate() {
        if let Closing::Vertex(i) = s.closing {
            let c = s
                .curves
                .get(i)
                .ok_or(LoftError::ClosingPoint { section: k })?;
            closing[k] = Some(c.start());
        }
    }
    let anchor = (0..n)
        .find(|&k| closing[k].is_some() || !shapes[k].corners.is_empty())
        .unwrap_or(0);
    if closing[anchor].is_none() {
        let s = &sections[anchor];
        let i = shapes[anchor].corners.first().copied().unwrap_or(0);
        closing[anchor] = Some(s.curves[i].start());
    }
    let order: Vec<(usize, usize)> = (anchor + 1..n)
        .map(|k| (k, k - 1))
        .chain((0..anchor).rev().map(|k| (k, k + 1)))
        .collect();
    for (k, from) in order {
        if closing[k].is_some() {
            continue;
        }
        let prev = closing[from].unwrap_or(sections[from].curves[0].start());
        let normal = shapes[k].area.normalize();
        let mut dir = prev - shapes[from].centre;
        dir -= normal * dir.dot(normal);
        let dir = dir.normalize_or(normal.any_orthonormal_vector());
        closing[k] = Some(lined_up(
            &sections[k].curves,
            &shapes[k].corners,
            shapes[k].centre,
            normal,
            dir,
        ));
    }
    let closing: Vec<DVec3> = closing.into_iter().map(|c| c.unwrap_or_default()).collect();
    let skin_sections: Vec<Section> = (0..n)
        .map(|k| {
            Section::new(sections[k].curves.clone())
                .with_closing_point(closing[k])
                .with_reversed(flip[k])
        })
        .collect();
    // End directions, into the solid.
    let end = |d: Option<DVec3>, k: usize, start: bool| -> Result<EndCondition, LoftError> {
        let Some(d) = d else {
            return Ok(EndCondition::Free);
        };
        let d = d.normalize_or_zero();
        let along = d.dot(travel[k]);
        let normal = shapes[k].area.normalize();
        if d.dot(normal).abs() < 1e-3 {
            return Err(LoftError::Tangent { start });
        }
        Ok(EndCondition::Direction(if along < 0.0 { -d } else { d }))
    };
    let skin_spec = SkinSpec::default()
        .with_coupling(spec.coupling)
        .with_ends(end(spec.start, 0, true)?, end(spec.end, n - 1, false)?);
    let made = skin_of(&skin_sections, &skin_spec, &travel);
    // Sections of very different size close to each other make a smooth skin
    // swing past them and through itself: one that is held between them.
    let made = match made {
        Err(LoftError::Twisted) if n > 2 => {
            let held = SkinSpec {
                held: true,
                ..skin_spec
            };
            skin_of(&skin_sections, &held, &travel)
        }
        other => other,
    };
    let sk = made?;
    let surface = sk.surface;
    // Cuts: the closing points (u = 0) and the corners of every section.
    let mut cuts = vec![0.0];
    for k in 0..n {
        let row = surface
            .iso(1, sk.sections[k])
            .map_err(|e| LoftError::Skin(e.into()))?;
        for &i in &shapes[k].corners {
            let (u, _) = row.closest(sections[k].curves[i].start());
            cuts.push(u);
        }
    }
    cuts.sort_by(f64::total_cmp);
    let apart = |a: f64, b: f64| {
        let row = |u: f64, v: f64| surface.eval(DVec2::new(u, v));
        (sk.sections.iter()).any(|&v| row(a, v).distance(row(b, v)) > CUT_MERGE)
    };
    let mut kept: Vec<f64> = Vec::new();
    for u in cuts {
        // The first cut is the seam, which is the last row too.
        if kept.last().is_none_or(|&l| apart(l, u) && apart(u, 1.0)) {
            kept.push(u);
        }
    }
    if kept.len() == 1 {
        kept.push(0.5);
    }
    // Snap cuts to the knots they stand on (the C0 rows of corners).
    let knots = surface.knots(0).to_vec();
    for u in kept.iter_mut() {
        if let Some(k) = knots.iter().find(|k| (**k - *u).abs() <= 1e-9) {
            *u = *k;
        }
    }
    let solid_and_tags = build(&surface, &kept, &shapes, &travel)?;
    let (solid, tags) = solid_and_tags;
    check_solid(&solid).map_err(LoftError::InvalidResult)?;
    Ok(Lofted {
        solid,
        tags,
        closing,
        skin: Arc::new(surface),
    })
}

/// The closed skin through `sections`, which nowhere twists.
fn skin_of(sections: &[Section], spec: &SkinSpec, travel: &[DVec3]) -> Result<Skin, LoftError> {
    let sk = skin(sections, spec).map_err(|e| match e {
        SkinError::CouplingCount {
            section,
            found,
            expected,
        } => LoftError::Coupling {
            section,
            found,
            expected,
        },
        SkinError::ClosingPoint { section } => LoftError::ClosingPoint { section },
        SkinError::NotJoined { section } | SkinError::EmptySection { section } => {
            LoftError::NotClosed { section }
        }
        e => LoftError::Skin(e),
    })?;
    if !sk.closed {
        return Err(LoftError::NotClosed { section: 0 });
    }
    twist_check(&sk.surface, &sk.sections, travel)?;
    Ok(sk)
}

/// Refuses a skin whose cross-sections between the sections cross
/// themselves, flip or shrink to nothing.
fn twist_check(surface: &BsplineSurface, vs: &[f64], travel: &[DVec3]) -> Result<(), LoftError> {
    let row = |v: f64| -> (Vec<DVec3>, DVec3) {
        let pts: Vec<DVec3> = (0..TWIST_POINTS)
            .map(|j| surface.eval(DVec2::new(j as f64 / TWIST_POINTS as f64, v)))
            .collect();
        let a = area_vector(&pts);
        (pts, a)
    };
    let smallest = vs
        .iter()
        .map(|&v| row(v).1.length())
        .fold(f64::INFINITY, f64::min);
    let small = 1e-2 * smallest;
    for k in 0..vs.len() - 1 {
        let dir = (travel[k] + travel[k + 1]).normalize_or(travel[k]);
        let at = |r: usize| vs[k] + (vs[k + 1] - vs[k]) * r as f64 / TWIST_ROWS as f64;
        let mut areas = vec![row(vs[k]).1.length()];
        for r in 1..TWIST_ROWS {
            let (pts, a) = row(at(r));
            if a.length() < small || a.dot(dir) <= 0.0 || self_crossing(&pts, a.normalize()) {
                return Err(LoftError::Twisted);
            }
            areas.push(a.length());
        }
        areas.push(row(vs[k + 1]).1.length());
        // A row can shrink to a point between two samples (sections turned
        // half a turn against each other): search every dip.
        for r in 1..TWIST_ROWS {
            if areas[r] > areas[r - 1] || areas[r] > areas[r + 1] {
                continue;
            }
            let (mut lo, mut hi) = (at(r - 1), at(r + 1));
            for _ in 0..40 {
                let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                if row(a).1.length() < row(b).1.length() {
                    hi = b;
                } else {
                    lo = a;
                }
            }
            if row(0.5 * (lo + hi)).1.length() < small {
                return Err(LoftError::Twisted);
            }
        }
    }
    // The side must not degenerate (rows that collapse to a point).
    for i in 0..=16 {
        for j in 0..=16 {
            let uv = DVec2::new(i as f64 / 16.0, j as f64 / 16.0);
            let [du, dv] = surface.d1(uv);
            if du.cross(dv).length() <= 1e-12 * (1.0 + du.length_squared() + dv.length_squared()) {
                return Err(LoftError::Twisted);
            }
        }
    }
    Ok(())
}

/// The B-rep: side faces between the cuts, planar caps on the first and
/// last rows.
fn build(
    surface: &BsplineSurface,
    cuts: &[f64],
    shapes: &[Shape],
    travel: &[DVec3],
) -> Result<(Solid, Vec<LoftTag>), LoftError> {
    let m = cuts.len();
    let bad = |e: crate::bspline::BsplineError| LoftError::Skin(e.into());
    let ends: Vec<f64> = cuts.iter().copied().skip(1).chain([1.0]).collect();
    let pieces: Vec<BsplineSurface> = (0..m)
        .map(|i| {
            surface
                .sub_patch([cuts[i], ends[i]], [0.0, 1.0])
                .map_err(|_| {
                    LoftError::Skin(SkinError::Bspline(
                        crate::bspline::BsplineError::BadParameter,
                    ))
                })
        })
        .collect::<Result<_, _>>()?;
    let mut s = Solid::default();
    let bottom: Vec<usize> = cuts
        .iter()
        .map(|&u| s.add_vertex(surface.eval(DVec2::new(u, 0.0))))
        .collect();
    let top: Vec<usize> = cuts
        .iter()
        .map(|&u| s.add_vertex(surface.eval(DVec2::new(u, 1.0))))
        .collect();
    let mut rows = Vec::with_capacity(m);
    for i in 0..m {
        let c = surface.iso(0, cuts[i]).map_err(bad)?;
        rows.push(s.add_edge(
            Curve::Bspline(Arc::new(c)),
            [0.0, 1.0],
            bottom[i],
            top[i],
            false,
        ));
    }
    let mut bots = Vec::with_capacity(m);
    let mut tops = Vec::with_capacity(m);
    for i in 0..m {
        let p = &pieces[i];
        let (a, b) = (cuts[i], ends[i]);
        let lo = p.iso(1, 0.0).map_err(bad)?;
        let hi = p.iso(1, 1.0).map_err(bad)?;
        let next = (i + 1) % m;
        bots.push(s.add_edge(
            Curve::Bspline(Arc::new(lo)),
            [a, b],
            bottom[i],
            bottom[next],
            false,
        ));
        tops.push(s.add_edge(
            Curve::Bspline(Arc::new(hi)),
            [a, b],
            top[i],
            top[next],
            false,
        ));
    }
    let mut faces = Vec::with_capacity(m + 2);
    let mut tags = Vec::with_capacity(m + 2);
    for i in 0..m {
        let next = (i + 1) % m;
        faces.push(s.add_face(
            Surface::Bspline(Arc::new(pieces[i].clone())),
            false,
            vec![vec![
                CoEdge::fwd(bots[i]),
                CoEdge::fwd(rows[next]),
                CoEdge::rev(tops[i]),
                CoEdge::rev(rows[i]),
            ]],
        ));
        tags.push(LoftTag::Side { segment: i });
    }
    let cap = |shape: &Shape, outward: DVec3| {
        let mut normal = shape.area.normalize();
        if normal.dot(outward) < 0.0 {
            normal = -normal;
        }
        let x = normal.any_orthonormal_vector();
        Plane {
            origin: shape.centre,
            x,
            y: normal.cross(x),
        }
    };
    let last = shapes.len() - 1;
    let start = cap(&shapes[0], -travel[0]);
    faces.push(s.add_face(
        Surface::Plane(start),
        false,
        vec![bots.iter().rev().map(|&e| CoEdge::rev(e)).collect()],
    ));
    tags.push(LoftTag::StartCap);
    let end = cap(&shapes[last], travel[last]);
    faces.push(s.add_face(
        Surface::Plane(end),
        false,
        vec![tops.iter().map(|&e| CoEdge::fwd(e)).collect()],
    ));
    tags.push(LoftTag::EndCap);
    s.add_lump(faces);
    Ok((s, tags))
}
