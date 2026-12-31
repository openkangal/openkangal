// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draft angle: chosen faces of a solid turned about their neutral curve so
//! that they make the draft angle with the pulling direction, the kernel
//! operation of the Draft Angle feature (docs/design/draft_angle.md).
//!
//! Every drafted face is replaced by a surface of the same family that holds
//! the face's intersection with the neutral plane (the neutral curve, which
//! stays where it is):
//!
//! - a plane turns about its neutral line;
//! - a cylinder or cone whose axis is the pulling direction becomes the cone
//!   through its neutral circle with the draft angle as half angle.
//!
//! The rest of the solid keeps its surfaces. Like the solid offset of the
//! Shell, the solid is rebuilt with the **same topology**: vertices are
//! solved where their (new) surfaces meet, edges are mapped or intersected
//! again, so the neighbouring faces are extended or trimmed. A draft that
//! would change the topology (a face shrinking to nothing, faces crossing)
//! is an error.
//!
//! With a parting plane the solid is first cut there: only the side the
//! pulling direction points to is drafted, the other side is kept as it is
//! (or drafted with the opposite pulling direction: draft both sides, with
//! an angle of its own if one is given), and the two halves are united again.
//! Limiting planes work the same way: what lies on their far side is kept as
//! it is. With several planes the solid is cut at one after the other.

mod error;
mod needed;
mod pinch;
mod reflect;
mod spline_wall;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_kinds;
mod variable;

use crate::boolean::{intersect, subtract, unite, BooleanResult, History, Operand};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::check::{check_solid, check_solid_deep_near, Defect};
use crate::curve::{Curve, Line};
use crate::geom::{Frame, Plane};
use crate::intersect::{signed_distance, surface_surface, Aabb, IsectGeom};
use crate::primitive::make_box;
use crate::shell::offset::{defect_faces, fits, mapped, range_on, reversed, solve_rows};
use crate::surface::{Cone, Surface};
use crate::tol;
pub use error::DraftError;
use glam::{DVec2, DVec3};
pub use needed::{needed, Needed};
use reflect::Contact;
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

/// A draft request (see the module documentation).
#[derive(Clone, Debug, PartialEq)]
pub struct DraftSpec {
    /// The faces to draft.
    pub faces: Vec<FaceId>,
    /// The draft angle in radians, in `(−90°, 90°)` and not 0. Positive:
    /// the part gets thinner along the pulling direction.
    pub angle: f64,
    /// The neutral plane: the drafted faces keep their curve on it.
    pub neutral: Plane,
    /// The pulling direction (the part leaves the mould along it).
    pub pull: DVec3,
    /// The parting plane: only the side the pulling direction points to is
    /// drafted. `None`: the whole faces are drafted.
    pub parting: Option<Plane>,
    /// With a parting plane: the other side is drafted too, with the
    /// opposite pulling direction (it leaves the other half of the mould).
    pub both_sides: bool,
    /// The angle of that other side; `None`: `angle`.
    pub other_angle: Option<f64>,
    /// Limiting planes (limiting elements): the faces are drafted
    /// only on the side their normals point to, of all of them; beyond them
    /// the faces keep their shape, with a step face at the plane where the
    /// two meet.
    pub limits: Vec<Plane>,
    /// Draft from a reflect line: `faces` are rounds, and the walls that run
    /// into them smoothly turn about them (`reflect`); the neutral plane is
    /// not used.
    pub reflect: bool,
    /// Angles at places of the neutral line, in radians: a flat wall with
    /// such places leans by them, and by `angle` at an end without one
    /// (`variable`).
    pub points: Vec<(DVec3, f64)>,
}

impl DraftSpec {
    /// Faces drafted by `angle` about `neutral`, pulled along the
    /// neutral's normal.
    pub fn new(faces: Vec<FaceId>, angle: f64, neutral: Plane) -> DraftSpec {
        DraftSpec {
            faces,
            angle,
            neutral,
            pull: neutral.normal(),
            parting: None,
            both_sides: false,
            other_angle: None,
            limits: Vec::new(),
            reflect: false,
            points: Vec::new(),
        }
    }

    /// The rounds `rounds` as the faces walls are drafted from by `angle`,
    /// pulled along `pull`.
    pub fn from_rounds(rounds: Vec<FaceId>, angle: f64, pull: DVec3) -> DraftSpec {
        let x = pull.any_orthogonal_vector().normalize_or_zero();
        let neutral = Plane {
            origin: DVec3::ZERO,
            x,
            y: pull.normalize_or_zero().cross(x),
        };
        DraftSpec {
            reflect: true,
            ..DraftSpec::new(rounds, angle, neutral).with_pull(pull)
        }
    }

    /// The angle `angle` at the place `at` of the neutral line.
    pub fn with_point(mut self, at: DVec3, angle: f64) -> DraftSpec {
        self.points.push((at, angle));
        self
    }

    pub fn with_pull(mut self, pull: DVec3) -> DraftSpec {
        self.pull = pull;
        self
    }

    pub fn with_parting(mut self, parting: Plane) -> DraftSpec {
        self.parting = Some(parting);
        self
    }

    pub fn with_both_sides(mut self, both: bool) -> DraftSpec {
        self.both_sides = both;
        self
    }

    /// The angle of the side the pulling direction points away from.
    pub fn with_other_angle(mut self, angle: Option<f64>) -> DraftSpec {
        self.other_angle = angle;
        self
    }

    /// Drafted only on the side `limit`'s normal points to (and that of
    /// every other limit).
    pub fn with_limit(mut self, limit: Plane) -> DraftSpec {
        self.limits.push(limit);
        self
    }

