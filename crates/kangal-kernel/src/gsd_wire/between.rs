// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of a run of curves between two points
//! (docs/design/surface-options.md §15).

use super::corner::chains;
use super::GsdWireError;
use crate::tol;
use crate::wireframe::Piece;
use glam::DVec3;

/// A place on a run: the piece, the parameter on it.
type Place = (usize, f64);

/// Of the runs `pieces` make, the one the points lie nearest to, cut at
/// their feet on it. An open run with two points keeps what lies between
/// them; with one, what comes before it (`other`: after it). A closed run
/// takes two points and keeps the way from the first to the second in its
/// own sense (`other`: on from the second to the first).
pub fn between(
    pieces: &[Piece],
    points: &[DVec3],
    other: bool,
) -> Result<Vec<Piece>, GsdWireError> {
    let near = |run: &[Piece]| -> f64 { points.iter().map(|&p| foot(run, p).1).sum() };
    let run = chains(pieces)
        .into_iter()
        .min_by(|a, b| near(a).total_cmp(&near(b)))
        .ok_or(GsdWireError::Empty)?;
    let end = (run.len() - 1, run[run.len() - 1].1[1]);
    let first = (0, run[0].1[0]);
    let at = |(k, t): Place| run[k].0.eval(t);
    let closed = at(first).distance(at(end)) <= 10.0 * tol::LINEAR;
    let mut feet: Vec<Place> = points.iter().map(|&p| foot(&run, p).0).collect();
    let ways: Vec<[Place; 2]> = match (closed, feet.as_mut_slice()) {
        (_, []) => vec![[first, end]],
        (false, [a]) if other => vec![[*a, end]],
        (false, [a]) => vec![[first, *a]],
        (false, [a, b]) => {
            if ahead(*b, *a) {
                std::mem::swap(a, b);
            }
            vec![[*a, *b]]
        }
        (true, [a, b]) => {
            if other {
                std::mem::swap(a, b);
            }
            if ahead(*a, *b) {
                vec![[*a, *b]]
            } else {
                vec![[*a, end], [first, *b]]
            }
        }
        (true, [_]) => return Err(GsdWireError::BadValue("a closed curve takes two points")),
        _ => return Err(GsdWireError::BadValue("more than two points")),
    };
    let mut out = Vec::new();
    for [from, to] in ways {
        for k in from.0..=to.0 {
            let (curve, [mut a, mut b]) = run[k].clone();
            if k == from.0 {
                a = from.1;
            }
            if k == to.0 {
                b = to.1;
            }
            if curve.eval(a).distance(curve.eval(b)) > tol::LINEAR || b - a > run_half(&run[k]) {
                out.push((curve, [a, b]));
            }
        }
    }
    if out.is_empty() {
        return Err(GsdWireError::NoResult);
    }
    Ok(out)
}

/// Half the parameters of a piece: what is longer is no empty rest, also
/// when its ends meet.
fn run_half((_, [a, b]): &Piece) -> f64 {
    0.5 * (b - a)
}

fn ahead(a: Place, b: Place) -> bool {
    a.0 < b.0 || (a.0 == b.0 && a.1 < b.1)
}

/// The place of the run nearest to `p` and its distance.
fn foot(run: &[Piece], p: DVec3) -> (Place, f64) {
    let feet = run.iter().enumerate().map(|(k, (c, [a, b]))| {
        let t = c.project_in(p, *a, *b);
        ((k, t), c.eval(t).distance(p))
    });
    feet.min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or(((0, 0.0), f64::INFINITY))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{Curve, Line};
    use crate::wireframe::length;

    /// The sides of a rectangle of 40 by 20, one of them drawn backwards.
    fn rectangle() -> Vec<Piece> {
        let corners = [[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]];
        let at = |k: usize| DVec3::new(corners[k % 4][0], corners[k % 4][1], 0.0);
        let side = |(a, b): (usize, usize)| {
            let way = at(b) - at(a);
            let line = Line {
                origin: at(a),
                dir: way.normalize(),
            };
            (Curve::Line(line), [0.0, way.length()])
        };
        [(0, 1), (2, 1), (2, 3), (3, 0)].map(side).to_vec()
    }

    fn long(pieces: &[Piece]) -> f64 {
        pieces.iter().map(|(c, [a, b])| length(c, *a, *b)).sum()
    }

    #[test]
    fn a_rim_is_cut_at_two_points_either_way_round() {
        let rim = rectangle();
        // From the middle of the bottom to the middle of the top.
        let ends = [DVec3::new(20.0, 0.0, 0.0), DVec3::new(20.0, 20.0, 0.0)];
        let one = between(&rim, &ends, false).unwrap();
        let two = between(&rim, &ends, true).unwrap();
        assert_eq!((one.len(), two.len()), (3, 3));
        assert!((long(&one) - 60.0).abs() < 1e-9 && (long(&two) - 60.0).abs() < 1e-9);
        // The two ways part the rim: one runs over x = 40, the other x = 0.
        let furthest = |w: &[Piece]| {
            (w.iter()).fold(0.0f64, |m, (c, [a, b])| {
                m.max(c.eval(*a).x).max(c.eval(*b).x)
            })
        };
        assert!((furthest(&one) - furthest(&two)).abs() > 19.0);
        // Two points on one side: the short bit, and all the rest.
        let ends = [DVec3::new(10.0, 0.0, 0.0), DVec3::new(15.0, 0.0, 0.0)];
        let mut both = [false, true].map(|o| long(&between(&rim, &ends, o).unwrap()));
        both.sort_by(f64::total_cmp);
        assert!((both[0] - 5.0).abs() < 1e-9 && (both[1] - 115.0).abs() < 1e-9);
    }

    #[test]
    fn an_open_run_and_the_nearest_of_two_rims() {
        let rim = rectangle();
        let open = &rim[..3];
        let p = DVec3::new(40.0, 5.0, 0.0);
        let parts = [false, true].map(|o| long(&between(open, &[p], o).unwrap()));
        assert!((parts[0] + parts[1] - 100.0).abs() < 1e-9);
        // A second rim 100 up is left alone.
        let up = DVec3::Z * 100.0;
        let mut two = rim.clone();
        two.extend(rim.iter().map(|(c, r)| match c {
            Curve::Line(l) => {
                let origin = l.origin + up;
                (Curve::Line(Line { origin, ..*l }), *r)
            }
            _ => unreachable!(),
        }));
        let ends = [DVec3::new(10.0, 0.0, 99.0), DVec3::new(15.0, 0.0, 99.0)];
        let kept = between(&two, &ends, false).unwrap();
        assert!(kept.iter().all(|(c, [a, _])| c.eval(*a).z > 99.0));
        assert!(between(&rim, &[p], false).is_err());
    }
}
