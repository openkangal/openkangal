// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin of a cage (docs/design/cage.md §2): refined until every odd corner
//! stands alone, even faces taken together as exact B-splines, rings of ever
//! smaller patches round the odd corners, and flat parts between sharp lines
//! left whole.

use crate::cage::{key, Cage, CageError, ENDLESS, MOST_FACES};
use crate::mesh::{Mesh, Names, Quad};
use crate::net::{Unit, View};
use crate::sew::{Flat, Patch, Sewing};
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Plane;
use std::collections::{HashMap, HashSet};

/// Rings round an odd corner at the most.
pub const MOST_ROUNDS: usize = 4;
/// Refinements of the whole cage at the most.
const MOST_STEPS: usize = 6;
/// Points this near a plane, as a part of the size of their face, are in it.
const FLAT: f64 = 1e-9;

/// The skin of a cage.
#[derive(Clone, Debug)]
pub struct Skin {
    /// Closed when the cage is.
    pub sheet: Solid,
    /// For each face the face of the cage it is of and its number there.
    pub owners: Vec<[u32; 2]>,
    /// The largest angle between two patches that should run on smoothly,
    /// radians.
    pub angle: f64,
    /// Where the odd corners lie: the bend is not even there.
    pub odd: Vec<DVec3>,
}

/// The skin of `cage` with `rounds` rings of patches round each odd corner.
pub fn skin(cage: &Cage, rounds: usize) -> Result<Skin, CageError> {
    cage.check()?;
    if rounds > MOST_ROUNDS {
        return Err(CageError::BadValue);
    }
    let flat = flat_parts(cage);
    let is_flat = |owner: u32| flat[owner as usize].is_some();
    let mut names = Names::default();
    let mut mesh = Mesh::of(cage, &mut names);
    let mut steps = 0;
    while !stands_alone(&mesh, &is_flat) {
        if steps == MOST_STEPS || mesh.faces.len() > MOST_FACES {
            return Err(CageError::TooFine);
        }
        mesh = mesh.refined(&mut names);
        steps += 1;
    }
    let mut sewing = Sewing::default();
    lay_flat(&mesh, &flat, &mut sewing);
    let quads = mesh.faces.iter().all(|f| f.at.len() == 4);
    let mut odd = Vec::new();
    if quads {
        let view = View::new(&mesh);
        let all: Vec<bool> = (0..mesh.faces.len())
            .map(|k| !is_flat(mesh.faces[k].owner))
            .collect();
        let even: Vec<bool> = (0..all.len()).map(|k| all[k] && view.is_even(k)).collect();
        lay_even(&view, &even, &mut sewing)?;
        // The faces round each odd corner.
        let mut at: Vec<(usize, Vec<usize>)> = Vec::new();
        let mut place: HashMap<usize, usize> = HashMap::new();
        for k in (0..all.len()).filter(|k| all[*k] && !even[*k]) {
            let c = (0..4).find(|c| !view.corner(k, *c).is_even()).unwrap_or(0);
            let p = mesh.faces[k].at[c];
            let slot = *place.entry(p).or_insert_with(|| {
                at.push((p, Vec::new()));
                at.len() - 1
            });
            at[slot].1.push(k);
        }
        let mut faces_at = vec![Vec::new(); mesh.points.len()];
        for (k, f) in mesh.faces.iter().enumerate() {
            f.at.iter().for_each(|q| faces_at[*q].push(k));
        }
        for (p, faces) in at {
            odd.push(mesh.limit(&view.around, p));
            round_corner(
                &view,
                &faces_at,
                (p, &faces),
                rounds,
                &mut names,
                &mut sewing,
            )?;
        }
    }
    let made = sewing.sewn(&names)?;
    Ok(Skin {
        sheet: made.sheet,
        owners: made.owners,
        angle: made.angle,
        odd,
    })
}

/// Four corners everywhere, at the most one of them odd, and nothing half
/// sharp.
fn stands_alone(mesh: &Mesh, is_flat: &impl Fn(u32) -> bool) -> bool {
    if mesh.sharp.values().any(|s| *s < ENDLESS) {
        return false;
    }
    let mut round = (0..mesh.faces.len()).filter(|k| !is_flat(mesh.faces[*k].owner));
    if mesh.faces.iter().any(|f| f.at.len() != 4) {
        // Flat faces with other corners may stay as they are only when there
        // is nothing else and all their lines are straight.
        return round.next().is_none() && mesh.is_all_corners();
    }
    let view = View::new(mesh);
    round.all(|k| (0..4).filter(|c| !view.corner(k, *c).is_even()).count() <= 1)
}