    fn validate(&self) -> Result<(), DraftError> {
        if self.faces.is_empty() {
            return Err(DraftError::NoFaces);
        }
        let steep = |a: &f64| !a.is_finite() || a.abs() >= FRAC_PI_2 - 1e-6;
        if self.points.iter().any(|p| steep(&p.1)) {
            return Err(DraftError::BadValue(
                "the draft angle must be between -90 and 90 degrees",
            ));
        }
        for a in std::iter::once(self.angle).chain(self.other_angle) {
            if !a.is_finite() || a.abs() >= FRAC_PI_2 - 1e-6 {
                return Err(DraftError::BadValue(
                    "the draft angle must be between -90 and 90 degrees",
                ));
            }
            if a.abs() <= tol::ANGULAR {
                return Err(DraftError::BadValue("the draft angle must not be zero"));
            }
        }
        if self.pull.try_normalize().is_none() {
            return Err(DraftError::BadValue("the pulling direction has no length"));
        }
        if self.neutral.normal().try_normalize().is_none() {
            return Err(DraftError::BadValue("the neutral plane has no normal"));
        }
        if self.both_sides && self.parting.is_none() {
            return Err(DraftError::BadValue(
                "drafting both sides needs a parting plane",
            ));
        }
        if self
            .limits
            .iter()
            .any(|l| l.normal().try_normalize().is_none())
        {
            return Err(DraftError::BadValue("the limiting plane has no normal"));
        }
        Ok(())
    }
}

/// Where a face of the result comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftFace {
    /// Input face `face` (a piece of it when a parting plane cut it);
    /// `drafted` when its surface was turned.
    Input { face: FaceId, drafted: bool },
    /// What is left of the cut at the parting plane (a step between the
    /// drafted side and the side that was kept).
    Parting,
}

/// The drafted solid. Passes [`check_solid`]; `faces` says where each of
/// its faces comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Drafted {
    pub solid: Solid,
    pub faces: Vec<DraftFace>,
}

/// How a drafted face's points move: used to start the vertex solve and to
/// predict edges.
#[derive(Clone, Copy, Debug)]
enum Motion {
    /// Rotation by `angle` about the line through `point` along unit `axis`.
    Turn {
        point: DVec3,
        axis: DVec3,
        angle: f64,
    },
    /// A surface of revolution about the line through `center` along unit
    /// `z`, its generators turned about the neutral circle of radius
    /// `radius` from half angle `from` to `to`.
    Revolve {
        center: DVec3,
        z: DVec3,
        radius: f64,
        from: f64,
        to: f64,
    },
    /// A round about the line through `origin` along unit `z` whose tube
    /// moved by `shift` in its meridian half plane (radially, along `z`):
    /// a round that follows the draft of a face it is tangent to.
    Meridian {
        origin: DVec3,
        z: DVec3,
        shift: DVec2,
    },
}

/// A straight profile in the meridian half plane of an axis, in (ρ, h)
/// coordinates: the profile of a plane square to the axis, or of a
/// cylinder or cone about it. `dir` is a unit vector pointing up the axis
/// (or outwards for a plane), `normal` its left perpendicular.
#[derive(Clone, Copy, Debug)]
struct Profile {
    point: DVec2,
    dir: DVec2,
}

impl Profile {
    fn normal(&self) -> DVec2 {
        self.dir.perp()
    }

    /// Signed distance of `q` from the line.
    fn distance(&self, q: DVec2) -> f64 {
        self.normal().dot(q - self.point)
    }

    /// The profile of surface `s` about the axis through `o` along unit
    /// `z`, or `None` when `s` is not turned about that axis with a
    /// straight generator.
    fn of(s: &Surface, o: DVec3, z: DVec3) -> Option<Profile> {
        let height = |p: DVec3| (p - o).dot(z);
        let coaxial = |f: &Frame| {
            (f.origin - o).cross(z).length() <= tol::LINEAR && f.z.cross(z).length() <= 1e-9
        };
        let (point, dir) = match s {
            Surface::Plane(p) => {
                if p.normal().normalize().cross(z).length() > 1e-9 {
                    return None;
                }
                (DVec2::new(0.0, height(p.origin)), DVec2::X)
            }
            Surface::Cylinder(c) if coaxial(&c.frame) => (DVec2::new(c.radius, 0.0), DVec2::Y),
            Surface::Cone(c) if coaxial(&c.frame) => (
                DVec2::new(c.radius, height(c.frame.origin)),
                DVec2::new(c.half_angle.tan(), c.frame.z.dot(z)).normalize(),
            ),
            _ => return None,
        };
        let dir = if dir.y < 0.0 || (dir.y == 0.0 && dir.x < 0.0) {
            -dir
        } else {
            dir
        };
        Some(Profile { point, dir })
    }
}

/// A round (a torus about the pulling direction) that follows the draft:
/// its tube keeps its radius and is moved to touch its two tangent
/// neighbours again, as their new surfaces stand.
#[derive(Clone, Copy, Debug)]
struct Round {
    origin: DVec3,
    z: DVec3,
    /// The round and its two tangent neighbours.
    face: FaceId,
    faces: [FaceId; 2],
    /// The tube's new centre in the meridian half plane.
    centre: DVec2,
    /// The neighbours' profiles before and after, and the centre's signed
    /// distance from each.
    old: [Profile; 2],
    new: [Profile; 2],
    offset: [f64; 2],
}

impl Round {
    /// When vertex `p` lies on one of the round's tangent edges (with
    /// neighbour `faces[i]`): `i`, the new touching point in the meridian
    /// half plane and the radial direction of `p`.
    fn contact(&self, p: DVec3) -> Option<(usize, DVec2, DVec3)> {
        let l = p - self.origin;
        let h = l.dot(self.z);
        let e = (l - self.z * h).try_normalize()?;
        let q = DVec2::new((l - self.z * h).length(), h);
        (0..2)
            .find(|&i| self.old[i].distance(q).abs() <= tol::LINEAR)
            .map(|i| (i, self.centre - self.new[i].normal() * self.offset[i], e))
    }

    /// The new place of vertex `p` on a tangent edge of the round: on the
    /// new touching circle, where the vertex's other faces `others` cut it
    /// (the touching circle is exact; the faces touch along it, so it is
    /// not found by Newton steps across both). `None` when `p` is not on a
    /// tangent edge; `Some(None)` when the other faces miss the circle.
    fn place(&self, p: DVec3, faces: &[FaceId], surfaces: &[Surface]) -> Option<Option<DVec3>> {
        let (i, foot, e) = self.contact(p)?;
        let others: Vec<FaceId> = faces
            .iter()
            .copied()
            .filter(|&g| g != self.face && g != self.faces[i])
            .collect();
        let ey = self.z.cross(e);
        let at = |t: f64| self.origin + self.z * foot.y + (e * t.cos() + ey * t.sin()) * foot.x;
        let Some(&first) = others.first() else {
            return Some(Some(at(0.0)));
        };
        let g = |t: f64| signed_distance(&surfaces[first], at(t));
        let mut t = 0.0;
        for _ in 0..60 {
            let v = g(t);
            if v.abs() <= 1e-3 * tol::LINEAR {
                break;
            }
            let h = 1e-7;
            let d = (g(t + h) - g(t - h)) / (2.0 * h);
            if !d.is_finite() || d.abs() <= f64::MIN_POSITIVE {
                return Some(None);
            }
            t -= v / d;
        }
        let x = at(t);
        let ok = others
            .iter()
            .all(|&o| signed_distance(&surfaces[o], x).abs() <= 0.1 * tol::LINEAR);
        Some(ok.then_some(x))
    }
}

