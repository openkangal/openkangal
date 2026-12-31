// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls of a flow in patches, and what these see of each other and of the openings.

use super::refused;
use crate::flow::case::FluidPlace;
use crate::flow::compute::{told, FlowRoom};
use crate::flow::conditions::Shut;
use crate::flow::skins::Skins;
use crate::flow::{Stream, PER_MM};
use crate::AnalysisError;
use glam::{DVec2, DVec3};
use kangal_flow::{Bound, Opening, Place, Triangles, Walls};
use kangal_geom::profile::triangulate;
use kangal_heat::{sight, Mirror, Sighted};
use std::collections::{BTreeMap, BTreeSet};

/// Straight pieces of a full circle, triangles at most, and patches at most: light between
/// walls is even enough for these, and what they see is found in seconds.
const SEGMENTS: usize = 48;
const TRIANGLES: usize = 5000;
const PATCHES: usize = 700;
/// Triangles along the longest side of the bodies.
const ALONG: f64 = 30.0;

type Corners = [[f64; 3]; 3];

/// Areas in m², the rest in mm.
#[derive(Default)]
pub(super) struct Views {
    /// The patch of each piece of the boundary.
    pub of: Vec<u32>,
    pub own: Vec<f64>,
    pub seen: Vec<f64>,
    pub outside: Vec<f64>,
    /// Of patches that are openings: how warm, K, and the way out.
    pub given: Vec<Option<f64>>,
    pub looks: Vec<Option<DVec3>>,
    pub missed: f64,
    /// All that throws a shadow.
    pub things: Vec<Corners>,
    /// Of all of it.
    pub size: f64,
    /// The triangles of each patch.
    planes: Vec<Vec<Corners>>,
}

/// What the triangles belong to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Of {
    Wall(u32),
    Opening(usize),
}

struct Gathered {
    triangles: Vec<Corners>,
    of: Vec<Of>,
}

fn middle(t: &Corners) -> DVec3 {
    t.iter().map(|p| DVec3::from_array(*p)).sum::<DVec3>() / 3.0
}

fn across(t: &Corners) -> DVec3 {
    let [a, b, c] = t.map(DVec3::from_array);
    (b - a).cross(c - a)
}

/// An opening as triangles seen from inside, mm.
fn covered(o: &Opening) -> Vec<Corners> {
    let (u, v) = o.outward.any_orthonormal_pair();
    // Anticlockwise about the way in.
    let (u, v) = match u.cross(v).dot(o.outward) > 0.0 {
        true => (v, u),
        false => (u, v),
    };
    let flat = |p: &DVec3| DVec2::new((*p - o.through).dot(u), (*p - o.through).dot(v));
    let rings: Vec<Vec<DVec2>> = o.rim.iter().map(|r| r.iter().map(flat).collect()).collect();
    let turned = |r: &[DVec2]| -> f64 {
        let next = |i: usize| r[(i + 1) % r.len()];
        (0..r.len()).map(|i| r[i].perp_dot(next(i))).sum()
    };
    let holds = |r: &[DVec2], p: DVec2| {
        let crossed = (0..r.len()).filter(|i| {
            let (a, b) = (r[*i] - p, r[(*i + 1) % r.len()] - p);
            (a.y > 0.0) != (b.y > 0.0) && a.x - a.y * (b.x - a.x) / (b.y - a.y) > 0.0
        });
        crossed.count() % 2 == 1
    };
    let within = |k: usize| -> Vec<usize> {
        let others = (0..rings.len()).filter(|j| *j != k);
        others.filter(|j| holds(&rings[*j], rings[k][0])).collect()
    };
    let sense = |k: usize, left: bool| {
        let mut r = rings[k].clone();
        if (turned(&r) > 0.0) != left {
            r.reverse();
        }
        r
    };
    let around: Vec<Vec<usize>> = (0..rings.len()).map(within).collect();
    let mut out = Vec::new();
    for k in (0..rings.len()).filter(|k| around[*k].len() % 2 == 0) {
        let holes: Vec<Vec<DVec2>> = (0..rings.len())
            .filter(|h| around[*h].len() == around[k].len() + 1 && around[*h].contains(&k))
            .map(|h| sense(h, false))
            .collect();
        let (points, made) = triangulate(&sense(k, true), &holes);
        let place = |p: DVec2| ((o.through + u * p.x + v * p.y) / PER_MM).to_array();
        out.extend(made.iter().map(|t| t.map(|i| place(points[i]))));
    }
    out
}

