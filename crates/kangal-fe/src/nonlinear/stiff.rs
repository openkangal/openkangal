// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which bodies have elements that are too stiff for them in a nonlinear study
//! or an impact, said with the result: linear bricks, wedges and pyramids have
//! no inner bending modes there. Design: `docs/design/nonlinear.md`, "Too
//! stiff".

use super::Law;
use crate::volume::HARDLY_CHANGES;
use kangal_field::vec3::{norm, sub, V3};
use kangal_field::{ElementType, Mesh};
use std::collections::HashMap;
use std::fmt;

/// Why the elements of a body are too stiff.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TooStiff {
    /// They bend about `times` as hard as the wall they fill in so many
    /// `layers`. One layer has one even stress through the wall, whatever its
    /// stiffness.
    Bending { layers: usize, times: f64 },
    /// This part of them are linear wedges in a body that keeps its volume when
    /// it flows: where the thickness cannot change they lock.
    Wedges(f64),
    /// Linear elements with a law of its own that answers to the volume itself
    /// and keeps it: they lock.
    OwnLaw,
}

/// From here on it is said.
const TIMES: f64 = 1.15;
/// And when so large a part of the elements is so.
const PART: f64 = 0.1;
const WEDGES: f64 = 1.0 / 3.0;

/// How many times too stiff `layers` of linear bricks bend that are
/// `long_by_wall` as long as the whole wall is thick. The even stress of a layer
/// lacks what varies in it, and the straight sides add a shear that is not
/// there, `G/E (l/H)²`: from the energy of an element bent evenly, its change
/// of volume shared.
pub fn times_in_bending(poisson: f64, long_by_wall: f64, layers: usize) -> f64 {
    let shear = 0.5 / (1.0 + poisson);
    let layers = layers.max(1) as f64;
    1.0 - (1.0 - 4.0 / 3.0 * shear) / (layers * layers) + shear * long_by_wall * long_by_wall
}

/// Is it said when linear elements bend like this?
pub fn is_too_stiff(times: f64) -> bool {
    times.is_nan() || times > TIMES
}

/// What is too stiff in a body of `law`. Tetrahedra are not looked at: linear
/// ones are for quick looks only, and the mesh says so.
pub fn too_stiff(mesh: &Mesh, law: &Law) -> Vec<TooStiff> {
    let is = |ty: ElementType| {
        matches!(
            ty,
            ElementType::Hex8 | ElementType::Wedge6 | ElementType::Pyramid5
        )
    };
    let blocks = mesh.blocks.iter();
    let linear = blocks.clone().any(|b| is(b.ty) && !b.is_empty());
    let mut out = Vec::new();
    if linear {
        out.extend(bending(mesh, law.poisson()));
        let flows = law.hardening().is_some() || law.creep().is_some();
        let keeps = law.bulk() >= HARDLY_CHANGES * law.shear();
        let wedges = blocks.filter(|b| b.ty == ElementType::Wedge6);
        let part = wedges.map(|b| b.len()).sum::<usize>() as f64 / mesh.element_count() as f64;
        if (flows || keeps) && part >= WEDGES {
            out.push(TooStiff::Wedges(part));
        }
    }
    if let Law::Own(own) = law.at_once() {
        let about = own.about();
        let any = linear || mesh.blocks.iter().any(|b| b.ty == ElementType::Tet4);
        // What a law keeps at a point is there because it flows.
        let keeps = about.bulk >= HARDLY_CHANGES * about.shear || !about.numbers.is_empty();
        if any && !about.shares_volume && keeps {
            out.push(TooStiff::OwnLaw);
        }
    }
    out
}

/// The local face of `ty` that shares no corner with `face`.
fn opposite(ty: ElementType, face: usize) -> Option<usize> {
    let faces = ty.faces();
    let own = faces[face];
    let apart = |f: &&[usize]| f.len() == own.len() && f.iter().all(|c| !own.contains(c));
    faces.iter().position(|f| apart(f))
}

/// The corners of a face in rising order.
fn key(conn: &[u32], corners: &[usize]) -> [u32; 4] {
    let mut out = [u32::MAX; 4];
    for (o, &c) in out.iter_mut().zip(corners) {
        *o = conn[c];
    }
    out.sort_unstable();
    out
}

struct Side {
    middle: V3,
    /// Its longest edge.
    long: f64,
}

