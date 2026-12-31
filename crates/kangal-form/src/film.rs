// SPDX-License-Identifier: AGPL-3.0-or-later
//! Soap films and tensile membranes.
//!
//! The tension is given in the shape that is looked for. In each round the
//! present shape is taken as the unstrained one, the points in balance under
//! the tension are found by one linear system, and they are the next present
//! shape; when nothing moves the tension acts in the final shape itself.
//! For the same tension in all directions this is the search for discrete
//! minimal surfaces of Pinkall and Polthier (1993), in general the updated
//! reference strategy of Bletzinger and Ramm (1999).
//!
//! Only moves across the surface change its shape. Points that also follow
//! the pulls along it slide on without end and spoil the net, so these moves
//! come from a second system instead: springs that keep the spacing of the
//! first net.

use crate::equilibrium::{Couplings, Equilibrium, Ways};
use crate::forces::{outer, Forces};
use crate::net::{Found, Net, NetError};
use glam::{DMat3, DVec3};

/// The tension of a membrane, force per length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tension {
    /// The same in all directions: a soap film.
    Even(f64),
    /// `warp` along the direction (laid onto the surface) and `weft` across
    /// it.
    Woven {
        direction: DVec3,
        warp: f64,
        weft: f64,
    },
}

/// A cable in the net, usually along a free edge, with the force in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Cable {
    /// Points of the net that follow each other. Its ends must be held.
    pub points: Vec<u32>,
    pub force: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Film {
    pub tension: Tension,
    /// On the side the normals leave, force per area.
    pub pressure: f64,
    pub cables: Vec<Cable>,
    pub rounds: usize,
    /// Settled when no point moves by more than this part of the net's size.
    pub settled: f64,
}

impl Film {
    pub fn new(tension: Tension) -> Film {
        Film {
            tension,
            pressure: 0.0,
            cables: Vec::new(),
            rounds: 400,
            settled: 1e-7,
        }
    }

    fn check(&self, net: &Net) -> Result<(), NetError> {
        let good = |v: f64| v.is_finite() && v > 0.0;
        let tension = match self.tension {
            Tension::Even(t) => good(t),
            Tension::Woven {
                direction,
                warp,
                weft,
            } => good(warp) && good(weft) && direction.is_finite() && direction.length() > 0.0,
        };
        if !tension {
            return Err(NetError::Value("the tension"));
        }
        if !self.pressure.is_finite() {
            return Err(NetError::Value("the pressure"));
        }
        let inside = |c: &Cable| {
            good(c.force)
                && c.points.len() > 1
                && c.points.iter().all(|n| (*n as usize) < net.points.len())
        };
        if !self.cables.iter().all(inside) {
            return Err(NetError::Value("a cable"));
        }
        if self.rounds == 0 || !good(self.settled) {
            return Err(NetError::Value("the number of rounds"));
        }
        Ok(())
    }

    /// The tension in a triangle with the unit normal `n`.
    fn tensor(&self, n: DVec3) -> DMat3 {
        let plane = DMat3::IDENTITY - outer(n, n);
        match self.tension {
            Tension::Even(t) => plane * t,
            Tension::Woven {
                direction,
                warp,
                weft,
            } => {
                let along = direction - n * n.dot(direction);
                // Where the direction leaves the surface neither is meant.
                if along.length() < 1e-6 * direction.length() {
                    return plane * (0.5 * (warp + weft));
                }
                let along = along.normalize();
                let across = n.cross(along);
                outer(along, along) * warp + outer(across, across) * weft
            }
        }
    }
}

/// A triangle smaller than this part of its first area has gone.
const GONE: f64 = 1e-3;

/// Finds the shape of `film` in `net`. Free edges need cables, or they draw
/// in without end.
pub fn film(net: &Net, film: &Film, stopped: &dyn Fn() -> bool) -> Result<Found, NetError> {
    film.check(net)?;
    net.check_fixed()?;
    let mut own = net.clone();
    let (mut shape, mut slide) = (Equilibrium::default(), Equilibrium::default());
    let size = net.size();
    let first: Vec<f64> = (0..net.triangles.len())
        .map(|t| net.turned_area(t).length())
        .collect();
    if first.iter().any(|a| *a <= 0.0) {
        return Err(NetError::Collapses);
    }
    let springs = springs(net);
    let edges = edges(net, film);
    let still = vec![DVec3::ZERO; net.points.len()];
    for round in 1..=film.rounds {
        if stopped() {
            return Err(NetError::Stopped);
        }
        let (couplings, loads) = pulls(&own, film, &first)?;
        let (across, along) = ways(&own, &edges);
        let moves = shape.moves(&own.points, &couplings, &loads, &across)?;
        let moved = moves
            .iter()
            .map(|m| m.length())
            .fold(0.0, kangal_field::larger);
        if !moved.is_finite() || moved > 1e3 * size {
            return Err(NetError::NotSettled);
        }
        add(&mut own.points, &moves);
        let moves = slide.moves(&own.points, &springs, &still, &along)?;
        if !moves.iter().all(|m| m.is_finite()) {
            return Err(NetError::NotSettled);
        }
        add(&mut own.points, &moves);
        if moved < film.settled * size {
            return finish(own, film, round);
        }
    }
    Err(NetError::NotSettled)
}

