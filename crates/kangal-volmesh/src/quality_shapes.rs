// SPDX-License-Identifier: AGPL-3.0-or-later
//! The measures of bricks, wedges and pyramids: each corner is held against
//! that of the ideal element, and the inside is searched for a place where
//! the element is turned over.
//!
//! Corner Jacobian and shape as in Stimpson and others, The Verdict library
//! (SAND2007-1751). Design: `docs/design/mesh-quality.md`.

use crate::quality::{ElementQuality, SCALED_JACOBIAN_TOLERANCE};
use crate::quality_more::{of_even_shape, offset_of_middles};
use glam::{DMat3, DVec3};
use kangal_field::solid::{node_place, stiffness_rule, Solid};
use kangal_field::ElementType;

/// The corners of the ideal element: all edges are 1 long.
fn ideal(ty: ElementType) -> Vec<DVec3> {
    let high = 0.75f64.sqrt();
    let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let triangle = [[0.0, 0.0], [1.0, 0.0], [0.5, high]];
    let raised = |base: &[[f64; 2]]| -> Vec<DVec3> {
        let at = |z: f64| base.iter().map(move |p| DVec3::new(p[0], p[1], z));
        at(0.0).chain(at(1.0)).collect()
    };
    match ty.linear() {
        ElementType::Hex8 => raised(&square),
        ElementType::Wedge6 => raised(&triangle),
        ElementType::Pyramid5 => {
            let mut out = raised(&square)[..4].to_vec();
            out.push(DVec3::new(0.5, 0.5, 0.5f64.sqrt()));
            out
        }
        _ => {
            let top = DVec3::new(0.5, high / 3.0, (2.0f64 / 3.0).sqrt());
            let mut out = raised(&triangle)[..3].to_vec();
            out.push(top);
            out
        }
    }
}

/// What a corner says; the ideal one has 1 for all three.
struct Corner {
    jacobian: f64,
    shape: f64,
    /// The longest edge over the least height.
    aspect: f64,
    /// `|T| |T⁻¹| / 3` of the map from the ideal one.
    condition: f64,
}

/// The least height over an edge of length 1, from the three edges.
fn height(e: [DVec3; 3]) -> f64 {
    let det = e[0].dot(e[1].cross(e[2]));
    let over = |i: usize| det / e[(i + 1) % 3].cross(e[(i + 2) % 3]).length();
    let least = (0..3).map(over).fold(f64::INFINITY, f64::min);
    let longest = (e.iter().map(|e| e.length())).fold(0.0, kangal_field::larger);
    least / longest
}

fn corner(own: [DVec3; 3], ideal: [DVec3; 3]) -> Corner {
    let det = own[0].dot(own[1].cross(own[2]));
    let lengths: f64 = own.iter().map(|e| e.length()).product();
    if !(lengths > 0.0) {
        return Corner {
            jacobian: 0.0,
            shape: 0.0,
            aspect: f64::INFINITY,
            condition: f64::INFINITY,
        };
    }
    let [a, b, c] = ideal;
    let jacobian = det / lengths / a.dot(b.cross(c));
    if !(det > 0.0) {
        return Corner {
            jacobian,
            shape: 0.0,
            aspect: f64::INFINITY,
            condition: f64::INFINITY,
        };
    }
    let turned = DMat3::from_cols(own[0], own[1], own[2]) * DMat3::from_cols(a, b, c).inverse();
    let size = |m: &DMat3| (0..3).map(|k| m.col(k).length_squared()).sum::<f64>();
    let squares = size(&turned);
    Corner {
        jacobian,
        shape: 3.0 * turned.determinant().powf(2.0 / 3.0) / squares,
        aspect: height(ideal) / height(own),
        condition: ((squares * size(&turned.inverse())).sqrt() / 3.0).max(1.0),
    }
}