/// The plane a stream is mirrored at, looking to the side of the bodies.
fn mirrored(s: &Stream, bounds: &[Bound], at: impl Fn(&Bound) -> DVec3) -> Option<Mirror> {
    let side = s.mirror?;
    let b = bounds.iter().find(|b| b.place == Place::Side(side))?;
    Some(Mirror {
        point: (at(b) / PER_MM).to_array(),
        normal: (-b.area.normalize_or_zero()).to_array(),
    })
}

impl Views {
    /// `no_walls`: walls that are mirrors, or blow, with their temperature. `of_opening`: how
    /// warm it is behind one, K, and `around` the same for a typed temperature.
    pub fn of(
        room: &FlowRoom,
        no_walls: &BTreeMap<u32, Option<f64>>,
        of_opening: &dyn Fn(u32) -> f64,
        around: &dyn Fn(f64) -> f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Views, AnalysisError> {
        let mesh = &room.region.mesh;
        let (low, high) = room.walls.bounds();
        let size = (high - low).length() / PER_MM;
        let drawn = Skins::new(&room.case.bodies, SEGMENTS, size / ALONG, TRIANGLES);
        let skins = drawn.map_err(told)?;
        let is_fluid = room.case.place == FluidPlace::Body;
        let closed: &[Shut] = &room.closed.openings;

        let wet: BTreeSet<u32> = (mesh.bounds.iter())
            .filter_map(|b| match b.place {
                Place::Wall(w) => Some(w),
                _ => None,
            })
            .collect();
        let mut mirrors = Vec::new();
        if let FluidPlace::Around(s) = &room.case.place {
            mirrors.extend(mirrored(s, &mesh.bounds, |b| mesh.bound_centre(b)));
        }
        let mut all = Gathered {
            triangles: Vec::new(),
            of: Vec::new(),
        };
        let mut things = Vec::new();
        for (t, corners) in skins.triangles.iter().enumerate() {
            let (body, face) = (skins.body[t] as usize, skins.faces[t] as usize);
            let mut corners = corners.map(|n| skins.nodes[n as usize].to_array());
            if is_fluid {
                corners.swap(1, 2);
                if closed.iter().any(|o| o.face == face) {
                    continue;
                }
            }
            let Some(wall) = room.rows.wall(body, face) else {
                continue;
            };
            if matches!(no_walls.get(&wall), Some(None)) {
                put_mirror(&mut mirrors, &corners)?;
                continue;
            }
            things.push(corners);
            if wet.contains(&wall) {
                all.triangles.push(corners);
                all.of.push(Of::Wall(wall));
            }
        }
        for (k, o) in closed.iter().enumerate() {
            let cover = covered(&o.plane);
            all.of.extend(cover.iter().map(|_| Of::Opening(k)));
            all.triangles.extend(cover);
        }
        let before = |t: &Corners| {
            mirrors.iter().all(|m| {
                let normal = DVec3::from_array(m.normal);
                (middle(t) - DVec3::from_array(m.point)).dot(normal) > -1e-6 * size
            })
        };
        if !all.triangles.iter().all(before) {
            return Err(refused(
                "walls lie behind the plane the flow is mirrored at, and light goes there: a wall \
                 that slips has to be flat and all of the room on one side of it",
            ));
        }
        let mut faces = Vec::with_capacity(all.of.len());
        let mut numbers: BTreeMap<Of, usize> = BTreeMap::new();
        for of in &all.of {
            let next = numbers.len();
            faces.push(*numbers.entry(*of).or_insert(next));
        }

        // The triangle nearest to each piece of the cells.
        let mut of_walls: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (t, of) in all.of.iter().enumerate() {
            if let Of::Wall(w) = of {
                of_walls.entry(*w).or_default().push(t as u32);
            }
        }
        let trees: BTreeMap<u32, Triangles> = (of_walls.iter())
            .filter_map(|(w, own)| Some((*w, tree(&all.triangles, own)?)))
            .collect();
        let nearest: Vec<Option<usize>> = (mesh.bounds.iter())
            .map(|b| match b.place {
                Place::Wall(w) => {
                    let at = mesh.bound_centre(b) / PER_MM;
                    trees.get(&w).map(|t| t.nearest(at).face as usize)
                }
                _ => None,
            })
            .collect();
        let areas = |patch: &[u32], n: usize| {
            let mut own = vec![0.0; n];
            for (b, t) in mesh.bounds.iter().zip(&nearest) {
                if let Some(t) = t {
                    own[patch[*t] as usize] += b.area.length();
                }
            }
            for ((t, of), p) in all.triangles.iter().zip(&all.of).zip(patch) {
                if matches!(of, Of::Opening(_)) {
                    own[*p as usize] += 0.5 * across(t).length() * PER_MM * PER_MM;
                }
            }
            own
        };
        let sighted = Sighted {
            triangles: &all.triangles,
            faces: &faces,
            things: things.clone(),
            mirrors: &mirrors,
            most: PATCHES,
            closed: !matches!(room.case.place, FluidPlace::Around(_)),
        };
        let found = sight(sighted, areas, stopped).ok_or(AnalysisError::Stopped)?;
        let n = found.own.len();
        let mut out = Views {
            of: (nearest.iter())
                .map(|t| t.map_or(u32::MAX, |t| found.patch[t]))
                .collect(),
            given: vec![None; n],
            looks: vec![None; n],
            planes: vec![Vec::new(); n],
            own: found.own,
            seen: found.seen,
            outside: found.outside,
            missed: found.missed,
            things,
            size,
        };
        for (t, p) in found.patch.iter().enumerate() {
            let p = *p as usize;
            if p >= n {
                continue;
            }
            out.planes[p].push(all.triangles[t]);
            match all.of[t] {
                Of::Opening(k) => {
                    out.given[p] = Some(of_opening(closed[k].plane.id));
                    out.looks[p] = Some(closed[k].plane.outward);
                }
                Of::Wall(w) => {
                    if let Some(Some(warm)) = no_walls.get(&w) {
                        out.given[p] = Some(around(*warm));
                    }
                }
            }
        }
        // What blows has a temperature of its own, whatever its pieces are.
        for of in &mut out.of {
            if (out.given.get(*of as usize)).is_some_and(Option::is_some) {
                *of = u32::MAX;
            }
        }
        Ok(out)
    }

    /// The place on the skin of patch `p` that lies nearest to `at` along `normal`: cells cut
    /// a bent wall a little before or behind its triangles.
    pub fn on_skin(&self, p: u32, at: DVec3, normal: DVec3) -> DVec3 {
        let own = self.planes.get(p as usize).into_iter().flatten();
        let off = own.filter_map(|t| {
            let up = across(t).normalize_or_zero();
            let steep = up.dot(normal);
            // Those that look another way are not beside it.
            (steep > 0.5).then(|| (middle(t), up, steep))
        });
        let near = off.min_by(|a, b| {
            let far = |m: &DVec3| m.distance_squared(at);
            far(&a.0).total_cmp(&far(&b.0))
        });
        let down = near.map_or(0.0, |(m, up, steep)| (m - at).dot(up) / steep);
        // A little before it, so that its own triangles throw no shadow.
        at + normal * (down + 1e-4 * self.size)
    }
}

/// The triangles `own` as walls whose faces are their numbers.
fn tree(all: &[Corners], own: &[u32]) -> Option<Triangles> {
    let points: Vec<DVec3> = (own.iter())
        .flat_map(|t| all[*t as usize].map(DVec3::from_array))
        .collect();
    let made: Vec<[u32; 3]> = (0..own.len() as u32)
        .map(|t| [3 * t, 3 * t + 1, 3 * t + 2])
        .collect();
    Triangles::new(&points, &made, own, false).ok()
}

/// The plane of a wall that slips, where it is not known yet.
fn put_mirror(mirrors: &mut Vec<Mirror>, t: &Corners) -> Result<(), AnalysisError> {
    const MOST: usize = 6;
    let normal = across(t).normalize_or_zero();
    if normal == DVec3::ZERO {
        return Ok(());
    }
    let at = middle(t);
    let same = |m: &Mirror| {
        let own = DVec3::from_array(m.normal);
        let off = (at - DVec3::from_array(m.point)).dot(own);
        own.dot(normal) > 1.0 - 1e-6 && off.abs() < 1e-6 * (1.0 + at.length())
    };
    if mirrors.iter().any(same) {
        return Ok(());
    }
    if mirrors.len() == MOST {
        return Err(refused(
            "a wall that slips throws light back as a mirror does, so it has to be flat",
        ));
    }
    mirrors.push(Mirror {
        point: at.to_array(),
        normal: normal.to_array(),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square ring with a square inside its hole, seen from inside.
    #[test]
    fn an_opening_is_covered_but_for_its_holes() {
        let square = |half: f64| {
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
            corners
                .map(|(x, y)| DVec3::new(x * half, y * half, 0.0))
                .to_vec()
        };
        let o = Opening {
            id: 0,
            through: DVec3::ZERO,
            outward: DVec3::Z,
            rim: vec![square(0.002), square(0.003), square(0.001)],
        };
        let made = covered(&o);
        let area: DVec3 = made.iter().map(|t| 0.5 * across(t)).sum();
        // mm²: 36 less 16 and 4 more, looking into the room.
        assert!((area + DVec3::Z * 24.0).length() < 1e-6, "{area}");
    }
}
