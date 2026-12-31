// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pressure that a formula or a table gives for each place
//! (docs/design/values-by-place.md): asked for at the integration points of the
//! faces, with its sums, and mended when the sums are known.

use super::check::refuse;
use super::loose::by_body;
use super::BodyFace;
use crate::compute::{condition_error, solve_error};
use crate::supports::sides;
use crate::{AnalysisError, Meshed};
use glam::DVec3;
use kangal_fe::conditions::{face_points, traction, LoadVector, Side};
use kangal_field::scattered::own_directions;
use kangal_field::Mesh;
use std::cell::RefCell;
use std::fmt;
use std::sync::Arc;

/// Mending may change no pressure by a larger part of it.
const MOST_MENDED: f64 = 0.1;
/// Directions the faces answer less in than this part of the largest are left
/// as they are: a flat face knows no force along it.
const DEAF: f64 = 1e-10;
/// Part of a sum that counts as missing.
const MISSING: f64 = 1e-6;
/// The sum may change by so much with more places before the mesh is called
/// coarse.
const COARSE: f64 = 0.01;

type Of = dyn Fn(DVec3) -> Result<f64, String> + Send + Sync;

/// A number for each place of the undeformed part, mm; or in words why there is
/// none.
#[derive(Clone)]
pub struct PlaceValue(Arc<Of>);

impl PlaceValue {
    pub fn new(of: impl Fn(DVec3) -> Result<f64, String> + Send + Sync + 'static) -> PlaceValue {
        PlaceValue(Arc::new(of))
    }

    pub fn at(&self, p: DVec3) -> Result<f64, AnalysisError> {
        let bad = |why| {
            AnalysisError::Condition(format!("{why}, at {:.4} {:.4} {:.4} mm", p.x, p.y, p.z))
        };
        match (self.0)(p) {
            Ok(v) if v.is_finite() => Ok(v),
            Ok(_) => Err(bad("the value is not a number".into())),
            Err(why) => Err(bad(why)),
        }
    }
}

impl fmt::Debug for PlaceValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PlaceValue")
    }
}

/// The same when it is the same one.
impl PartialEq for PlaceValue {
    fn eq(&self, other: &PlaceValue) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// A force, N, and its moment about a point, N·mm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sums {
    pub force: DVec3,
    pub about: DVec3,
    pub moment: DVec3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spread {
    pub name: String,
    pub faces: Vec<BodyFace>,
    /// MPa, positive into the material.
    pub pressure: PlaceValue,
    pub factor: f64,
    /// What it has to come to for a factor of 1: the pressures are changed as
    /// little as that needs.
    pub sums: Option<Sums>,
}

/// What a pressure comes to on a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Told {
    /// About the origin, or the point the sums are given for.
    pub sums: Sums,
    /// The largest part a pressure was changed by to reach the sums.
    pub mended: f64,
    /// Some of the sums asked for cannot be reached by these faces.
    pub missing: bool,
    /// The sum changes by more than 1 % when it is asked for at more places.
    pub coarse: bool,
}

/// How every pressure changes: by the part `g . by`, `g` made of its place
/// and normal.
#[derive(Clone, Copy, Debug, Default)]
struct Mending {
    about: DVec3,
    size: f64,
    by: [f64; 6],
}

impl Mending {
    fn g(&self, p: DVec3, normal: DVec3) -> [f64; 6] {
        let turned = (p - self.about).cross(normal) / self.size;
        let [a, b, c] = (-normal).to_array();
        let [d, e, f] = (-turned).to_array();
        [a, b, c, d, e, f]
    }

    fn part(&self, p: DVec3, normal: DVec3) -> f64 {
        if self.size == 0.0 {
            return 0.0;
        }
        self.g(p, normal)
            .iter()
            .zip(self.by)
            .map(|(g, l)| g * l)
            .sum()
    }
}

/// A place of a loaded face with the area it stands for.
struct Asked {
    at: DVec3,
    normal: DVec3,
    area: f64,
    pressure: f64,
}

fn sums_of(all: &[Asked], about: DVec3, mending: &Mending) -> Sums {
    let mut out = Sums {
        about,
        ..Sums::default()
    };
    for a in all {
        let pressure = a.pressure + a.pressure.abs() * mending.part(a.at, a.normal);
        let force = -pressure * a.area * a.normal;
        out.force += force;
        out.moment += (a.at - about).cross(force);
    }
    out
}

