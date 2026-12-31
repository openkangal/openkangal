// SPDX-License-Identifier: AGPL-3.0-or-later
//! The directions of a row of a sliding tie on a round face. With one
//! direction for the whole row an even widening of a pin would give a corner
//! node, which has more of the face around it, another gap than a mid node, and
//! the pressure would jump from node to node. Here each node takes part along its own
//! normal, changed by as little as it takes that the row says nothing about
//! motions that open no gap. Design: `docs/design/mesh-connections.md`,
//! "Tied faces".

use super::vec3::{add_scaled, cross, dot, norm, sub, V3};
use std::collections::BTreeMap;

/// A node in a row: its factor, its place, and the normal there out of the
/// following body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Term {
    pub factor: f64,
    pub place: V3,
    pub normal: V3,
    /// Of the face that follows, as the node of the row itself is.
    pub follows: bool,
}

/// What each row must leave free: three shifts, three turns, and both faces
/// growing by the same amount along their normals.
const MOTIONS: usize = 7;
/// What a pivot must have of the largest one; a flat face has motions that
/// say the same.
const PIVOT: f64 = 1e-9;
/// What may be left of the motions, relative.
const LEFT: f64 = 1e-9;

/// The most passes to find the normals, and the change that ends them.
const PASSES: usize = 50;
const SETTLED: f64 = 1e-14;

/// The normals of the nodes of the following face where the rows put them.
/// Closing the gap moves such a node a little along the face, to the average
/// of the others in its row; the same average of their normals belongs to
/// that place. With the normal of the place before, one round face could not
/// turn in the other freely. A row may hold other following nodes, so the
/// averages are taken until they stand. `normals` are those of both faces,
/// out of the following body.
pub(super) fn at_their_places(
    rows: &BTreeMap<usize, Vec<(usize, f64)>>,
    normals: &BTreeMap<usize, V3>,
) -> BTreeMap<usize, V3> {
    let mut now = normals.clone();
    for _ in 0..PASSES {
        let mut change = 0.0f64;
        for (own, row) in rows {
            let (mut sum, mut factor) = ([0.0; 3], 0.0);
            for (i, c) in row {
                match now.get(i) {
                    _ if i == own => factor = *c,
                    Some(normal) => sum = add_scaled(sum, -c, *normal),
                    None => return normals.clone(),
                }
            }
            let next = sum.map(|x| x / factor);
            let before = now.insert(*own, next).unwrap_or_default();
            change = kangal_field::larger(change, norm(sub(next, before)));
        }
        if change <= SETTLED {
            break;
        }
    }
    for own in rows.keys() {
        let (was, is) = (normals.get(own).copied(), now[own]);
        let size = norm(is);
        let near = was.is_none_or(|was| dot(was, is) > 0.9 * size);
        // Not where a row is cut off so much that it gives no direction.
        if size > 0.5 && near {
            now.insert(*own, is.map(|x| x / size));
        } else if let Some(was) = was {
            now.insert(*own, was);
        }
    }
    now
}