/// The new surface of round `f` (a torus whose two tangent neighbours
/// are planes square to its axis or cylinders and cones about it), or
/// `None` when neither neighbour changed.
fn follow_round(
    solid: &Solid,
    f: FaceId,
    surfaces: &[Surface],
    changed: &[bool],
) -> Result<Option<(Surface, Motion, Round)>, DraftError> {
    let Surface::Torus(t) = &solid.faces[f].surface else {
        return Ok(None);
    };
    let refuse = DraftError::UnsupportedSurface {
        face: f,
        what: "a round follows the draft only between two faces turned about its axis",
    };
    let mut around: Vec<FaceId> = Vec::new();
    for ce in solid.faces[f].loops.iter().flatten() {
        let edge = &solid.edges[ce.edge];
        if edge.seam {
            continue;
        }
        let p = edge.eval(0.5 * (edge.t0 + edge.t1));
        for g in solid.edge_faces(ce.edge) {
            if g != f && !around.contains(&g) && tangent_at(solid, f, g, p) {
                around.push(g);
            }
        }
    }
    if !around.iter().any(|&g| changed[g]) {
        return Ok(None);
    }
    let &[g0, g1] = &around[..] else {
        return Err(refuse);
    };
    let (o, z) = (t.frame.origin, t.frame.z);
    let profile = |s: &Surface| Profile::of(s, o, z);
    let (Some(a0), Some(a1), Some(b0), Some(b1)) = (
        profile(&solid.faces[g0].surface),
        profile(&solid.faces[g1].surface),
        profile(&surfaces[g0]),
        profile(&surfaces[g1]),
    ) else {
        return Err(refuse);
    };
    let old_centre = DVec2::new(t.major, 0.0);
    let offset = [a0.distance(old_centre), a1.distance(old_centre)];
    // n_i · c = offset_i + n_i · p_i for both new profiles.
    let (n0, n1) = (b0.normal(), b1.normal());
    let (r0, r1) = (offset[0] + n0.dot(b0.point), offset[1] + n1.dot(b1.point));
    let det = n0.perp_dot(n1);
    if det.abs() <= 1e-9 {
        return Err(refuse);
    }
    let centre = DVec2::new(r0 * n1.y - r1 * n0.y, n0.x * r1 - n1.x * r0) / det;
    if !centre.is_finite() || centre.x - t.minor <= 10.0 * tol::LINEAR {
        return Err(DraftError::DoesNotFit { faces: vec![f] });
    }
    let torus = crate::surface::Torus {
        frame: Frame {
            origin: o + z * centre.y,
            ..t.frame
        },
        major: centre.x,
        minor: t.minor,
    };
    let round = Round {
        face: f,
        faces: [g0, g1],
        origin: o,
        z,
        centre,
        old: [a0, a1],
        new: [b0, b1],
        offset,
    };
    Ok(Some((
        Surface::Torus(torus),
        Motion::Meridian {
            origin: o,
            z,
            shift: centre - old_centre,
        },
        round,
    )))
}

impl Motion {
    fn apply(&self, p: DVec3) -> DVec3 {
        match *self {
            Motion::Turn { point, axis, angle } => point + rotate(p - point, axis, angle),
            Motion::Meridian { origin, z, shift } => {
                let l = p - origin;
                let rho = l - z * l.dot(z);
                match rho.try_normalize() {
                    Some(e) => p + e * shift.x + z * shift.y,
                    None => p + z * shift.y,
                }
            }
            Motion::Revolve {
                center,
                z,
                radius,
                from,
                to,
            } => {
                let l = p - center;
                let rho = l - z * l.dot(z);
                let Some(e) = rho.try_normalize() else {
                    // On the axis (an apex): it stays on the axis, at the
                    // height where the new generators reach it.
                    let apex = center - z * (radius / to.tan());
                    return if to.tan().abs() > tol::PARAM { apex } else { p };
                };
                let q = center + e * radius;
                let g_old = e * from.sin() + z * from.cos();
                let g_new = e * to.sin() + z * to.cos();
                q + g_new * (p - q).dot(g_old)
            }
        }
    }
}

/// `v` turned by `angle` about unit `k` (Rodrigues).
fn rotate(v: DVec3, k: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    v * c + k.cross(v) * s + k * k.dot(v) * (1.0 - c)
}