/// The least change of the pressures that brings them to `wanted`, and
/// whether something of it stays missing.
fn mend(all: &[Asked], wanted: &Sums) -> (Mending, bool) {
    let about = wanted.about;
    let size = all
        .iter()
        .map(|a| a.at.distance(about))
        .fold(0.0, kangal_field::larger);
    let mut out = Mending {
        about,
        size: size.max(f64::MIN_POSITIVE),
        by: [0.0; 6],
    };
    let mut b = [[0.0; 6]; 6];
    for a in all {
        let g = out.g(a.at, a.normal);
        let weight = a.pressure.abs() * a.area;
        for (row, x) in b.iter_mut().zip(g) {
            row.iter_mut()
                .zip(g)
                .for_each(|(v, y)| *v += weight * x * y);
        }
    }
    let now = sums_of(all, about, &Mending::default());
    let force = wanted.force - now.force;
    let moment = (wanted.moment - now.moment) / out.size;
    let miss = [force.x, force.y, force.z, moment.x, moment.y, moment.z];
    let own = own_directions(b);
    let mut left = 0.0f64;
    for (value, along) in own {
        let part: f64 = along.iter().zip(miss).map(|(a, m)| a * m).sum();
        if value <= DEAF * own[0].0 || value <= 0.0 {
            left = kangal_field::larger(left, part.abs());
            continue;
        }
        out.by
            .iter_mut()
            .zip(along)
            .for_each(|(l, a)| *l += part / value * a);
    }
    let whole = wanted.force.length().max(wanted.moment.length() / out.size);
    (out, left > MISSING * whole)
}

impl Spread {
    /// `part` times it.
    #[must_use]
    pub fn times(&self, part: f64) -> Spread {
        Spread {
            factor: self.factor * part,
            ..self.clone()
        }
    }

    fn named(&self, why: AnalysisError) -> AnalysisError {
        match why {
            AnalysisError::Condition(why) => refuse(format!("{}: {why}", self.name)),
            why => why,
        }
    }

    pub(super) fn check(&self, bodies: usize) -> Result<(), AnalysisError> {
        let sound = |s: &Sums| s.force.is_finite() && s.about.is_finite() && s.moment.is_finite();
        let known = self.faces.iter().all(|f| f.body < bodies);
        match known && !self.faces.is_empty() && self.factor.is_finite() {
            true if self.sums.as_ref().is_none_or(sound) => Ok(()),
            _ => Err(refuse(format!("{} cannot be computed with", self.name))),
        }
    }

    /// The sides of the elements it stands on, for each body it is on.
    fn on(&self, meshes: &[Mesh]) -> Result<Vec<(usize, Vec<Side>)>, AnalysisError> {
        let of = |(body, faces): (usize, Vec<usize>)| {
            let mut own = Vec::new();
            for face in faces {
                own.extend_from_slice(sides(&meshes[body], face).map_err(solve_error)?);
            }
            Ok((body, own))
        };
        by_body(&self.faces).into_iter().map(of).collect()
    }

    /// Every place it is asked for at.
    fn asked(
        &self,
        meshes: &[Mesh],
        on: &[(usize, Vec<Side>)],
    ) -> Result<Vec<Asked>, AnalysisError> {
        let mut out = Vec::new();
        for (body, sides) in on {
            let points = face_points(&meshes[*body], sides).map_err(condition_error)?;
            for (p, area) in points {
                let at = DVec3::from(p.position);
                out.push(Asked {
                    at,
                    normal: p.normal.into(),
                    area,
                    pressure: self.pressure.at(at).map_err(|e| self.named(e))?,
                });
            }
        }
        Ok(out)
    }

    /// How it is mended, the largest change, and whether something stays
    /// missing.
    fn mending(&self, all: &[Asked]) -> Result<(Mending, f64, bool), AnalysisError> {
        let Some(wanted) = &self.sums else {
            return Ok((Mending::default(), 0.0, false));
        };
        if all.iter().all(|a| a.pressure == 0.0) {
            return Err(refuse(format!(
                "{} presses nowhere, so it cannot come to the force asked for",
                self.name
            )));
        }
        let (own, missing) = mend(all, wanted);
        let pressed = all.iter().filter(|a| a.pressure != 0.0);
        let most = pressed.map(|a| own.part(a.at, a.normal).abs());
        let most = most.fold(0.0, kangal_field::larger);
        if most > MOST_MENDED {
            return Err(refuse(format!(
                "{}: some pressures would have to change by {:.0} % to come to the force and moment \
                 asked for: the values do not belong to these faces, or their unit or directions \
                 are others",
                self.name,
                100.0 * most
            )));
        }
        Ok((own, most, missing))
    }

    /// Its forces on the nodes of each mesh.
    pub(super) fn forces(&self, meshes: &[Mesh]) -> Result<Vec<LoadVector>, AnalysisError> {
        let on = self.on(meshes)?;
        let own = match self.sums {
            Some(_) => self.mending(&self.asked(meshes, &on)?)?.0,
            None => Mending::default(),
        };
        let mut out: Vec<LoadVector> = meshes.iter().map(LoadVector::zero).collect();
        for (body, sides) in &on {
            let why = RefCell::new(None);
            let made = traction(&meshes[*body], sides, |p| {
                let (at, normal) = (DVec3::from(p.position), DVec3::from(p.normal));
                match self.pressure.at(at) {
                    Ok(v) => {
                        let v = v + v.abs() * own.part(at, normal);
                        (-self.factor * v * normal).to_array()
                    }
                    Err(e) => {
                        why.borrow_mut().get_or_insert(e);
                        [0.0; 3]
                    }
                }
            });
            if let Some(e) = why.into_inner() {
                return Err(self.named(e));
            }
            out[*body] = made.map_err(condition_error)?;
        }
        Ok(out)
    }