/// The corners at the other ends of the edges of `corner`, turned to the
/// right; `None` at the tip of a pyramid, where four edges meet.
fn beside(ty: ElementType, corner: usize, ideal: &[DVec3]) -> Option<[usize; 3]> {
    let own = ty.edges().iter().filter_map(|&(a, b)| match corner {
        c if c == a => Some(b),
        c if c == b => Some(a),
        _ => None,
    });
    let [a, b, c] = own.collect::<Vec<_>>().try_into().ok()?;
    let [u, v, w] = [a, b, c].map(|i: usize| ideal[i] - ideal[corner]);
    Some(if u.dot(v.cross(w)) > 0.0 {
        [a, b, c]
    } else {
        [a, c, b]
    })
}

/// The measures of an element that is no tetrahedron.
pub(crate) fn quality(solid: &Solid, ty: ElementType, nodes: &[DVec3]) -> ElementQuality {
    let ideal = ideal(ty);
    let (mut jacobian, mut shape) = (f64::INFINITY, f64::INFINITY);
    let (mut aspect_ratio, mut condition) = (1.0f64, 1.0f64);
    for c in 0..ty.corner_count() {
        let Some(ends) = beside(ty, c, &ideal) else {
            continue;
        };
        let own = corner(
            ends.map(|i| nodes[i] - nodes[c]),
            ends.map(|i| ideal[i] - ideal[c]),
        );
        jacobian = jacobian.min(own.jacobian);
        shape = shape.min(own.shape);
        aspect_ratio = aspect_ratio.max(own.aspect);
        condition = condition.max(own.condition);
    }
    let edges = ty.edges().iter().map(|&(a, b)| nodes[a].distance(nodes[b]));
    let (shortest, longest) = edges.fold((f64::INFINITY, 0.0f64), |(l, h), e| (l.min(e), h.max(e)));
    // The cube of the middle length of the edges over the volume, 1 when all are alike.
    let squares: f64 = (ty.edges().iter())
        .map(|&(a, b)| nodes[a].distance_squared(nodes[b]))
        .sum();
    let mean = (squares / ty.edges().len() as f64).sqrt();
    let straight = solid.linear().volume();
    let even = of_even_shape(ty) / 72f64.sqrt();
    let edge_to_volume = match straight > 0.0 {
        true => (mean.powi(3) * even / straight).max(1.0),
        false => f64::INFINITY,
    };
    let middle = (ty.is_parabolic()).then(|| offset_of_middles(ty, nodes));
    let [min_dihedral, max_dihedral] = match jacobian > 0.0 {
        true => angles(ty, nodes),
        false => [0.0, 180.0],
    };
    ElementQuality {
        min_dihedral,
        max_dihedral,
        aspect_ratio,
        shape: shape.min(1.0),
        scaled_jacobian: Some(with_inside(solid, ty, jacobian.min(1.0))),
        volume: solid.volume(),
        edge_ratio: match shortest > 0.0 {
            true => longest / shortest,
            false => f64::INFINITY,
        },
        condition,
        edge_to_volume,
        corner_jacobian: jacobian.min(1.0),
        size_jump: 1.0,
        middle_offset: middle,
    }
}

/// The smallest and the largest angle between two faces, degrees.
fn angles(ty: ElementType, nodes: &[DVec3]) -> [f64; 2] {
    let normal = |face: &[usize]| {
        // Square to both diagonals of a face with four sides.
        let last = face[face.len() - 1];
        let ways = match face.len() {
            4 => [
                nodes[face[2]] - nodes[face[0]],
                nodes[last] - nodes[face[1]],
            ],
            _ => [
                nodes[face[1]] - nodes[face[0]],
                nodes[last] - nodes[face[0]],
            ],
        };
        ways[0].cross(ways[1]).normalize_or_zero()
    };
    let (mut least, mut most) = (180.0f64, 0.0f64);
    for (a, b) in ty.edges() {
        let mut on = ty.faces().iter().filter(|f| f.contains(a) && f.contains(b));
        if let (Some(one), Some(two)) = (on.next(), on.next()) {
            let between = normal(one).dot(normal(two)).clamp(-1.0, 1.0);
            let angle = 180.0 - between.acos().to_degrees();
            (least, most) = (least.min(angle), most.max(angle));
        }
    }
    [least, most]
}