/// The new surface of drafted face `f` and how its points move.
fn draft_surface(
    solid: &Solid,
    f: FaceId,
    angle: f64,
    neutral: &Plane,
    pull: DVec3,
) -> Result<(Surface, Option<Motion>), DraftError> {
    let face = &solid.faces[f];
    let m = neutral.normal().normalize();
    let o_n = neutral.origin;
    let sigma = if face.reversed { -1.0 } else { 1.0 };
    match &face.surface {
        Surface::Plane(p) => {
            let n = face.plane().expect("a plane").normal().normalize();
            let k = n.dot(m);
            if 1.0 - k * k <= 1e-12 {
                return Err(DraftError::ParallelToNeutral { face: f });
            }
            // A point of the neutral line: the plane meets the neutral.
            let c = m.dot(o_n - p.origin);
            let b = c / (1.0 - k * k);
            let point = p.origin + n * (-k * b) + m * b;
            let u = n.cross(m).normalize();
            // The new outward normal n' ⟂ u with n'·pull = sin(angle),
            // the one nearest to n.
            let dp = pull - u * pull.dot(u);
            let kd = dp.length();
            let s = angle.sin() / kd.max(f64::MIN_POSITIVE);
            if kd <= tol::ANGULAR || s.abs() >= 1.0 {
                return Err(DraftError::Unreachable { face: f });
            }
            let a = dp / kd;
            let bb = u.cross(a);
            let cc = (1.0 - s * s).sqrt();
            let n_new = a * s + bb * if n.dot(bb) < 0.0 { -cc } else { cc };
            let turn = u.dot(n.cross(n_new)).atan2(n.dot(n_new));
            let s_new = n_new * sigma;
            let plane = Plane {
                origin: point,
                x: u,
                y: s_new.cross(u),
            };
            Ok((
                Surface::Plane(plane),
                Some(Motion::Turn {
                    point,
                    axis: u,
                    angle: turn,
                }),
            ))
        }
        Surface::Cylinder(_) | Surface::Cone(_) => {
            let (frame, radius_at, from) = match &face.surface {
                Surface::Cylinder(c) => (c.frame, None, 0.0),
                Surface::Cone(c) => (c.frame, Some(*c), c.half_angle),
                _ => unreachable!(),
            };
            let z = frame.z;
            if z.cross(pull).length() > 1e-9 {
                return Err(DraftError::UnsupportedSurface {
                    face: f,
                    what: "its axis is not the pulling direction",
                });
            }
            if z.cross(m).length() > 1e-9 {
                return Err(DraftError::UnsupportedSurface {
                    face: f,
                    what: "the neutral element is not square to its axis",
                });
            }
            // Height of the neutral plane on the axis.
            let v_n = (o_n - frame.origin).dot(m) / z.dot(m);
            let radius = match radius_at {
                None => match &face.surface {
                    Surface::Cylinder(c) => c.radius,
                    _ => unreachable!(),
                },
                Some(c) => c.radius_at(v_n),
            };
            if radius <= 10.0 * tol::LINEAR {
                return Err(DraftError::DoesNotFit { faces: vec![f] });
            }
            let s_z = z.dot(pull.normalize()).signum();
            let to = -sigma * s_z * angle;
            let center = frame.origin + z * v_n;
            let cone = Cone {
                frame: Frame {
                    origin: center,
                    ..frame
                },
                radius,
                half_angle: to,
            };
            Ok((
                Surface::Cone(cone),
                Some(Motion::Revolve {
                    center,
                    z,
                    radius,
                    from,
                    to,
                }),
            ))
        }
        Surface::Sphere(_) => Err(DraftError::UnsupportedSurface {
            face: f,
            what: "a spherical face cannot be drafted",
        }),
        Surface::Torus(_) => Err(DraftError::UnsupportedSurface {
            face: f,
            what: "a toroidal face cannot be drafted",
        }),
        // Its points move along their normals, where the vertex solve goes
        // by itself: no motion to start it with.
        Surface::Extrusion(wall) => {
            let heights = face.loops.iter().flatten().flat_map(|ce| {
                let e = &solid.edges[ce.edge];
                (0..=4).map(|k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 4.0))
            });
            let span = heights
                .map(|p| (p - wall.frame.origin).dot(wall.frame.z))
                .fold([f64::INFINITY, f64::NEG_INFINITY], |s, h| {
                    [s[0].min(h), s[1].max(h)]
                });
            spline_wall::drafted(wall, sigma, angle, neutral, pull.normalize(), span)
                .map(|s| (s, None))
                .map_err(|e| match e {
                    spline_wall::NoDraft::Unsupported(what) => {
                        DraftError::UnsupportedSurface { face: f, what }
                    }
                    spline_wall::NoDraft::Folds => DraftError::DoesNotFit { faces: vec![f] },
                })
        }
        Surface::Sweep(_) => Err(DraftError::UnsupportedSurface {
            face: f,
            what: "a swept face has no exact draft",
        }),
        Surface::Bspline(_) => Err(DraftError::UnsupportedSurface {
            face: f,
            what: "a free-form face has no exact draft",
        }),
    }
}

/// The draft of `solid` (see the module documentation).
pub fn draft(solid: &Solid, spec: &DraftSpec) -> Result<Drafted, DraftError> {
    crate::diag::refused(module_path!(), "draft", draft_in(solid, spec))
}

/// [`draft`] without the log line of a refusal.
fn draft_in(solid: &Solid, spec: &DraftSpec) -> Result<Drafted, DraftError> {
    spec.validate()?;
    check_solid(solid).map_err(DraftError::InvalidInput)?;
    let n = solid.faces.len();
    let mut chosen = vec![false; n];
    for &f in &spec.faces {
        if f >= n {
            return Err(DraftError::UnknownFace(f));
        }
        chosen[f] = true;
    }
    let pull = spec.pull.normalize();
    if !spec
        .points
        .iter()
        .all(|p| variable::on_a_line(solid, spec, p.0))
    {
        return Err(DraftError::BadValue(
            "a point with an angle of its own is not on the neutral line of a flat face to draft",
        ));
    }
    if let Some((limit, rest)) = spec.limits.split_first() {
        // Within this limit the others hold too; beyond it nothing changes.
        let within = DraftSpec {
            limits: rest.to_vec(),
            ..spec.clone()
        };
        let up = limit.normal().normalize();
        return split_draft(solid, &chosen, limit.origin, up, [Some(&within), None]);
    }
    let Some(parting) = spec.parting else {
        let turn = Turn::new(solid, spec, pull)?;
        if spec.reflect {
            chosen = (0..n)
                .map(|f| turn.walls.iter().any(|w| w.0 == f))
                .collect();
        }
        let out = draft_or_open(solid, &chosen, &turn)?;
        return Ok(Drafted {
            solid: out,
            faces: (0..n)
                .map(|face| DraftFace::Input {
                    face,
                    drafted: chosen[face],
                })
                .collect(),
        });
    };
    let pn = parting.normal().normalize();
    let along = pn.dot(pull);
    if along.abs() <= 1e-9 {
        return Err(DraftError::BadValue(
            "the parting element is parallel to the pulling direction",
        ));
    }
    let upper = DraftSpec {
        parting: None,
        both_sides: false,
        other_angle: None,
        ..spec.clone()
    };
    let lower = spec.both_sides.then(|| DraftSpec {
        angle: spec.other_angle.unwrap_or(spec.angle),
        pull: -spec.pull,
        ..upper.clone()
    });
    split_draft(
        solid,
        &chosen,
        parting.origin,
        pn * along.signum(),
        [Some(&upper), lower.as_ref()],
    )
}