fn side(mesh: &Mesh, conn: &[u32], corners: &[usize]) -> Side {
    let at = |c: usize| mesh.nodes[conn[c] as usize];
    let count = corners.len();
    let mut middle = [0.0; 3];
    let mut long = 0.0;
    for (i, &c) in corners.iter().enumerate() {
        let (a, b) = (at(c), at(corners[(i + 1) % count]));
        (0..3).for_each(|k| middle[k] += a[k] / count as f64);
        long = kangal_field::larger(long, norm(sub(b, a)));
    }
    Side { middle, long }
}

/// Goes through every wall from skin to skin, element by element, and finds how
/// stiffly each bends.
fn bending(mesh: &Mesh, poisson: f64) -> Option<TooStiff> {
    let mut sides: HashMap<[u32; 4], [Option<(usize, usize)>; 2]> = HashMap::new();
    for (e, ty, conn) in mesh.elements() {
        for (f, corners) in ty.faces().iter().enumerate() {
            let [first, second] = sides.entry(key(conn, corners)).or_default();
            *if first.is_none() { first } else { second } = Some((e, f));
        }
    }
    // The worst of each element: how many times too stiff, in how many layers.
    let mut worst: Vec<Option<(f64, usize)>> = vec![None; mesh.element_count()];
    let mut row: Vec<(usize, f64)> = Vec::new();
    for start in mesh.outer_faces() {
        let (mut e, mut f) = (start.0 as usize, usize::from(start.1));
        row.clear();
        let mut wall = 0.0;
        // Never longer than there are elements, should a ring close.
        while row.len() < worst.len() {
            let (ty, conn) = (mesh.element_type(e), mesh.element(e));
            if ty.is_parabolic() {
                row.clear();
                break;
            }
            let Some(back) = opposite(ty, f) else { break };
            let faces = ty.faces();
            let (from, to) = (side(mesh, conn, faces[f]), side(mesh, conn, faces[back]));
            wall += norm(sub(to.middle, from.middle));
            row.push((e, kangal_field::larger(from.long, to.long)));
            let pair = sides[&key(conn, faces[back])];
            let next = pair.into_iter().flatten().find(|(other, _)| *other != e);
            let Some(next) = next else { break };
            (e, f) = next;
        }
        for &(e, long) in &row {
            let times = times_in_bending(poisson, long / wall, row.len());
            if worst[e].is_none_or(|w| times > w.0 || row.len() == 1 && w.1 > 1) {
                let times = worst[e].map_or(times, |w| kangal_field::larger(w.0, times));
                let layers = worst[e].map_or(row.len(), |w| w.1.min(row.len()));
                worst[e] = Some((times, layers));
            }
        }
    }
    let bad = |w: &(f64, usize)| w.1 == 1 || is_too_stiff(w.0);
    let found: Vec<(f64, usize)> = worst.iter().flatten().copied().filter(bad).collect();
    if (found.len() as f64) < PART * worst.len() as f64 || found.is_empty() {
        return None;
    }
    let mean = found.iter().map(|w| w.0).sum::<f64>() / found.len() as f64;
    let layers = found.iter().map(|w| w.1).min()?;
    Some(TooStiff::Bending {
        layers,
        times: mean,
    })
}

impl fmt::Display for TooStiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TooStiff::Bending { layers, times } => {
                let layers = match layers {
                    1 => "one layer".to_owned(),
                    n => format!("{n} layers"),
                };
                if is_too_stiff(*times) {
                    write!(
                        f,
                        "its linear elements, {layers} through the wall, bend about {times:.1} \
                         times too stiffly: where it bends it moves too little. Choose parabolic \
                         elements in Mesh, or elements shorter than half the wall is thick"
                    )
                } else {
                    write!(
                        f,
                        "its linear elements lie in {layers} through the wall and have one even \
                         stress there: the stress of bending is missing. Choose parabolic elements \
                         in Mesh, or at least two layers"
                    )
                }
            }
            TooStiff::Wedges(part) => write!(
                f,
                "{:.0} % of its elements are linear wedges: where the thickness cannot change \
                 they come out too stiff as soon as it flows, and their stress too high. Choose \
                 parabolic elements in Mesh",
                100.0 * part
            ),
            TooStiff::OwnLaw => write!(
                f,
                "its law answers to the change of volume itself: where it keeps the volume, linear \
                 elements are far too stiff. Choose parabolic elements in Mesh"
            ),
        }
    }
}

#[cfg(test)]
#[path = "stiff_tests.rs"]
mod tests;
