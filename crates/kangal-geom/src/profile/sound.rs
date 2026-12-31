// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether areas can bound a solid: outlines that cross no outline and not
//! themselves, holes inside, every hole apart from the others
//! (docs/design/profiles.md). [`super::regions`] makes no others; areas put
//! together by hand may be anything.

use super::areas::{Cut, SAME};
use super::part::{parts_of, Part};
use super::{Loop, LoopKind, Region, Seg};
use glam::DVec2;

/// Why an area bounds no solid, and a place where it is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProfileFault {
    /// A coordinate is not a number, or an outline bounds nothing.
    Empty,
    /// An outline runs the wrong way round: outer ones run counter-clockwise,
    /// holes clockwise.
    Turned { at: DVec2 },
    /// An outline crosses itself or another one, or runs along another one.
    Crossed { at: DVec2 },
    /// A hole does not lie in the outer outline, or lies in another hole.
    HoleOutside { at: DVec2 },
}

impl std::fmt::Display for ProfileFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (what, p) = match self {
            ProfileFault::Empty => return write!(f, "an outline bounds nothing"),
            ProfileFault::Turned { at } => ("an outline runs the wrong way round", at),
            ProfileFault::Crossed { at } => ("outlines cross or run along each other", at),
            ProfileFault::HoleOutside { at } => ("a hole lies outside the outline", at),
        };
        write!(f, "{what} (at {:.3}, {:.3})", p.x, p.y)
    }
}

/// How far off another outline a place must be to tell its side: the strokes
/// a spline is followed with stray by less.
const CLEAR: f64 = 1e-3;

/// Whether every one of `regions` bounds a solid.
pub fn check(regions: &[Region]) -> Result<(), ProfileFault> {
    regions.iter().try_for_each(one)
}

fn one(region: &Region) -> Result<(), ProfileFault> {
    let loops: Vec<Loop> = std::iter::once(&region.outer)
        .chain(&region.holes)
        .cloned()
        .collect();
    for l in &loops {
        plain(l)?;
    }
    let cut = Cut::new(&loops);
    for &(l, m) in &cut.meet {
        if l == m {
            simple(&cut, l)?;
        }
    }
    for (k, l) in loops.iter().enumerate() {
        let area = l.exact_area();
        if l.kind == LoopKind::Chain && (area > 0.0) != (k == 0) {
            return Err(ProfileFault::Turned { at: l.points[0] });
        }
    }
    let alone: Vec<Cut> = loops.iter().map(Cut::alone).collect();
    for l in 0..loops.len() {
        for m in 0..loops.len() {
            // Outer outlines need nothing of the holes: a hole that reaches
            // out of one crosses it or lies outside.
            if l == 0 || l == m {
                continue;
            }
            let within = m == 0;
            if !cut.meet.contains(&(l.min(m), l.max(m))) {
                let far = farthest(&loops[l], &cut.whole[m]);
                if far.0 > CLEAR && (alone[m].winding(0, far.1) != 0) != within {
                    return Err(ProfileFault::HoleOutside { at: far.1 });
                }
                continue;
            }
            for (off, p) in cut.middles(l, m) {
                if off <= SAME {
                    return Err(ProfileFault::Crossed { at: p });
                }
                if off > CLEAR && (cut.winding(m, p) != 0) != within {
                    return Err(ProfileFault::Crossed { at: p });
                }
            }
        }
    }
    Ok(())
}