/// One half of a cut solid: the solid and, per face, the input face it
/// comes from (`None` for the cap at the parting plane).
struct Half {
    solid: Solid,
    from: Vec<Option<FaceId>>,
}

fn half_of(result: BooleanResult) -> Option<Half> {
    match result {
        BooleanResult::Empty => None,
        BooleanResult::Solid { solid, history } => Some(Half {
            from: sources(&history),
            solid,
        }),
    }
}

fn sources(history: &History) -> Vec<Option<FaceId>> {
    history
        .faces
        .iter()
        .map(|o| (o.source.operand == Operand::A).then_some(o.source.face))
        .collect()
}

/// The box beyond `plane` on the side opposite to `up`, large enough to
/// hold every part of `solid` there.
fn half_space(solid: &Solid, point: DVec3, up: DVec3) -> Result<Solid, DraftError> {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    let mut add = |p: DVec3| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    for &v in &solid.vertices {
        add(v);
    }
    for e in &solid.edges {
        for k in 0..=8 {
            add(e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 8.0));
        }
    }
    add(point);
    let size = 2.0 * (hi - lo).length() + 10.0;
    let hint = if up.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    let frame = Frame::new(point, -up, hint)
        .ok_or(DraftError::BadValue("the parting plane has no normal"))?;
    let frame = Frame {
        origin: point - frame.x * size - frame.y * size,
        ..frame
    };
    make_box(&frame, 2.0 * size, 2.0 * size, size)
        .map_err(|_| DraftError::BadValue("the part is too large to cut"))
}

/// The draft with a parting or limiting plane through `point`: cut there,
/// draft each half with its own request (`halves`: the side `up` points to,
/// the other; `None` keeps it as it is), unite.
fn split_draft(
    solid: &Solid,
    chosen: &[bool],
    point: DVec3,
    up: DVec3,
    specs: [Option<&DraftSpec>; 2],
) -> Result<Drafted, DraftError> {
    let lower_box = half_space(solid, point, up)?;
    let upper = half_of(subtract(solid, &lower_box).map_err(DraftError::Boolean)?);
    let lower = half_of(intersect(solid, &lower_box).map_err(DraftError::Boolean)?);
    let run = |half: &Half, spec: Option<&DraftSpec>| -> Result<_, DraftError> {
        let input = |f: FaceId| half.from.get(f).copied().flatten();
        let whole = |face: FaceId, drafted: bool| match input(face) {
            Some(face) => DraftFace::Input { face, drafted },
            None => DraftFace::Parting,
        };
        let marked: Vec<FaceId> = (0..half.from.len())
            .filter(|&f| input(f).is_some_and(|f| chosen[f]))
            .collect();
        let Some(spec) = spec.filter(|_| !marked.is_empty()) else {
            let faces = (0..half.from.len()).map(|f| whole(f, false)).collect();
            return Ok((half.solid.clone(), faces));
        };
        let spec = DraftSpec {
            faces: marked,
            ..spec.clone()
        };
        let made = draft_in(&half.solid, &spec).map_err(|e| e.mapped(&input))?;
        let faces: Vec<DraftFace> = made
            .faces
            .into_iter()
            .map(|f| match f {
                DraftFace::Input { face, drafted } => whole(face, drafted),
                DraftFace::Parting => DraftFace::Parting,
            })
            .collect();
        Ok((made.solid, faces))
    };
    let [up_part, low_part] = [(upper, specs[0]), (lower, specs[1])]
        .map(|(half, spec)| half.as_ref().map(|h| run(h, spec)).transpose());
    let (up_part, low_part) = (up_part?, low_part?);
    let (solid, faces) = match (up_part, low_part) {
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => return Err(DraftError::NoFaces),
        (Some((a, fa)), Some((b, fb))) => {
            match unite(&a, &b).map_err(DraftError::Boolean)? {
                BooleanResult::Empty => return Err(DraftError::NoFaces),
                BooleanResult::Solid { solid, history } => {
                    let faces = history
                        .faces
                        .iter()
                        .map(|o| {
                            let pick = |op: Operand, f: FaceId| match op {
                                Operand::A => fa[f],
                                Operand::B => fb[f],
                            };
                            let first = pick(o.source.operand, o.source.face);
                            // A merged face that holds a piece of an input
                            // face is that face (the cap is never merged
                            // with an input face of the other half).
                            if first == DraftFace::Parting {
                                o.merged
                                    .iter()
                                    .map(|m| pick(m.operand, m.face))
                                    .find(|d| *d != DraftFace::Parting)
                                    .unwrap_or(first)
                            } else {
                                first
                            }
                        })
                        .collect();
                    (solid, faces)
                }
            }
        }
    };
    check_solid(&solid).map_err(DraftError::InvalidResult)?;
    Ok(Drafted { solid, faces })
}

/// How the chosen faces are turned.
struct Turn<'a> {
    angle: f64,
    neutral: &'a Plane,
    points: &'a [(DVec3, f64)],
    pull: DVec3,
    /// From a reflect line: every wall with the round it turns about.
    walls: Vec<(FaceId, FaceId)>,
}