/// The direction in which each term takes part in the row of term `own`.
/// The nodes of the following face keep their normals: a round face that
/// turns alone then moves none of them along its direction, and the nodes of
/// the other face, which take all of the change, must leave that free too.
/// `None` when no small change makes the row leave those motions free.
pub(super) fn directions(terms: &[Term], own: usize) -> Option<Vec<V3>> {
    let start = terms[own].place;
    let size = terms
        .iter()
        .map(|t| norm(sub(t.place, start)))
        .fold(0.0, f64::max);
    if size == 0.0 {
        return None;
    }
    let arm = |t: &Term| sub(t.place, start).map(|x| x / size);
    // What a node adds to the seven sums when it takes part along `m`.
    let sums = |t: &Term, m: V3| -> [f64; MOTIONS] {
        let turn = cross(arm(t), m);
        [
            m[0],
            m[1],
            m[2],
            turn[0],
            turn[1],
            turn[2],
            dot(t.normal, m),
        ]
    };
    let mut left = [0.0; MOTIONS];
    let mut system = [[0.0; MOTIONS]; MOTIONS];
    for t in terms {
        for (l, s) in left.iter_mut().zip(sums(t, t.normal)) {
            *l -= t.factor * s;
        }
        if t.follows {
            continue;
        }
        let by = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|e| sums(t, e));
        for (r, row) in system.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v += t.factor.abs() * by.iter().map(|b| b[r] * b[c]).sum::<f64>();
            }
        }
    }
    let part = solve(system, left);
    let change = |t: &Term| {
        // The transpose of `sums`, times `part`.
        let shift = [part[0], part[1], part[2]];
        let turn = cross([part[3], part[4], part[5]], arm(t));
        let sum = add_scaled(add_scaled(shift, 1.0, turn), part[6], t.normal);
        sum.map(|x| t.factor.signum() * x)
    };
    let out: Vec<V3> = (terms.iter())
        .map(|t| {
            if t.follows {
                t.normal
            } else {
                add_scaled(t.normal, 1.0, change(t))
            }
        })
        .collect();
    let mut rest = [0.0; MOTIONS];
    for (t, m) in terms.iter().zip(&out) {
        for (r, s) in rest.iter_mut().zip(sums(t, *m)) {
            *r += t.factor * s;
        }
    }
    let whole: f64 = terms.iter().map(|t| t.factor.abs()).sum();
    (rest.iter().all(|r| r.abs() <= LEFT * whole)).then_some(out)
}