fn add(points: &mut [DVec3], moves: &[DVec3]) {
    for (p, m) in points.iter_mut().zip(moves) {
        *p += *m;
    }
}

/// Springs along the lines of the net, softer the longer the line, so that
/// all of them pull alike in the first net.
fn springs(net: &Net) -> Couplings {
    net.lines()
        .into_iter()
        .map(|([a, b], _)| {
            let apart = net.points[a as usize].distance_squared(net.points[b as usize]);
            (a, b, 1.0 / apart)
        })
        .collect()
}

/// The lines whose own shape is looked for too: cables and free edges.
fn edges(net: &Net, film: &Film) -> Vec<[u32; 2]> {
    let mut out: Vec<[u32; 2]> = film
        .cables
        .iter()
        .flat_map(|c| {
            c.points
                .windows(2)
                .map(|w| [w[0].min(w[1]), w[0].max(w[1])])
        })
        .collect();
    let free = |[a, b]: &[u32; 2]| !(net.fixed[*a as usize] && net.fixed[*b as usize]);
    out.extend(net.lines().into_iter().filter(|l| l.1).map(|l| l.0));
    out.retain(free);
    out.sort_unstable();
    out.dedup();
    out
}

/// The directions that change the shape, and those along it. In the surface
/// the first is the normal; on an edge all across the edge.
fn ways(net: &Net, edges: &[[u32; 2]]) -> (Vec<Ways>, Vec<Ways>) {
    let mut normals = vec![DVec3::ZERO; net.points.len()];
    for (t, triangle) in net.triangles.iter().enumerate() {
        for n in triangle {
            normals[*n as usize] += net.turned_area(t);
        }
    }
    let mut lines: Vec<Option<DVec3>> = vec![None; net.points.len()];
    for [a, b] in edges {
        let way = (net.points[*b as usize] - net.points[*a as usize]).normalize_or_zero();
        for n in [a, b] {
            let own = lines[*n as usize].get_or_insert(DVec3::ZERO);
            // The two lines of an edge that meet may point against each
            // other.
            *own += if own.dot(way) < 0.0 { -way } else { way };
        }
    }
    let mut across = Vec::with_capacity(normals.len());
    let mut along = Vec::with_capacity(normals.len());
    for ((normal, line), fixed) in normals.iter().zip(&lines).zip(&net.fixed) {
        if *fixed {
            across.push(Vec::new());
            along.push(Vec::new());
            continue;
        }
        let one = line.unwrap_or(*normal).try_normalize().unwrap_or(DVec3::Z);
        let (u, v) = one.any_orthonormal_pair();
        let (one, two) = (vec![one], vec![u, v]);
        if line.is_some() {
            across.push(two);
            along.push(one);
        } else {
            across.push(one);
            along.push(two);
        }
    }
    (across, along)
}

fn finish(net: Net, film: &Film, rounds: usize) -> Result<Found, NetError> {
    let forces = (0..net.triangles.len())
        .map(|t| {
            let n = net.turned_area(t).normalize_or_zero();
            Forces::of(film.tensor(n), n)
        })
        .collect();
    Ok(Found {
        area: net.area(),
        forces,
        rounds,
        net,
    })
}

/// What the points pull on each other with, and the loads on them.
fn pulls(net: &Net, film: &Film, first: &[f64]) -> Result<(Couplings, Vec<DVec3>), NetError> {
    let mut couplings = Vec::with_capacity(3 * net.triangles.len());
    let mut loads = vec![DVec3::ZERO; net.points.len()];
    for (t, triangle) in net.triangles.iter().enumerate() {
        let turned = net.turned_area(t);
        let area = turned.length();
        if area < GONE * first[t] {
            return Err(NetError::Collapses);
        }
        let n = turned / area;
        let corners = net.corners(t);
        let tensor = film.tensor(n);
        // The slopes of the three linear shape functions.
        let slopes =
            [0, 1, 2].map(|c| n.cross(corners[(c + 2) % 3] - corners[(c + 1) % 3]) / (2.0 * area));
        for c in 0..3 {
            let d = (c + 1) % 3;
            let k = area * slopes[c].dot(tensor * slopes[d]);
            couplings.push((triangle[c], triangle[d], -k));
            loads[triangle[c] as usize] += turned * (film.pressure / 3.0);
        }
    }
    for cable in &film.cables {
        for ends in cable.points.windows(2) {
            let [a, b] = [ends[0], ends[1]];
            let length = net.points[a as usize].distance(net.points[b as usize]);
            if length <= 0.0 {
                return Err(NetError::Collapses);
            }
            couplings.push((a, b, cable.force / length));
        }
    }
    Ok((couplings, loads))
}