impl<'a> Turn<'a> {
    fn new(solid: &Solid, spec: &'a DraftSpec, pull: DVec3) -> Result<Turn<'a>, DraftError> {
        let walls = if spec.reflect {
            reflect::walls(solid, &spec.faces, pull)?
        } else {
            Vec::new()
        };
        Ok(Turn {
            angle: spec.angle,
            neutral: &spec.neutral,
            points: &spec.points,
            pull,
            walls,
        })
    }

    /// The new surface of face `f`, how its points move, and where it leaves
    /// the round it turns about.
    #[allow(clippy::type_complexity)]
    fn surface(
        &self,
        solid: &Solid,
        f: FaceId,
    ) -> Result<(Surface, Option<Motion>, Option<Contact>), DraftError> {
        if let Some(&pair) = self.walls.iter().find(|w| w.0 == f) {
            let t = reflect::turned(solid, pair, self.angle, self.pull)?;
            return Ok((t.surface, Some(t.motion), Some(t.contact)));
        }
        if !self.points.is_empty() {
            let (a, p) = (self.angle, self.points);
            if let Some(s) = variable::drafted(solid, f, a, p, self.neutral, self.pull)? {
                return Ok((s, None, None));
            }
        }
        let (s, m) = draft_surface(solid, f, self.angle, self.neutral, self.pull)?;
        Ok((s, m, None))
    }
}

/// [`draft_whole`]; where that does not fit and a face only touches a
/// drafted face's tangent edge, the touch is opened first (`pinch`) and the
/// draft run again. When that does not build either, the first refusal
/// stands.
fn draft_or_open(solid: &Solid, chosen: &[bool], turn: &Turn<'_>) -> Result<Solid, DraftError> {
    match draft_whole(solid, chosen, turn) {
        Err(e @ DraftError::DoesNotFit { .. }) => pinch::open_pinches(solid, chosen)
            .and_then(|s| draft_whole(&s, chosen, turn).ok())
            .ok_or(e),
        r => r,
    }
}

/// `solid` with the faces marked in `chosen` drafted, same topology.
/// Passes [`check_solid_deep`](crate::check::check_solid_deep).
fn draft_whole(solid: &Solid, chosen: &[bool], turn: &Turn<'_>) -> Result<Solid, DraftError> {
    let n = solid.faces.len();
    let mut surfaces: Vec<Surface> = solid.faces.iter().map(|f| f.surface.clone()).collect();
    let mut motions: Vec<Option<Motion>> = vec![None; n];
    let mut contacts: Vec<Contact> = Vec::new();
    // Chosen rounds (tori) follow the faces they join instead of being
    // drafted themselves.
    let follower: Vec<bool> = (0..n)
        .map(|f| chosen[f] && matches!(solid.faces[f].surface, Surface::Torus(_)))
        .collect();
    for f in 0..n {
        if chosen[f] && !follower[f] {
            let (s, m, c) = turn.surface(solid, f)?;
            surfaces[f] = s;
            motions[f] = m;
            contacts.extend(c);
        }
    }
    let changed: Vec<bool> = (0..n).map(|f| chosen[f] && !follower[f]).collect();
    let mut rounds: Vec<Option<Round>> = vec![None; n];
    for f in (0..n).filter(|&f| follower[f]) {
        if let Some((s, m, r)) = follow_round(solid, f, &surfaces, &changed)? {
            surfaces[f] = s;
            motions[f] = Some(m);
            rounds[f] = Some(r);
        }
    }
    check_tangency(solid, chosen, &follower, &turn.walls)?;
    check_apex(solid, &motions, &surfaces)?;
    let predict = |p: DVec3, faces: &[FaceId]| -> DVec3 {
        let moved: Vec<DVec3> = faces
            .iter()
            .filter_map(|&f| motions[f].map(|m| m.apply(p)))
            .collect();
        if moved.is_empty() {
            p
        } else {
            moved.iter().copied().sum::<DVec3>() / moved.len() as f64
        }
    };
    // Vertices.
    let mut vertices = Vec::with_capacity(solid.vertices.len());
    for (v, &p) in solid.vertices.iter().enumerate() {
        let faces = solid.vertex_faces(v);
        if faces.iter().all(|&f| !chosen[f]) {
            vertices.push(p);
            continue;
        }
        // On a tangent edge of a round that follows the draft.
        if let Some(placed) = faces.iter().find_map(|&f| {
            rounds[f]
                .as_ref()
                .and_then(|r| r.place(p, &faces, &surfaces))
        }) {
            vertices.push(placed.ok_or(DraftError::DoesNotFit {
                faces: faces.clone(),
            })?);
            continue;
        }
        // On the line where a turned wall leaves its round.
        let on = |c: &&Contact| faces.contains(&c.wall) && faces.contains(&c.round);
        if let Some(c) = contacts.iter().find(on) {
            let others: Vec<FaceId> = faces
                .iter()
                .copied()
                .filter(|&f| f != c.wall && f != c.round)
                .collect();
            let guess = motions[c.wall].map_or(p, |m| m.apply(p));
            let placed = c.place(guess, &others, &surfaces);
            vertices.push(placed.ok_or(DraftError::DoesNotFit { faces })?);
            continue;
        }
        // A vertex on the seam of a cylinder or cone stays on its seam line
        // (the meridian plane through the frame's x axis).
        let seams: Vec<(DVec3, DVec3)> = faces
            .iter()
            .filter(|&&f| {
                solid.faces[f].loops.iter().flatten().any(|ce| {
                    let e = &solid.edges[ce.edge];
                    e.seam && (e.start == v || e.end == v)
                })
            })
            .filter_map(|&f| match &surfaces[f] {
                Surface::Cylinder(c) => Some((c.frame.origin, c.frame.y)),
                Surface::Cone(c) => Some((c.frame.origin, c.frame.y)),
                _ => None,
            })
            .collect();
        let mut x = predict(p, &faces);
        for &f in &faces {
            if let Some(pole) = solid.faces[f].surface.pole_at(p, 10.0 * tol::LINEAR) {
                if let Some(q) = surfaces[f]
                    .poles()
                    .into_iter()
                    .find(|q| q.side == pole.side)
                {
                    x = q.point;
                }
            }
        }
        let residual = |x: DVec3| {
            faces
                .iter()
                .map(|&f| signed_distance(&surfaces[f], x).abs())
                .fold(0.0, f64::max)
        };
        for _ in 0..60 {
            if residual(x) <= 1e-3 * tol::LINEAR {
                break;
            }
            let mut rows: Vec<(DVec3, f64)> = faces
                .iter()
                .map(|&f| {
                    let s = &surfaces[f];
                    (s.normal(s.project(x)), signed_distance(s, x))
                })
                .collect();
            rows.extend(seams.iter().map(|&(o, y)| (y, (x - o).dot(y))));
            let step = solve_rows(&rows);
            if !step.is_finite() {
                break;
            }
            x -= step;
        }
        if !x.is_finite() || residual(x) > 0.1 * tol::LINEAR {
            return Err(DraftError::DoesNotFit { faces });
        }
        vertices.push(x);
    }
    let mut out = solid.clone();
    for (f, s) in surfaces.iter().enumerate() {
        out.faces[f].surface = s.clone();
    }
    out.vertices = vertices;
    for e in 0..solid.edges.len() {
        let (curve, t0, t1) = draft_edge(
            solid,
            e,
            &surfaces,
            &out.vertices,
            chosen,
            &motions,
            &predict,
        )?;
        let edge = &mut out.edges[e];
        edge.curve = curve;
        edge.t0 = t0;
        edge.t1 = t1;
    }
    let fail = |defects: Vec<Defect>| DraftError::DoesNotFit {
        faces: defect_faces(&out, &defects),
    };
    check_solid(&out).map_err(fail)?;
    // Only faces the draft changed can meet another face in a new way: the
    // drafted surfaces and every face with a moved edge or vertex. The other
    // pairs are as in the valid input, and checking them takes long on
    // free-form faces.
    let touched: Vec<bool> = (0..n)
        .map(|f| {
            changed[f]
                || follower[f]
                || out.faces[f].loops.iter().flatten().any(|ce| {
                    let (a, b) = (&solid.edges[ce.edge], &out.edges[ce.edge]);
                    a != b
                        || solid.vertices[a.start] != out.vertices[b.start]
                        || solid.vertices[a.end] != out.vertices[b.end]
                })
        })
        .collect();
    check_solid_deep_near(&out, &touched).map_err(fail)?;
    check_still_tangent(solid, &out, chosen, &follower)?;
    Ok(out)
}

/// Are faces `a` and `b` of `s` tangent at point `p` of their common edge?
fn tangent_at(s: &Solid, a: FaceId, b: FaceId, p: DVec3) -> bool {
    let na = s.faces[a].normal(s.faces[a].surface.project(p));
    let nb = s.faces[b].normal(s.faces[b].surface.project(p));
    na.dot(nb) > 0.0 && na.cross(nb).length() < 1e-6
}

/// A drafted face tangent to a face that is not drafted would get a sharp
/// edge there (or cut into it): refused; the selection has to be
/// propagated along tangency. A round that follows the draft stays tangent
/// to both its neighbours.
fn check_tangency(
    solid: &Solid,
    chosen: &[bool],
    follower: &[bool],
    walls: &[(FaceId, FaceId)],
) -> Result<(), DraftError> {
    // A wall stays tangent to the round it turns about, and to its pieces.
    let round = |f: FaceId| walls.iter().any(|w| w.1 == f);
    for (e, edge) in solid.edges.iter().enumerate() {
        if edge.seam {
            continue;
        }
        let faces = solid.edge_faces(e);
        let [a, b] = [faces[0], faces[faces.len() - 1]];
        if a == b || chosen[a] == chosen[b] || follower[a] || follower[b] {
            continue;
        }
        if round(a) || round(b) {
            continue;
        }
        let p = edge.eval(0.5 * (edge.t0 + edge.t1));
        if tangent_at(solid, a, b, p) {
            return Err(DraftError::TangentFaces { faces: [a, b] });
        }
    }
    Ok(())
}

/// Two drafted faces tangent before stay tangent (a slot's flat side and
/// its round end do; other pairs may not), and so does a round that
/// follows the draft with both its neighbours.
fn check_still_tangent(
    old: &Solid,
    new: &Solid,
    chosen: &[bool],
    follower: &[bool],
) -> Result<(), DraftError> {
    for (e, edge) in old.edges.iter().enumerate() {
        if edge.seam {
            continue;
        }
        let faces = old.edge_faces(e);
        let [a, b] = [faces[0], faces[faces.len() - 1]];
        if a == b || !((chosen[a] && chosen[b]) || follower[a] || follower[b]) {
            continue;
        }
        let p = edge.eval(0.5 * (edge.t0 + edge.t1));
        if !tangent_at(old, a, b, p) {
            continue;
        }
        let ne = &new.edges[e];
        for k in 1..4 {
            let q = ne.eval(ne.t0 + (ne.t1 - ne.t0) * k as f64 / 4.0);
            if !tangent_at(new, a, b, q) {
                return Err(DraftError::TangentFaces { faces: [a, b] });
            }
        }
    }
    Ok(())
}

/// A drafted cylinder or cone must not reach its apex inside the face: its
/// boundary, moved, keeps a positive radius on the new cone.
fn check_apex(
    solid: &Solid,
    motions: &[Option<Motion>],
    surfaces: &[Surface],
) -> Result<(), DraftError> {
    for (f, m) in motions.iter().enumerate() {
        let (Some(m @ Motion::Revolve { .. }), Surface::Cone(cone)) = (m, &surfaces[f]) else {
            continue;
        };
        for ce in solid.faces[f].loops.iter().flatten() {
            let e = &solid.edges[ce.edge];
            for k in 0..=8 {
                let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 8.0);
                if solid.faces[f]
                    .surface
                    .pole_at(p, 10.0 * tol::LINEAR)
                    .is_some()
                {
                    continue;
                }
                let q = m.apply(p);
                let v = cone.frame.to_local(q).z;
                if cone.radius_at(v) <= 10.0 * tol::LINEAR {
                    return Err(DraftError::DoesNotFit { faces: vec![f] });
                }
            }
        }
    }
    Ok(())
}