    /// The mean pressure on every side of an element, for each mesh: for one
    /// that turns with the faces.
    pub(super) fn on_sides(&self, meshes: &[Mesh]) -> Result<Vec<Vec<(Side, f64)>>, AnalysisError> {
        let on = self.on(meshes)?;
        let own = match self.sums {
            Some(_) => self.mending(&self.asked(meshes, &on)?)?.0,
            None => Mending::default(),
        };
        let mut out = vec![Vec::new(); meshes.len()];
        for (body, sides) in on {
            for side in sides {
                // Times the area, and the area.
                let (mut push, mut area) = (0.0, 0.0);
                for flat in triangles(&meshes[body], side) {
                    let (normal, size) = facing(flat);
                    for p in inner(flat) {
                        let v = self.pressure.at(p).map_err(|e| self.named(e))?;
                        push += (v + v.abs() * own.part(p, normal)) * size / 3.0;
                    }
                    area += size;
                }
                if area > 0.0 {
                    out[body].push((side, self.factor * push / area));
                }
            }
        }
        Ok(out)
    }

    /// What it comes to on `meshes`.
    pub fn told_on(&self, on: &[&Meshed]) -> Result<Told, AnalysisError> {
        let meshes: Vec<&Mesh> = on.iter().map(|m| &*m.mesh).collect();
        self.told(&meshes)
    }

    /// The same on plain meshes.
    pub fn told(&self, meshes: &[&Mesh]) -> Result<Told, AnalysisError> {
        let meshes: Vec<Mesh> = meshes.iter().map(|m| (*m).clone()).collect();
        let on = self.on(&meshes)?;
        let all = self.asked(&meshes, &on)?;
        let (own, mended, missing) = self.mending(&all)?;
        let about = self.sums.map_or(DVec3::ZERO, |s| s.about);
        let mut sums = sums_of(&all, about, &own);
        (sums.force, sums.moment) = (self.factor * sums.force, self.factor * sums.moment);
        Ok(Told {
            sums,
            mended,
            missing,
            coarse: self.is_coarse(&meshes, &on)?,
        })
    }

    /// Does the sum change with more places? Asked on the flat triangles of the
    /// corners, each whole and in four.
    fn is_coarse(&self, meshes: &[Mesh], on: &[(usize, Vec<Side>)]) -> Result<bool, AnalysisError> {
        let push = |t: [DVec3; 3]| -> Result<(f64, f64), AnalysisError> {
            let area = facing(t).1;
            let (mut sum, mut size) = (0.0, 0.0);
            for p in inner(t) {
                let v = self.pressure.at(p).map_err(|e| self.named(e))?;
                sum += v * area / 3.0;
                size += v.abs() * area / 3.0;
            }
            Ok((sum, size))
        };
        let (mut off, mut whole) = (0.0, 0.0);
        for (body, sides) in on {
            let mesh = &meshes[*body];
            for [a, b, c] in sides.iter().flat_map(|s| triangles(mesh, *s)) {
                let [ab, bc, ca] = [(a + b) / 2.0, (b + c) / 2.0, (c + a) / 2.0];
                let once = push([a, b, c])?.0;
                let mut four = 0.0;
                for t in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
                    let (sum, size) = push(t)?;
                    four += sum;
                    whole += size;
                }
                off += (four - once).abs();
            }
        }
        Ok(off > COARSE * whole)
    }
}

/// The flat triangles between the corners of a side.
pub(super) fn triangles(mesh: &Mesh, side: Side) -> Vec<[DVec3; 3]> {
    let own = mesh.corner_triangles(side.0 as usize, side.1 as usize);
    let at = |n: u32| DVec3::from(mesh.nodes[n as usize]);
    own.into_iter().map(|t| t.map(at)).collect()
}

/// Its normal, of length one, and its area.
pub(super) fn facing([a, b, c]: [DVec3; 3]) -> (DVec3, f64) {
    let across = (b - a).cross(c - a);
    (across.normalize_or_zero(), 0.5 * across.length())
}

/// Three places in a triangle whose mean is right for values up to squares.
pub(super) fn inner([a, b, c]: [DVec3; 3]) -> [DVec3; 3] {
    [a, b, c].map(|x| (3.0 * x + a + b + c) / 6.0)
}

#[cfg(test)]
#[path = "spread_tests.rs"]
mod tests;
