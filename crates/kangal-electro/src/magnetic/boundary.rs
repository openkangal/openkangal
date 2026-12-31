// SPDX-License-Identifier: AGPL-3.0-or-later
//! The endless space beyond the round side of the room, and currents that
//! end inside the room.
//!
//! Outside a ball the field of any source is a sum of parts `1/r^(l+2)`, each
//! with the energy `R/(2 (l+1) μ0) ∫ (B n)²`. The lowest part is held exactly
//! that way, whatever the gauge: that of a dipole (`l = 1`, there is no single
//! pole), or the one the flat sides of the room leave ([`lowest`]). Around a
//! column the parts are `1/r^(m+1)`, the energy is `R/(2 m μ0) ∫ (B n)²`, and
//! the first part is that of two opposite currents; the field `I/2πR` of a
//! net current is given.

use super::model::Winding;
use super::potential::{field, potentials, Piece};
use crate::beyond::{direction, Beyond, Place};
use crate::far::{column, lowest, middle};
use crate::{
    ElectroError, ElectroMesh, OuterFace, Outside, RoundEdge, SolveOptions, WallEdge, MU_0, ROUND,
};
use kangal_field::edge::{edge_functions, EdgeSpace, FlatTriangle};
use kangal_field::vec3::{add, cross, dot, norm, sub, V3};
use kangal_field::{Bary, TET_FACES};
use std::collections::{BTreeSet, HashMap};
use std::f64::consts::TAU;

/// A triangle of the open round side with the element inside of it.
pub(super) struct OpenFace {
    pub tet: usize,
    nodes: [u32; 3],
    pub area: f64,
    pub normal: V3,
    /// Points at which products of flux densities are exact, each a third.
    pub points: [Bary; 3],
}

/// All of them; empty when the round side is not open.
pub(super) fn open_faces(mesh: &ElectroMesh, outside: &Outside) -> Vec<OpenFace> {
    if outside.round != RoundEdge::Open {
        return Vec::new();
    }
    let sorted = |mut f: [u32; 3]| {
        f.sort_unstable();
        f
    };
    let round = mesh.outer.iter().filter(|f| f.side == ROUND);
    let wanted: HashMap<[u32; 3], V3> = round
        .filter_map(|f| {
            let flat = FlatTriangle::of(f.nodes.map(|v| mesh.nodes[v as usize]))?;
            Some((sorted(f.nodes), flat.normal))
        })
        .collect();
    let mut out = Vec::new();
    for (tet, nodes) in mesh.tets.iter().enumerate() {
        for f in TET_FACES {
            let own = f.map(|k| nodes[k]);
            let Some(normal) = wanted.get(&sorted(own)) else {
                continue;
            };
            let places = own.map(|v| mesh.nodes[v as usize]);
            let area = FlatTriangle::of(places).map_or(0.0, |f| f.area);
            let points = [0, 1, 2].map(|i| {
                let mut l = [0.0; 4];
                (l[f[i]], l[f[(i + 1) % 3]]) = (0.5, 0.5);
                l
            });
            out.push(OpenFace {
                tet,
                nodes: own,
                area,
                normal: *normal,
                points,
            });
        }
    }
    out
}

/// The factor of `∫ (B n)²`-like products in the matrix.
pub(super) fn factor(mesh: &ElectroMesh, outside: &Outside) -> f64 {
    factor_of(outside, lowest(mesh, outside))
}

/// That of the part of the field of an order.
fn factor_of(outside: &Outside, order: usize) -> f64 {
    let parts = match outside.dimensions() {
        3 => order + 1,
        _ => order,
    };
    outside.radius / (parts as f64 * MU_0)
}