/// The `jacobian` of the corners, or less where the element is turned over
/// or bent further inside.
fn with_inside(solid: &Solid, ty: ElementType, jacobian: f64) -> f64 {
    let straight = solid.linear();
    let folded = match ty.linear() {
        ElementType::Hex8 => {
            let (least, largest) = brick_range(&|p| straight.det(p));
            least / largest
        }
        // Of a wedge the nodes and the points of the rule are looked at. The
        // four corners of its base settle a pyramid.
        ty => share(&straight, ty),
    };
    // Tapered is no fault; only a place that is (nearly) turned over counts.
    let jacobian = match folded > SCALED_JACOBIAN_TOLERANCE {
        true => jacobian,
        false => jacobian.min(folded),
    };
    if !ty.is_parabolic() || !(jacobian > 0.0) {
        return jacobian;
    }
    // Not a proof as that of the tetrahedra: a fold between the points looked
    // at is not seen.
    let bent = places(ty).map(|p| solid.det(p) / straight.det(p));
    jacobian * bent.fold(1.0, f64::min)
}

/// The places of the nodes but the tip of a pyramid, and of the points of the
/// volume rule.
fn places(ty: ElementType) -> impl Iterator<Item = [f64; 3]> {
    let tip = match ty.linear() {
        ElementType::Pyramid5 => Some(4),
        _ => None,
    };
    let nodes = (0..ty.node_count()).filter(move |n| Some(*n) != tip);
    let nodes = nodes.map(move |n| node_place(ty, n));
    nodes.chain(stiffness_rule(ty).into_iter().map(|p| p.0))
}

/// The least determinant over the largest of the places looked at.
fn share(solid: &Solid, ty: ElementType) -> f64 {
    let all = places(ty).map(|p| solid.det(p));
    let (least, most) = all.fold((f64::INFINITY, 0.0f64), |(l, m), d| {
        (l.min(d), m.max(d.abs()))
    });
    least / most
}

/// The least determinant of a brick with 8 nodes, to a hundredth of the
/// largest one, and that. It is of degree 2 along each axis, so 27 numbers
/// hold it from below; the brick is cut into eight until they agree with what
/// is found.
fn brick_range(det: &dyn Fn([f64; 3]) -> f64) -> (f64, f64) {
    let mut largest = 0.0f64;
    let mut least = f64::INFINITY;
    let mut open = vec![([0.0; 3], 1.0)];
    // Far more than any brick needs; past it the bound itself is given.
    let mut left = 600;
    while let Some((middle, half)) = open.pop() {
        let mut values = [0.0; 27];
        for (i, v) in values.iter_mut().enumerate() {
            let step = [i % 3, i / 3 % 3, i / 9].map(|k| k as f64 - 1.0);
            *v = det(std::array::from_fn(|k| middle[k] + half * step[k]));
        }
        least = values.iter().copied().fold(least, f64::min);
        largest = values.iter().fold(largest, |m, v| m.max(v.abs()));
        let bound = lowest_control(values);
        if bound >= least - SCALED_JACOBIAN_TOLERANCE * largest {
            continue;
        }
        if left == 0 {
            least = least.min(bound);
            continue;
        }
        left -= 1;
        for i in 0..8usize {
            let side = [i & 1, i >> 1 & 1, i >> 2].map(|k| k as f64 - 0.5);
            let own = std::array::from_fn(|k| middle[k] + half * side[k]);
            open.push((own, 0.5 * half));
        }
    }
    (least, largest)
}

/// The least control value of the function of degree 2 along each axis with
/// the `values` at -1, 0 and 1: it lies nowhere below.
fn lowest_control(mut values: [f64; 27]) -> f64 {
    for step in [1, 3, 9] {
        for i in (0..27).filter(|i| i / step % 3 == 1) {
            let ends = values[i - step] + values[i + step];
            values[i] = 2.0 * values[i] - 0.5 * ends;
        }
    }
    values.into_iter().fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
#[path = "quality_shapes_tests.rs"]
mod tests;
