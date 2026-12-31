// SPDX-License-Identifier: AGPL-3.0-or-later
//! The radiating faces as flat triangles in patches.

use super::lambert::{across, Triangle};
use crate::element::Element;
use crate::model::{HeatBody, HeatModel};
use crate::surface::SurfaceFace;
use crate::vec3::{add, norm, V3};
use kangal_field::Bary;

/// A turn of the surface over a patch counts as this much of the size of
/// the model for each unit the normal changes.
const TURN: f64 = 0.5;

/// Triangles that send out one mean of the heat and receive one.
#[derive(Default)]
pub(crate) struct Patch {
    pub triangles: Vec<Triangle>,
    /// Its area on the curved faces of the elements, mm².
    pub area: f64,
}

/// `side` of an element as flat triangles, seen from outside.
fn flat(body: &HeatBody, element: usize, side: usize) -> impl Iterator<Item = Triangle> {
    let own = Element::of(&body.mesh, element);
    let pieces = own.flat_pieces(side).into_iter();
    pieces.map(move |t| t.map(|l: Bary| own.place(&l)))
}

/// The outside of all bodies.
pub(crate) fn skins(model: &HeatModel) -> Vec<Triangle> {
    let mut out = Vec::new();
    for body in &model.bodies {
        for (element, side) in body.mesh.outer_faces() {
            out.extend(flat(body, element as usize, side as usize));
        }
    }
    out
}

/// One face of an element.
struct Small {
    centre: V3,
    normal: V3,
}

/// Groups the element faces of an enclosure into at most `most` patches of
/// one radiator each. `radiators` says which one each face belongs to.
/// Gives the patch of each face, and the patches.
pub(crate) fn group(
    model: &HeatModel,
    faces: &[SurfaceFace],
    radiators: &[usize],
    most: usize,
) -> (Vec<usize>, Vec<Patch>) {
    let shapes: Vec<Vec<Triangle>> = (faces.iter())
        .map(|f| {
            let (body, element, side) = f.of;
            flat(&model.bodies[body], element, side).collect()
        })
        .collect();
    let small: Vec<Small> = shapes.iter().map(|s| Small::of(s)).collect();
    let parts = parts(&small, radiators, most);
    let mut own = vec![0; faces.len()];
    let mut patches = Vec::with_capacity(parts.len());
    for (k, part) in parts.iter().enumerate() {
        let mut patch = Patch::default();
        for &i in part {
            own[i] = k;
            patch.area += faces[i].area();
            patch.triangles.extend(&shapes[i]);
        }
        patches.push(patch);
    }
    (own, patches)
}

/// Plain triangles in at most `most` patches, or one for each of `groups` where these are more;
/// `groups` says which one each belongs to, counted from 0 in the order they first come.
pub(crate) fn gather(triangles: &[Triangle], groups: &[usize], most: usize) -> Vec<Vec<usize>> {
    let one = |t: &Triangle| Small::of(std::slice::from_ref(t));
    parts(&triangles.iter().map(one).collect::<Vec<_>>(), groups, most)
}

fn parts(small: &[Small], groups: &[usize], most: usize) -> Vec<Vec<usize>> {
    let count = small.len();
    if count <= most {
        return (0..count).map(|i| vec![i]).collect();
    }
    let mut parts: Vec<Vec<usize>> = Vec::new();
    for (i, group) in groups.iter().enumerate() {
        match parts.get_mut(*group) {
            Some(p) => p.push(i),
            None => parts.push(vec![i]),
        }
    }
    let size = extent(small, &(0..count).collect::<Vec<_>>(), 1.0).0;
    split(&mut parts, small, most, TURN * size);
    parts
}

/// Halves the widest part until there are `most`.
fn split(parts: &mut Vec<Vec<usize>>, small: &[Small], most: usize, turn: f64) {
    let mut wide: Vec<(f64, usize)> = parts.iter().map(|p| extent(small, p, turn)).collect();
    while parts.len() < most {
        let first = wide.iter().enumerate().max_by(|a, b| {
            // The lower number wins a tie.
            a.1 .0.total_cmp(&b.1 .0).then(b.0.cmp(&a.0))
        });
        let Some((k, &(size, axis))) = first else {
            return;
        };
        if size <= 0.0 {
            return;
        }
        let mut part = std::mem::take(&mut parts[k]);
        part.sort_by(|a, b| small[*a].along(axis).total_cmp(&small[*b].along(axis)));
        let rest = part.split_off(part.len() / 2);
        wide[k] = extent(small, &part, turn);
        wide.push(extent(small, &rest, turn));
        parts[k] = part;
        parts.push(rest);
    }
}

/// How wide a part is in the direction in which it is widest: three of
/// space, then three of its normal, counted `turn` times.
fn extent(small: &[Small], part: &[usize], turn: f64) -> (f64, usize) {
    let mut out = (0.0, 0);
    for axis in 0..6 {
        let values = part.iter().map(|i| small[*i].along(axis));
        let (low, high) = values.fold((f64::MAX, f64::MIN), |r, v| (r.0.min(v), r.1.max(v)));
        let size = (high - low) * if axis < 3 { 1.0 } else { turn };
        if size > out.0 {
            out = (size, axis);
        }
    }
    out
}

impl Small {
    fn of(shape: &[Triangle]) -> Small {
        let (mut centre, mut normal) = ([0.0; 3], [0.0; 3]);
        for t in shape {
            let part = 1.0 / (3 * shape.len()) as f64;
            t.iter().for_each(|p| add(&mut centre, part, *p));
            add(&mut normal, 1.0, across(t));
        }
        let size = norm(normal).max(f64::MIN_POSITIVE);
        Small {
            centre,
            normal: normal.map(|v| v / size),
        }
    }

    fn along(&self, axis: usize) -> f64 {
        if axis < 3 {
            self.centre[axis]
        } else {
            self.normal[axis - 3]
        }
    }
}

impl Patch {
    /// The area of its triangles, mm².
    pub fn flat_area(&self) -> f64 {
        self.triangles.iter().map(|t| 0.5 * norm(across(t))).sum()
    }
}