/// The new curve and range of edge `e`.
fn draft_edge(
    solid: &Solid,
    e: EdgeId,
    surfaces: &[Surface],
    vertices: &[DVec3],
    chosen: &[bool],
    motions: &[Option<Motion>],
    predict: &dyn Fn(DVec3, &[FaceId]) -> DVec3,
) -> Result<(Curve, f64, f64), DraftError> {
    let edge = &solid.edges[e];
    let faces = solid.edge_faces(e);
    let [fa, fb] = [faces[0], faces[faces.len() - 1]];
    let (sa, sb) = (&surfaces[fa], &surfaces[fb]);
    let (a, b) = (vertices[edge.start], vertices[edge.end]);
    let closed = edge.is_closed();
    let unsupported = |what| DraftError::Unsupported {
        faces: vec![fa, fb],
        what,
    };
    let old_dir = edge.curve.d1(edge.t0).normalize_or_zero();
    let old_span = edge.t1 - edge.t0;
    let turned = |curve: &Curve, range: [f64; 2]| -> bool {
        let new_dir = curve.d1(range[0]).normalize_or_zero();
        if new_dir.dot(old_dir) < 0.0 {
            return true;
        }
        matches!(curve, Curve::Circle(_) | Curve::Ellipse(_))
            && matches!(edge.curve, Curve::Circle(_) | Curve::Ellipse(_))
            && !closed
            && (range[1] - range[0] - old_span).abs() > 0.5 * PI
    };
    let accept = |curve: Curve, range: [f64; 2]| -> Result<(Curve, f64, f64), DraftError> {
        if turned(&curve, range) {
            return Err(DraftError::DoesNotFit {
                faces: vec![fa, fb],
            });
        }
        Ok((curve, range[0], range[1]))
    };
    // Neither face drafted: the old curve, between the new vertices.
    if !chosen[fa] && !chosen[fb] {
        if let Some(range) = range_on(&edge.curve, a, b, closed) {
            if fits(&edge.curve, range, a, b, sa, sb) {
                return accept(edge.curve.clone(), range);
            }
        }
    }
    let mut candidates: Vec<Curve> = Vec::new();
    candidates.extend(mapped(&edge.curve, a));
    // A circle of a round that follows the draft (its seam, a profile
    // circle of the tube) moves with the tube.
    if let Curve::Circle(c) = &edge.curve {
        for f in [fa, fb] {
            if let Some(m @ Motion::Meridian { .. }) = motions[f] {
                candidates.push(Curve::Circle(crate::curve::Circle {
                    center: m.apply(c.center),
                    ..*c
                }));
            }
        }
    }
    if matches!(edge.curve, Curve::Line(_)) && !closed {
        if let Some(dir) = (b - a).try_normalize() {
            candidates.push(Curve::Line(Line { origin: a, dir }));
        } else {
            return Err(DraftError::DoesNotFit {
                faces: vec![fa, fb],
            });
        }
    }
    for curve in candidates {
        if let Some(range) = range_on(&curve, a, b, closed) {
            if fits(&curve, range, a, b, sa, sb) {
                return accept(curve, range);
            }
        }
        // A line whose ends swapped: the face vanished and turned over.
        if let Curve::Line(l) = &curve {
            if !closed && (b - a).dot(l.dir) <= tol::LINEAR && (b - a).dot(old_dir) < 0.0 {
                return Err(DraftError::DoesNotFit {
                    faces: vec![fa, fb],
                });
            }
        }
    }
    if fa == fb || edge.seam {
        return Err(unsupported("the drafted seam is not a straight line"));
    }
    // The general case: intersect the new surfaces near the edge.
    let mut lo = a.min(b);
    let mut hi = a.max(b);
    for k in 0..=8 {
        let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / 8.0);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let margin = 0.5 * (hi - lo).length() + 1.0;
    let region = Aabb::new(lo - DVec3::splat(margin), hi + DVec3::splat(margin));
    let ssi = surface_surface(sa, sb, &region)
        .map_err(|_| unsupported("the drafted faces do not meet"))?;
    let predicted = predict(edge.eval(0.5 * (edge.t0 + edge.t1)), &[fa, fb]);
    let mut best: Option<(f64, Curve, [f64; 2])> = None;
    for branch in ssi.curves() {
        let curve = match &branch.geom {
            IsectGeom::Exact { curve, .. } => curve.clone(),
            IsectGeom::Marched(m) => Curve::Intersection(Arc::new((**m).clone())),
        };
        if curve.distance(a) > tol::LINEAR || curve.distance(b) > tol::LINEAR {
            continue;
        }
        let t = curve.project(a);
        let curve = if curve.d1(t).dot(old_dir) < 0.0 {
            reversed(&curve)
        } else {
            curve
        };
        let Some(range) = range_on(&curve, a, b, closed) else {
            continue;
        };
        if !fits(&curve, range, a, b, sa, sb) {
            continue;
        }
        let mid = curve.eval(0.5 * (range[0] + range[1]));
        let score = mid.distance(predicted);
        if best.as_ref().is_none_or(|(s, ..)| score < *s) {
            best = Some((score, curve, range));
        }
    }
    let (_, curve, range) =
        best.ok_or_else(|| unsupported("the drafted faces do not meet along the edge"))?;
    accept(curve, range)
}