/// The plane of every face of the cage that belongs to a flat part closed in by
/// sharp lines and borders, with the number of that part.
fn flat_parts(cage: &Cage) -> Vec<Option<(usize, Plane)>> {
    let mut out: Vec<Option<(usize, Plane)>> = vec![None; cage.faces.len()];
    let ways: HashMap<(u32, u32), usize> = (cage.faces.iter().enumerate())
        .flat_map(|(k, f)| crate::cage::sides(f).map(move |s| (s, k)))
        .collect();
    let sharp: HashSet<[u32; 2]> = (cage.creases.iter())
        .filter(|c| c.sharp >= ENDLESS)
        .map(|c| key(c.edge[0], c.edge[1]))
        .collect();
    let mut seen = vec![false; cage.faces.len()];
    for first in 0..cage.faces.len() {
        if seen[first] {
            continue;
        }
        seen[first] = true;
        let mut part = vec![first];
        let mut at = 0;
        while at < part.len() {
            for (a, b) in crate::cage::sides(&cage.faces[part[at]]) {
                if let Some(&next) = ways.get(&(b, a)) {
                    if !sharp.contains(&key(a, b)) && !seen[next] {
                        seen[next] = true;
                        part.push(next);
                    }
                }
            }
            at += 1;
        }
        if let Some(plane) = plane_of(cage, &part) {
            for k in part {
                out[k] = Some((first, plane));
            }
        }
    }
    out
}

/// The plane all points of the faces lie in, its normal that of every face.
fn plane_of(cage: &Cage, part: &[usize]) -> Option<Plane> {
    let area: DVec3 = part.iter().map(|k| cage.area(*k)).sum();
    let normal = area.try_normalize()?;
    let points = (part.iter().flat_map(|k| &cage.faces[*k])).map(|p| cage.points[*p as usize]);
    let points: Vec<DVec3> = points.collect();
    let origin = points[0];
    let size = points
        .iter()
        .map(|p| p.distance(origin))
        .fold(0.0, f64::max);
    let is_in = |p: &DVec3| (*p - origin).dot(normal).abs() <= FLAT * size;
    if !points.iter().all(is_in) || part.iter().any(|k| cage.area(*k).dot(normal) <= 0.0) {
        return None;
    }
    let x = normal.any_orthonormal_vector();
    Some(Plane {
        origin,
        x,
        y: normal.cross(x),
    })
}

/// The flat parts, each one face within its lines.
fn lay_flat(mesh: &Mesh, flat: &[Option<(usize, Plane)>], sewing: &mut Sewing) {
    let ways = mesh.ways();
    let is_quads = mesh.faces.iter().all(|f| f.at.len() == 4);
    let around = if is_quads {
        mesh.around(&ways)
    } else {
        Vec::new()
    };
    let part_of = |k: usize| flat[mesh.faces[k].owner as usize].map(|p| p.0);
    let mut parts: Vec<(usize, Plane)> = flat.iter().copied().flatten().collect();
    parts.sort_by_key(|p| p.0);
    parts.dedup_by_key(|p| p.0);
    for (part, plane) in parts {
        // Its border as it runs: from each point to the next.
        let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut first = Vec::new();
        for (k, f) in mesh.faces.iter().enumerate() {
            if part_of(k) != Some(part) {
                continue;
            }
            for (a, b) in crate::cage::sides(&f.at) {
                let beyond = ways.get(&(b, a)).and_then(|g| part_of(*g));
                if beyond != Some(part) {
                    next.entry(a).or_default().push(b);
                    first.push(a);
                }
            }
        }
        let mut loops = Vec::new();
        for start in first {
            let mut run = Vec::new();
            let mut at = start;
            while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
                run.push((at, to));
                at = to;
                if at == start {
                    break;
                }
            }
            if run.is_empty() {
                continue;
            }
            let units = run.iter().map(|&(a, b)| {
                let [p, q] = [mesh.points[a], mesh.points[b]];
                let line = if is_quads {
                    crate::net::line(mesh, &around, a, b)
                } else {
                    // Such a mesh has straight lines only ([`stands_alone`]).
                    [p, p.lerp(q, 1.0 / 3.0), p.lerp(q, 2.0 / 3.0), q]
                };
                (mesh.ids[a], mesh.ids[b], line)
            });
            loops.push(units.collect());
        }
        sewing.add_flat(Flat {
            plane,
            loops,
            owner: part as u32,
        });
    }
}