/// What the next orders ask for less than the lowest one, for which the
/// matrix is made.
pub(super) fn beyond(
    mesh: &ElectroMesh,
    outside: &Outside,
    space: &EdgeSpace,
    faces: &[OpenFace],
) -> Result<Beyond, ElectroError> {
    let Some(middle) = middle(mesh, outside).filter(|_| !faces.is_empty()) else {
        return Ok(Beyond::default());
    };
    let mut places = Vec::with_capacity(3 * faces.len());
    for f in faces {
        let (g, _) = super::potential::gradients(mesh, f.tet)?;
        let (own, corners) = (space.of_tet(f.tet), mesh.corners(f.tet));
        for l in &f.points {
            let mut p = [0.0; 3];
            l.iter().zip(corners).for_each(|(l, c)| add(&mut p, *l, c));
            let at = direction(outside, middle, p);
            // Outwards, whichever way the triangle was given.
            let sign = dot(at, f.normal).signum();
            let curl = edge_functions(space.order, &mesh.tets[f.tet], &g, l).curl;
            let through = curl.map(|c| sign * dot(c, f.normal));
            let own = own.iter().copied().zip(through);
            places.push(Place {
                at,
                weight: f.area / 3.0,
                own: own.take(space.order.count()).collect(),
            });
        }
    }
    let held = factor(mesh, outside);
    // A flux out of all of the room is none.
    let more = |order: usize| match order {
        0 => 0.0,
        _ => factor_of(outside, order) - held,
    };
    Ok(Beyond::of(mesh, outside, &places, space.size(), more))
}

/// The net current of `density` along the column, A; 0 in any other room.
pub(super) fn net_current(
    mesh: &ElectroMesh,
    outside: &Outside,
    density: &[(u32, V3)],
) -> Result<f64, ElectroError> {
    let Some(axis) = column(outside) else {
        return Ok(0.0);
    };
    let along = |v: &V3| v[axis];
    let low = mesh.nodes.iter().map(along).fold(f64::MAX, f64::min);
    let high = mesh.nodes.iter().map(along).fold(f64::MIN, f64::max);
    let through = |(t, j): &(u32, V3)| mesh.volume(*t as usize) * j[axis];
    let current = density.iter().map(through).sum::<f64>() / (high - low);
    let heat = |(t, j): &(u32, V3)| mesh.volume(*t as usize) * norm(*j);
    let most = density.iter().map(heat).sum::<f64>() / (high - low);
    Ok(if current.abs() > ENDS * most {
        current
    } else {
        0.0
    })
}

/// The way around the column in the room, mm, of which a net current makes a
/// field `I / way`; `None` when the column has a flat side the field runs
/// along: mirrored there the current comes back, and far away nothing is left
/// of it. At each side the field stands on it goes on the same way, so half
/// of the way around has half of the current.
fn way_around(mesh: &ElectroMesh, outside: &Outside, axis: usize) -> Option<f64> {
    let sides: BTreeSet<u8> = (mesh.outer.iter().map(|f| f.side))
        .filter(|s| *s != ROUND && usize::from(*s) / 2 != axis)
        .collect();
    let mut way = TAU * outside.radius;
    for s in sides {
        match outside.walls[usize::from(s)] {
            WallEdge::Along => return None,
            WallEdge::Across => way *= 0.5,
        }
    }
    Some(way)
}

/// The sheet of current that holds the field `1/r` around the axis, in a triangle of the
/// round side and times its area: the field is the slope of the angle, taken as straight
/// between the nodes. So what leaves a triangle over an edge enters the next one, and
/// none is left at a node, however the triangles lie. A sheet that is even along the axis
/// would leave some wherever they do not run along it, and that would seek a way back
/// through the metal.
fn sheet(mesh: &ElectroMesh, f: &OpenFace, middle: V3, axis: usize) -> V3 {
    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut p = f.nodes.map(|v| mesh.nodes[v as usize]);
    let out = sub(p[0], middle);
    // Anticlockwise seen from outside.
    let looks = cross(sub(p[1], p[0]), sub(p[2], p[0]));
    if out[i] * looks[i] + out[j] * looks[j] < 0.0 {
        p.swap(1, 2);
    }
    let angle = |q: V3| {
        let r = sub(q, middle);
        let turned = out[i] * r[j] - out[j] * r[i];
        turned.atan2(out[i] * r[i] + out[j] * r[j])
    };
    let mut sum = [0.0; 3];
    add(&mut sum, -0.5 * angle(p[1]), sub(p[0], p[2]));
    add(&mut sum, -0.5 * angle(p[2]), sub(p[1], p[0]));
    sum
}