/// `seeds` and every face joined to them across smooth (tangent) edges,
/// never entering `stop`: the tangency propagation of a face selection.
/// Sorted.
pub fn tangent_closure(solid: &Solid, seeds: &[FaceId], stop: &[FaceId]) -> Vec<FaceId> {
    closure(solid, seeds, &|g| stop.contains(&g))
}

/// The faces to draft for a selection: [`tangent_closure`] of `seeds`,
/// never entering `stop` nor a plane parallel to the neutral element (of
/// normal `neutral`). Such a plane has nothing to turn about: the round
/// that joins it to a drafted face follows the draft instead
/// (a hub cylinder, its root round, the flange top). Sorted.
pub fn tangent_closure_to_draft(
    solid: &Solid,
    seeds: &[FaceId],
    stop: &[FaceId],
    neutral: DVec3,
) -> Vec<FaceId> {
    let m = neutral.normalize_or_zero();
    closure(solid, seeds, &|g| {
        stop.contains(&g)
            || solid.faces[g]
                .plane()
                .is_some_and(|p| p.normal().normalize().cross(m).length() <= 1e-9)
    })
}

/// [`tangent_closure`] with a test for the faces it never enters.
fn closure(solid: &Solid, seeds: &[FaceId], stop: &dyn Fn(FaceId) -> bool) -> Vec<FaceId> {
    let mut out: Vec<FaceId> = seeds.to_vec();
    let mut queue = out.clone();
    while let Some(f) = queue.pop() {
        for ce in solid.faces[f].loops.iter().flatten() {
            let edge = &solid.edges[ce.edge];
            if edge.seam {
                continue;
            }
            let p = edge.eval(0.5 * (edge.t0 + edge.t1));
            for g in solid.edge_faces(ce.edge) {
                if g == f || out.contains(&g) || stop(g) {
                    continue;
                }
                if tangent_at(solid, f, g, p) {
                    out.push(g);
                    queue.push(g);
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The faces that share an edge with one of `neutral` and are not among
/// them: the faces around a neutral face (selection by neutral face).
/// Sorted.
pub fn faces_around(solid: &Solid, neutral: &[FaceId]) -> Vec<FaceId> {
    let mut out = Vec::new();
    for &f in neutral {
        for ce in solid.faces[f].loops.iter().flatten() {
            for g in solid.edge_faces(ce.edge) {
                if !neutral.contains(&g) {
                    out.push(g);
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}
