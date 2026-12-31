// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which small motions of a part its datums take away
//! (docs/design/part-notes.md, "What datums hold"). A motion is a turn `w`
//! and a shift `v`: a point `p` moves by `v + w x p`. Each datum gives rows
//! that must be zero; how many motions are gone is the rank of the rows.

use glam::DVec3;

/// What a datum or a tolerance zone is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Element {
    Plane { at: DVec3, normal: DVec3 },
    Axis { at: DVec3, along: DVec3 },
    Point(DVec3),
}

/// Three numbers of the turn, three of the shift.
type Row = [f64; 6];

/// Rows shorter than this hold nothing: faces a hair out of parallel do not
/// make a datum of their own.
const TOLERANCE: f64 = 1e-6;

fn row(turn: DVec3, shift: DVec3) -> Row {
    [turn.x, turn.y, turn.z, shift.x, shift.y, shift.z]
}

impl Element {
    fn direction(&self) -> Option<DVec3> {
        match self {
            Element::Plane { normal: d, .. } | Element::Axis { along: d, .. } => d.try_normalize(),
            Element::Point(_) => None,
        }
    }

    /// The turns that would tilt it.
    fn tilts(&self) -> Vec<Row> {
        let Some(d) = self.direction() else {
            return Vec::new();
        };
        let (a, b) = d.any_orthonormal_pair();
        vec![row(a, DVec3::ZERO), row(b, DVec3::ZERO)]
    }

    /// The motions that would shift it, with lengths measured in `size`.
    fn shifts(&self, size: f64) -> Vec<Row> {
        let held = |p: DVec3, d: DVec3| row(p.cross(d) / size, d);
        match *self {
            Element::Plane { at, normal } => {
                let n = normal.try_normalize();
                n.map(|n| held(at, n)).into_iter().collect()
            }
            Element::Axis { at, along } => match along.try_normalize() {
                Some(d) => {
                    let (a, b) = d.any_orthonormal_pair();
                    vec![held(at, a), held(at, b)]
                }
                None => Vec::new(),
            },
            Element::Point(p) => DVec3::AXES.map(|d| held(p, d)).to_vec(),
        }
    }

    fn rows(&self, size: f64) -> Vec<Row> {
        let mut rows = self.tilts();
        rows.extend(self.shifts(size));
        rows
    }
}

/// How many of `rows` say something the others do not.
fn rank(rows: &[Row]) -> usize {
    let mut rows = rows.to_vec();
    let mut rank = 0;
    for column in 0..6 {
        let biggest = |a: &usize, b: &usize| {
            let of = |i: usize| f64::abs(rows[i][column]);
            of(*a).total_cmp(&of(*b))
        };
        let Some(pivot) = (rank..rows.len()).max_by(biggest) else {
            break;
        };
        if rows[pivot][column].abs() <= TOLERANCE {
            continue;
        }
        rows.swap(rank, pivot);
        let top = rows[rank];
        for r in rows.iter_mut().skip(rank + 1) {
            let k = r[column] / top[column];
            for (x, t) in r.iter_mut().zip(top) {
                *x -= k * t;
            }
        }
        rank += 1;
    }
    rank
}

/// How many motions each datum takes away that the ones before it left. A
/// common datum is one with several elements. `size`: of the part, mm.
pub fn taken(datums: &[Vec<Element>], size: f64) -> Vec<usize> {
    let size = size.max(TOLERANCE);
    let mut rows = Vec::new();
    let mut before = 0;
    let mut out = Vec::new();
    for datum in datums {
        rows.extend(datum.iter().flat_map(|e| e.rows(size)));
        let now = rank(&rows);
        out.push(now - before);
        before = now;
    }
    out
}

/// What of a tolerance zone the datums have to hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Its direction.
    Direction,
    /// Where it is.
    Place,
    /// It lies on the axis of a datum.
    SameAxis,
}

/// Do `datums` hold `zone`: does every motion they leave leave it as it is?
pub fn holds(datums: &[Element], zone: &Element, what: Hold, size: f64) -> bool {
    let size = size.max(TOLERANCE);
    let rows: Vec<Row> = datums.iter().flat_map(|e| e.rows(size)).collect();
    let mut with = rows.clone();
    with.extend(match what {
        Hold::Direction => zone.tilts(),
        _ => zone.rows(size),
    });
    rank(&with) == rank(&rows) && (what != Hold::SameAxis || on_an_axis(datums, zone, size))
}

fn on_an_axis(datums: &[Element], zone: &Element, size: f64) -> bool {
    let at = match *zone {
        Element::Axis { at, .. } | Element::Point(at) | Element::Plane { at, .. } => at,
    };
    datums.iter().any(|d| {
        let Element::Axis { at: p, along } = *d else {
            return false;
        };
        let Some(along) = along.try_normalize() else {
            return false;
        };
        let off = (at - p).cross(along).length() / size;
        let tilt = zone.direction().map_or(0.0, |z| z.cross(along).length());
        off < TOLERANCE && tilt < TOLERANCE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: f64 = 100.0;

    fn plane(at: DVec3, normal: DVec3) -> Element {
        Element::Plane { at, normal }
    }

    fn axis(x: f64, y: f64) -> Element {
        Element::Axis {
            at: DVec3::new(x, y, 0.0),
            along: DVec3::Z,
        }
    }

    /// The underside, the left side and the front of a plate, and its bore.
    fn datums() -> [Element; 4] {
        [
            plane(DVec3::ZERO, -DVec3::Z),
            plane(DVec3::ZERO, -DVec3::X),
            plane(DVec3::ZERO, -DVec3::Y),
            axis(30.0, 30.0),
        ]
    }

    #[test]
    fn three_square_planes_take_three_two_and_one() {
        let [a, b, c, d] = datums();
        let of = |all: &[Element]| {
            let each: Vec<Vec<Element>> = all.iter().map(|e| vec![*e]).collect();
            taken(&each, SIZE)
        };
        assert_eq!(of(&[a, b, c]), [3, 2, 1]);
        assert_eq!(of(&[a, d]), [3, 2]);
        assert_eq!(of(&[a, d, b]), [3, 2, 1]);
        // A face parallel to the first adds nothing, also when it is a hair
        // out of parallel.
        let top = plane(DVec3::Z * 10.0, DVec3::new(0.0, 1e-9, 1.0));
        assert_eq!(of(&[a, top]), [3, 0]);
        assert_eq!(of(&[Element::Point(DVec3::ONE)]), [3]);
        // Two bores as one common datum: one axis less a shift along.
        let both = vec![axis(0.0, 0.0), axis(50.0, 0.0)];
        assert_eq!(taken(&[both], SIZE), [5]);
    }

    #[test]
    fn a_hole_is_held_by_enough_datums() {
        let [a, b, c, d] = datums();
        let hole = axis(70.0, 20.0);
        let place = |by: &[Element]| holds(by, &hole, Hold::Place, SIZE);
        assert!(!place(&[a]));
        assert!(!place(&[a, b]));
        assert!(place(&[a, b, c]));
        // It can still turn about the bore.
        assert!(!place(&[a, d]));
        assert!(holds(&[d], &axis(30.0, 30.0), Hold::SameAxis, SIZE));
        assert!(!holds(&[d], &hole, Hold::SameAxis, SIZE));
        assert!(holds(&[a], &hole, Hold::Direction, SIZE));
        assert!(!holds(&[b], &hole, Hold::Direction, SIZE));
    }
}