/// What a net current along the column does at the round side, added to the
/// right side.
pub(super) fn round_side(
    mesh: &ElectroMesh,
    space: &EdgeSpace,
    outside: &Outside,
    faces: &[OpenFace],
    current: f64,
    side: &mut [f64],
) -> Result<(), ElectroError> {
    let Some(axis) = column(outside).filter(|_| current != 0.0) else {
        return Ok(());
    };
    let Some(way) = way_around(mesh, outside, axis) else {
        return Ok(());
    };
    if outside.round == RoundEdge::Across {
        return Err(ElectroError::NoWay(
            "a current along the room has no way back: a shell of ideal iron around it allows no \
             field; let the outside be open"
                .into(),
        ));
    }
    if faces.is_empty() {
        return Ok(());
    }
    let middle = middle(mesh, outside).ok_or_else(|| {
        ElectroError::NoWay("the outside of the room around a current is not round".into())
    })?;
    let strength = current * outside.radius / way;
    for f in faces {
        let sheet = sheet(mesh, f, middle, axis);
        let (g, _) = super::potential::gradients(mesh, f.tet)?;
        let own = space.of_tet(f.tet);
        for l in &f.points {
            let at = edge_functions(space.order, &mesh.tets[f.tet], &g, l);
            for (i, n) in own.iter().zip(&at.value).take(space.order.count()) {
                side[*i] -= strength / 3.0 * dot(sheet, *n);
            }
        }
    }
    Ok(())
}

/// The nodes of the sides the flux density runs along: there currents can
/// leave the room.
pub(super) fn held(mesh: &ElectroMesh, outside: &Outside) -> BTreeSet<u32> {
    let along = |f: &&OuterFace| match f.side {
        ROUND => outside.round == RoundEdge::Along,
        s => outside.walls[usize::from(s)] == WallEdge::Along,
    };
    let on = mesh.outer.iter().filter(along);
    on.flat_map(|f| f.nodes).collect()
}

/// More than this part of a current that ends somewhere counts.
const ENDS: f64 = 1e-6;

/// A current that ends inside the room goes on through all of it as from
/// a point in empty space: with that the field is the one of Biot and Savart.
/// `true` when `w` was changed.
pub(super) fn close(
    mesh: &ElectroMesh,
    outside: &Outside,
    w: &mut Winding,
    options: &SolveOptions,
) -> Result<bool, ElectroError> {
    let held = held(mesh, outside);
    let (mut ends, mut size) = (vec![0.0; mesh.nodes.len()], 0.0f64);
    for (t, j) in &w.density {
        let (g, volume) = super::potential::gradients(mesh, *t as usize)?;
        for (v, g) in mesh.tets[*t as usize].iter().zip(g) {
            let part = volume * dot(*j, g);
            ends[*v as usize] += part;
            size = size.max(part.abs());
        }
    }
    let ends = ends.iter().enumerate();
    let left = ends.filter(|(v, _)| !held.contains(&(*v as u32)));
    if left.map(|(_, e)| e.abs()).fold(0.0, kangal_field::larger) <= ENDS * size {
        return Ok(false);
    }
    let mut own = vec![[0.0; 3]; mesh.tets.len()];
    w.density.iter().for_each(|(t, j)| own[*t as usize] = *j);
    let case: Vec<Piece> = (own.iter().enumerate())
        .map(|(t, j)| (t as u32, 1.0, *j))
        .collect();
    let fixed = |_: usize, v: u32| held.contains(&v).then_some(0.0);
    let v = potentials(mesh, std::slice::from_ref(&case), &fixed, options)?;
    w.density = (own.iter().enumerate())
        .map(|(t, j)| Ok((t as u32, field(mesh, t, &v[0], *j)?)))
        .collect::<Result<_, ElectroError>>()?;
    Ok(true)
}