/// Rectangles of the faces of `even`, each within its face of the cage.
fn lay_even(view: &View, even: &[bool], sewing: &mut Sewing) -> Result<(), CageError> {
    let mut left = even.to_vec();
    for k in 0..left.len() {
        if !left[k] {
            continue;
        }
        let owner = view.mesh.faces[k].owner;
        let block = view.grown(k, &|f| left[f] && view.mesh.faces[f].owner == owner);
        for (f, _) in block.cells.iter().flatten() {
            left[*f] = false;
        }
        let surface = view.even_surface(&block).map_err(bad)?;
        lay(view, view.units(&block), surface, owner, sewing);
    }
    Ok(())
}

fn bad(e: kangal_geom::bspline::SurfaceError) -> CageError {
    CageError::Sheet(e.to_string())
}

fn lay(
    view: &View,
    sides: [Vec<Unit>; 4],
    surface: kangal_geom::bspline::BsplineSurface,
    owner: u32,
    sewing: &mut Sewing,
) {
    for unit in sides.iter().flatten() {
        let k = view.by_id[&unit.from];
        sewing.place(unit.from, view.mesh.limit(&view.around, k));
    }
    sewing.add_patch(Patch {
        surface,
        sides,
        owner,
    });
}

/// Patches round the odd corner `p`: each round takes three even ones out of
/// every face there, the last leaves one that is near.
fn round_corner(
    view: &View,
    faces_at: &[Vec<usize>],
    (p, odd): (usize, &[usize]),
    rounds: usize,
    names: &mut Names,
    sewing: &mut Sewing,
) -> Result<(), CageError> {
    let mesh = view.mesh;
    let ring = &faces_at[p];
    let near = ring.iter().flat_map(|k| &mesh.faces[*k].at);
    let mut second: Vec<usize> = (near.flat_map(|q| &faces_at[*q]).copied())
        .filter(|k| !ring.contains(k))
        .collect();
    second.sort_unstable();
    second.dedup();
    // The ring first, so the faces of the next one are found by number.
    let kept: Vec<usize> = ring.iter().chain(&second).copied().collect();
    let mut is_odd: Vec<bool> = ring.iter().map(|k| odd.contains(k)).collect();
    let mut count = ring.len();
    let mut own = part(mesh, &view.ways, &kept);
    let mut p = own.1[&p];
    for _ in 0..rounds {
        let fine = own.0.refined(names);
        // Face `k` became `4 k` to `4 k + 3`, by its corners.
        let at_p = |k: usize| own.0.faces[k].at.iter().position(|q| *q == p).unwrap_or(0);
        let inner: Vec<usize> = (0..count).map(|k| 4 * k + at_p(k)).collect();
        let mut even = vec![false; fine.faces.len()];
        for k in (0..count).filter(|k| is_odd[*k]) {
            for c in 0..4 {
                even[4 * k + c] = 4 * k + c != inner[k];
            }
        }
        lay_even(&View::new(&fine), &even, sewing)?;
        let ways = fine.ways();
        let rest = (0..4 * count).filter(|k| !inner.contains(k));
        let kept: Vec<usize> = inner.iter().copied().chain(rest).collect();
        let next = part(&fine, &ways, &kept);
        p = next.1[&p];
        own = next;
        count = inner.len();
        is_odd.truncate(count);
    }
    let view = View::new(&own.0);
    for k in (0..count).filter(|k| is_odd[*k]) {
        let surface = view.odd_surface(k).map_err(bad)?;
        let block = crate::net::Block {
            cells: vec![vec![(k, 0)]],
        };
        lay(
            &view,
            view.units(&block),
            surface,
            own.0.faces[k].owner,
            sewing,
        );
    }
    Ok(())
}

/// The faces `kept` of a mesh as one of their own, and the new numbers of its
/// points.
fn part(mesh: &Mesh, ways: &crate::mesh::Ways, kept: &[usize]) -> (Mesh, HashMap<usize, usize>) {
    let mut to: HashMap<usize, usize> = HashMap::new();
    let mut out = Mesh::default();
    for k in kept {
        let f = &mesh.faces[*k];
        let at = f.at.iter().map(|q| {
            *to.entry(*q).or_insert_with(|| {
                out.points.push(mesh.points[*q]);
                out.ids.push(mesh.ids[*q]);
                out.fixed.push(mesh.fixed[*q]);
                out.points.len() - 1
            })
        });
        let at = at.collect();
        out.faces.push(Quad { at, owner: f.owner });
        for (a, b) in crate::cage::sides(&f.at) {
            let s = mesh.sharpness(ways, a, b);
            if s > 0.0 {
                out.sharp.insert(key(to[&a], to[&b]), s.min(ENDLESS));
            }
        }
    }
    (out, to)
}