/// Solves a symmetric system in which some equations may say the same as
/// others; what these ask for is left out.
fn solve(mut a: [[f64; MOTIONS]; MOTIONS], mut b: [f64; MOTIONS]) -> [f64; MOTIONS] {
    let mut open: Vec<usize> = (0..MOTIONS).collect();
    let mut done = Vec::with_capacity(MOTIONS);
    let largest = (0..MOTIONS).map(|i| a[i][i]).fold(0.0, f64::max);
    while let Some(at) = (0..open.len()).max_by(|p, q| {
        let of = |n: &usize| a[open[*n]][open[*n]];
        of(p).total_cmp(&of(q))
    }) {
        let p = open.swap_remove(at);
        if a[p][p] <= PIVOT * largest {
            break;
        }
        for &i in &open {
            let part = a[i][p] / a[p][p];
            for k in 0..MOTIONS {
                a[i][k] -= part * a[p][k];
            }
            b[i] -= part * b[p];
        }
        done.push(p);
    }
    let mut x = [0.0; MOTIONS];
    for &p in done.iter().rev() {
        let known: f64 = (0..MOTIONS)
            .filter(|k| *k != p)
            .map(|k| a[p][k] * x[k])
            .sum();
        x[p] = (b[p] - known) / a[p][p];
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(angle: f64, factor: f64) -> Term {
        let normal = [angle.cos(), angle.sin(), 0.0];
        Term {
            factor,
            place: normal.map(|x| 5.0 * x),
            normal,
            follows: false,
        }
    }

    /// Every rigid motion and an even widening leave the row at zero, though
    /// the other nodes stand around only a part of the arc.
    #[test]
    fn a_row_on_a_round_face_leaves_free_what_opens_no_gap() {
        let mut terms = vec![round(0.02, 1.0)];
        terms.extend([(-0.2, -0.33), (0.0, -0.385), (0.25, -0.385)].map(|(a, f)| round(a, f)));
        terms[0].follows = true;
        // Another node of the same face in the row.
        terms.push(Term {
            follows: true,
            ..round(-0.1, 0.1)
        });
        terms[1].place[2] = 1.0;
        terms[3].place[2] = -0.5;
        // The first node lies where the others put it.
        terms[0].place =
            (terms[1..].iter()).fold([0.0; 3], |s, t| add_scaled(s, -t.factor, t.place));
        let row = terms.iter().enumerate().map(|(i, t)| (i, t.factor));
        let normals = terms.iter().enumerate().map(|(i, t)| (i, t.normal));
        let rows = BTreeMap::from([(0, row.collect())]);
        terms[0].normal = at_their_places(&rows, &normals.collect())[&0];
        let m = directions(&terms, 0).unwrap();
        let sum = |motion: &dyn Fn(&Term) -> V3| -> f64 {
            (terms.iter().zip(&m))
                .map(|(t, m)| t.factor * dot(*m, motion(t)))
                .sum()
        };
        for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            assert!(sum(&|_| axis).abs() < 1e-12);
            assert!(sum(&|t| cross(axis, t.place)).abs() < 1e-11);
        }
        // Both faces grow along their normals, each at its place.
        let grown: f64 = terms
            .iter()
            .zip(&m)
            .map(|(t, m)| t.factor * dot(*m, t.normal))
            .sum();
        assert!(grown.abs() < 1e-12, "{grown:e}");
        // The other face alone turns about the axis, and so does this one.
        let axis = [0.0, 0.0, 1.0];
        let alone = |follows: bool| -> f64 {
            let own = terms.iter().zip(&m).filter(|(t, _)| t.follows == follows);
            own.map(|(t, m)| t.factor * dot(*m, cross(axis, t.place)))
                .sum()
        };
        let [one, other] = [true, false].map(alone);
        assert!(
            one.abs() < 1e-12 && other.abs() < 1e-12,
            "{one:e} {other:e}"
        );
        // By less than the normals differ from each other.
        for (t, m) in terms.iter().zip(&m) {
            assert!(norm(sub(*m, t.normal)) < 0.4, "{m:?}");
        }
    }

    /// Rows that hold each other's nodes: both normals stand by the places.
    #[test]
    fn normals_follow_the_places_through_several_rows() {
        let at = |angle: f64| [angle.cos(), angle.sin(), 0.0];
        let rows = BTreeMap::from([
            (0, vec![(0, 1.0), (1, 0.1), (2, -0.6), (3, -0.5)]),
            (1, vec![(0, -0.08), (1, 1.0), (3, -0.4), (4, -0.52)]),
        ]);
        let start: Vec<V3> = [0.1, 0.32, 0.0, 0.2, 0.4].map(at).to_vec();
        let got = at_their_places(&rows, &start.iter().copied().enumerate().collect());
        // The places of both by elimination, from those of the others.
        let [p, q, r] = [start[2], start[3], start[4]];
        let known = [
            [0, 1, 2].map(|k| 0.6 * p[k] + 0.5 * q[k]),
            [0, 1, 2].map(|k| 0.4 * q[k] + 0.52 * r[k]),
        ];
        let whole = 1.0 + 0.1 * 0.08;
        let places = [
            [0, 1, 2].map(|k| (known[0][k] - 0.1 * known[1][k]) / whole),
            [0, 1, 2].map(|k| (known[1][k] + 0.08 * known[0][k]) / whole),
        ];
        for (n, place) in places.iter().enumerate() {
            assert!(norm(cross(got[&n], *place)) < 1e-13, "{n}: {:?}", got[&n]);
            assert!((norm(got[&n]) - 1.0).abs() < 1e-14);
        }
    }

    #[test]
    fn on_a_flat_face_the_directions_are_the_normal() {
        let flat = |x: f64, y: f64, factor: f64| Term {
            factor,
            place: [x, y, 0.0],
            normal: [0.0, 0.0, 1.0],
            follows: factor > 0.0,
        };
        let terms = [
            flat(0.25, 0.25, 1.0),
            flat(0.0, 0.0, -0.5),
            flat(1.0, 0.0, -0.25),
            flat(0.0, 1.0, -0.25),
        ];
        for m in directions(&terms, 0).unwrap() {
            assert!(norm(sub(m, [0.0, 0.0, 1.0])) < 1e-14, "{m:?}");
        }
    }
}