/// The corner or middle of an edge of `l` farthest from the edges `other`.
fn farthest(l: &Loop, other: &[Part]) -> (f64, DVec2) {
    let places = parts_of(l).into_iter().flat_map(|e| [e.a, e.at(0.5)]);
    places
        .map(|p| {
            let off = other.iter().map(|e| e.distance(p));
            (off.fold(f64::INFINITY, f64::min), p)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .expect("an outline has corners")
}

/// Numbers, an area, and neighbours that share their corners and no more.
fn plain(l: &Loop) -> Result<(), ProfileFault> {
    if let LoopKind::Circle { center, radius } = l.kind {
        return match center.is_finite() && radius.is_finite() && radius > 0.0 {
            true => Ok(()),
            false => Err(ProfileFault::Empty),
        };
    }
    let n = l.points.len();
    if n == 0 || l.segs.len() != n || l.points.iter().any(|p| !p.is_finite()) {
        return Err(ProfileFault::Empty);
    }
    let edges = parts_of(l);
    for i in 0..n {
        let (p, q) = (&edges[i], &edges[(i + 1) % n]);
        if n == 1 || n == 2 && i == 1 {
            break;
        }
        // Two splines are left to who drew them: telling costs too much for
        // the teeth of a gear.
        if let (Seg::Spline { .. }, Seg::Spline { .. }) = (&p.seg, &q.seg) {
            continue;
        }
        let shared = |c: DVec2| c.distance(p.b) <= SAME || n == 2 && c.distance(p.a) <= SAME;
        for c in p.contacts(q, SAME) {
            // Between the corner and the place both must have parted: a line
            // that leaves an arc along it meets it nowhere else.
            let halfway = p.at(0.5 * (1.0 + p.nearest(c)));
            if !shared(c) && q.distance(halfway) > SAME {
                return Err(ProfileFault::Crossed { at: c });
            }
        }
    }
    if l.exact_area().is_finite() {
        Ok(())
    } else {
        Err(ProfileFault::Empty)
    }
}

/// Whether loop `l`, which meets itself, only touches itself: then every edge
/// has the inside on one side and the outside on the other.
fn simple(cut: &Cut, l: usize) -> Result<(), ProfileFault> {
    let own: Vec<Part> = (cut.pieces.iter())
        .filter(|p| p.0 == l)
        .map(|p| p.1.clone())
        .collect();
    let boxes: Vec<(DVec2, DVec2)> = own.iter().map(Part::bounds).collect();
    let mut turn = None;
    for (k, p) in own.iter().enumerate() {
        let (m, left) = p.beside(k, &own, &boxes);
        let sides = [cut.winding(l, m + left), cut.winding(l, m - left)];
        let way = match sides {
            [s, 0] if s.abs() == 1 => [s, 0],
            [0, s] if s.abs() == 1 => [0, s],
            _ => return Err(ProfileFault::Crossed { at: m }),
        };
        if *turn.get_or_insert(way) != way {
            return Err(ProfileFault::Crossed { at: m });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{find_loops, regions, Curve2};

    fn chain(points: &[[f64; 2]]) -> Loop {
        Loop {
            points: points.iter().map(|p| DVec2::from_array(*p)).collect(),
            kind: LoopKind::Chain,
            src: (0..points.len()).collect(),
            segs: vec![Seg::Line; points.len()],
        }
    }

    fn square(x: f64, y: f64, a: f64) -> Loop {
        chain(&[[x, y], [x + a, y], [x + a, y + a], [x, y + a]])
    }

    fn found(outer: Loop, holes: Vec<Loop>) -> Result<(), ProfileFault> {
        check(&[Region { outer, holes }])
    }

    #[test]
    fn outlines_that_cross_themselves_are_told() {
        let bow = chain(&[[0.0, 0.0], [4.0, 0.0], [0.0, 4.0], [4.0, 4.0]]);
        assert!(matches!(
            found(bow, Vec::new()),
            Err(ProfileFault::Crossed { .. })
        ));
        // One lobe greater than the other: it has an area.
        let uneven = chain(&[[0.0, 0.0], [9.0, 0.0], [1.0, 4.0], [4.0, 4.0]]);
        assert!(matches!(
            found(uneven, Vec::new()),
            Err(ProfileFault::Crossed { .. })
        ));
        assert_eq!(found(square(0.0, 0.0, 4.0), Vec::new()), Ok(()));
    }

    #[test]
    fn holes_must_lie_inside_and_apart() {
        let outer = || square(0.0, 0.0, 10.0);
        let hole = |x, y, a| square(x, y, a).reversed();
        assert_eq!(
            found(outer(), vec![hole(1.0, 1.0, 2.0), hole(5.0, 5.0, 2.0)]),
            Ok(())
        );
        let outside = found(outer(), vec![hole(20.0, 1.0, 2.0)]);
        assert!(matches!(outside, Err(ProfileFault::HoleOutside { .. })));
        let across = found(outer(), vec![hole(9.0, 1.0, 2.0)]);
        assert!(matches!(across, Err(ProfileFault::Crossed { .. })));
        let nested = found(outer(), vec![hole(1.0, 1.0, 6.0), hole(2.0, 2.0, 2.0)]);
        assert!(matches!(nested, Err(ProfileFault::HoleOutside { .. })));
        let turned = found(outer(), vec![square(1.0, 1.0, 2.0)]);
        assert!(matches!(turned, Err(ProfileFault::Turned { .. })));
    }

    /// Round outlines and half round ones hold every hole within them, also
    /// one exactly level with their middle or on the chord of an arc.
    #[test]
    fn holes_level_with_the_middle_of_a_round_outline_are_inside() {
        let round = |center: DVec2, radius: f64| {
            let curves = [Curve2::Circle { center, radius }];
            find_loops(&curves, 1e-6).remove(0)
        };
        let places = |k: usize| DVec2::from_angle(k as f64 * std::f64::consts::FRAC_PI_4);
        for middle in [DVec2::ZERO, DVec2::new(31.7, -4.3)] {
            let outer = round(middle, 80.0);
            for k in 0..8 {
                // Exactly on the axes: no sine or cosine of a right angle.
                let way = places(k);
                let way = DVec2::select(way.abs().cmplt(DVec2::splat(1e-9)), DVec2::ZERO, way);
                let hole = round(middle + 60.0 * way, 6.5).reversed();
                let bore = round(middle, 30.0).reversed();
                assert_eq!(found(outer.clone(), vec![bore, hole]), Ok(()), "{k}");
                let away = round(middle + 100.0 * way, 6.5).reversed();
                let refused = found(outer.clone(), vec![away]);
                assert!(
                    matches!(refused, Err(ProfileFault::HoleOutside { .. })),
                    "{k}: {refused:?}"
                );
            }
        }
        // Two half circles, their chord level, upright and slanted.
        for k in 0..8 {
            let arc = |a: DVec2, b: DVec2| Curve2::Arc {
                center: DVec2::ZERO,
                start: a,
                end: b,
            };
            let (a, b) = (80.0 * places(k), -80.0 * places(k));
            let outer = find_loops(&[arc(a, b), arc(b, a)], 1e-6).remove(0);
            let hole = round(0.5 * a, 6.5).reversed();
            assert_eq!(found(outer, vec![hole]), Ok(()), "{k}");
        }
    }

    /// Rounded corners, a circle and a hole that touches the outline at a
    /// point are fine as `regions` makes them.
    #[test]
    fn areas_of_drawn_curves_are_sound() {
        let line = |a: [f64; 2], b: [f64; 2]| Curve2::Line {
            a: DVec2::from_array(a),
            b: DVec2::from_array(b),
        };
        let mut curves = vec![
            line([0.0, 0.0], [30.0, 0.0]),
            line([30.0, 0.0], [30.0, 20.0]),
            line([30.0, 20.0], [0.0, 20.0]),
            line([0.0, 20.0], [0.0, 0.0]),
        ];
        for (x, r) in [(8.0, 3.0), (20.0, 5.0)] {
            curves.push(Curve2::Circle {
                center: DVec2::new(x, 10.0),
                radius: r,
            });
        }
        let made = regions(&find_loops(&curves, 1e-6));
        assert_eq!(check(&made), Ok(()));
        curves.push(Curve2::Circle {
            center: DVec2::new(27.0, 15.0),
            radius: 5.0,
        });
        assert_eq!(check(&regions(&find_loops(&curves, 1e-6))), Ok(()));
    }
}
