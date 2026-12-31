// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of the coarsest cells along x, y and z. They run through the
//! planes of openings that lie square to an axis, so those are met exactly.

use super::bend::Bend;
use crate::region::{Around, Fineness, Opening, Room, Walls};
use crate::FlowError;
use glam::DVec3;

#[derive(Clone, Debug)]
pub(super) struct Lines {
    pub at: [Vec<f64>; 3],
    /// Directions along which cells are never halved.
    pub keep: [bool; 3],
    /// Directions along which the last cell is the neighbour of the first.
    pub repeats: [bool; 3],
    /// The lines run around an axis.
    pub bend: Option<Bend>,
}

impl Lines {
    pub fn new(walls: &dyn Walls, room: &Room, fine: &Fineness) -> Result<Lines, FlowError> {
        if !(fine.size.is_finite() && fine.size.min_element() > 0.0) {
            return Err(FlowError::BadInput("the size of the cells"));
        }
        let (low, high, openings, beyond) = match room {
            Room::Around(a) => return Lines::around(a, fine),
            Room::Box {
                low,
                high,
                openings,
                ..
            } => (*low, *high, openings, 0.0),
            // One cell more on every side: what gets there has leaked.
            Room::Inside(openings) => {
                let (low, high) = walls.bounds();
                (low, high, openings, 1.0)
            }
        };
        if !(low.is_finite() && high.is_finite() && (high - low).min_element() > 0.0) {
            return Err(FlowError::BadInput("the size of the region"));
        }
        let mut cells = (high - low) / fine.size;
        if let Some(s) = fine.slab {
            if !(s.axis < 3 && s.high > s.low && s.low.is_finite() && s.high.is_finite()) {
                return Err(FlowError::BadInput("the slab of a flat room"));
            }
            cells[s.axis] = 1.0;
        }
        let cells = cells.element_product();
        if cells > 1e3 * fine.allowed as f64 {
            return Err(FlowError::TooManyCells {
                allowed: fine.allowed,
            });
        }
        let at = [0, 1, 2].map(|axis| {
            if let Some(s) = fine.slab.filter(|s| s.axis == axis) {
                return vec![s.low, s.high];
            }
            let size = fine.size[axis];
            let planes = (openings.iter())
                .filter(|o| square_to(o, DVec3::AXES[axis]))
                .map(|o| o.through[axis]);
            let mut out = row([low[axis], high[axis]], size, planes);
            if beyond > 0.0 {
                out.insert(0, low[axis] - size * beyond);
                out.push(high[axis] + size * beyond);
            }
            out
        });
        Ok(Lines {
            at,
            keep: [0, 1, 2].map(|k| fine.keep[k] || fine.slab.is_some_and(|s| s.axis == k)),
            repeats: match room {
                Room::Box { repeats, .. } => *repeats,
                _ => [false; 3],
            },
            bend: None,
        })
    }

    fn around(a: &Around, fine: &Fineness) -> Result<Lines, FlowError> {
        let [inner, outer] = a.radius;
        let sound = inner > 0.0
            && outer > inner
            && outer.is_finite()
            && a.along[1] > a.along[0]
            && a.angle > 0.0
            && a.angle < std::f64::consts::PI
            && a.axis.length() > 0.0;
        if !sound {
            return Err(FlowError::BadInput("the size of the part of a ring"));
        }
        if fine.solid || fine.slab.is_some() {
            return Err(FlowError::BadInput(
                "the solid or a slab of a part of a ring",
            ));
        }
        let axis = a.axis.normalize();
        let planes = (a.openings.iter())
            .filter(|o| square_to(o, axis))
            .map(|o| (o.through - a.through).dot(axis));
        // An even number around, so that both halves of a passage get the same cells: see
        // `cutting`.
        let pairs = (0.5 * a.angle * outer / fine.size.y).round().max(1.0);
        let step = 0.5 * a.angle / pairs * (1.0 + 1e-9);
        let mut at = [
            row(a.radius, fine.size.x, [].into_iter()),
            row([0.0, a.angle], step, [].into_iter()),
            row(a.along, fine.size.z, planes),
        ];
        if a.inside {
            // One cell more outwards and at both ends: what gets there has leaked.
            at[0].push(outer + fine.size.x);
            at[2].insert(0, a.along[0] - fine.size.z);
            at[2].push(a.along[1] + fine.size.z);
        }
        Ok(Lines {
            at,
            keep: fine.keep,
            repeats: [false, true, false],
            bend: Some(Bend::new(a)),
        })
    }

    pub fn count(&self, axis: usize) -> u32 {
        self.at[axis].len() as u32 - 1
    }

    /// How many cells of this level stand in a coarsest one along the axis.
    pub fn parts(&self, axis: usize, level: u32) -> u32 {
        if self.keep[axis] {
            1
        } else {
            1 << level
        }
    }

    /// The place of a line between cells of this level.
    pub fn place(&self, axis: usize, level: u32, i: u32) -> f64 {
        let parts = self.parts(axis, level);
        let (whole, part) = ((i / parts) as usize, i % parts);
        let at = &self.at[axis];
        if part == 0 {
            return at[whole];
        }
        at[whole] + (at[whole + 1] - at[whole]) * f64::from(part) / f64::from(parts)
    }

    /// The middle and the size of a cell, m.
    pub fn extent(&self, level: u32, i: [u32; 3]) -> (DVec3, DVec3) {
        let ends = |far: u32| {
            let of = |k: usize| self.place(k, level, i[k] + far);
            DVec3::new(of(0), of(1), of(2))
        };
        let (low, high) = (ends(0), ends(1));
        let (middle, size) = (low + (high - low) * 0.5, high - low);
        match self.bend {
            None => (middle, size),
            Some(b) => (b.room(middle), b.size(middle, size)),
        }
    }

    pub fn point(&self, level: u32, i: [u32; 3]) -> DVec3 {
        let of = |k: usize| self.place(k, level, i[k]);
        let p = DVec3::new(of(0), of(1), of(2));
        self.bend.map_or(p, |b| b.room(p))
    }
}

fn square_to(o: &Opening, axis: DVec3) -> bool {
    o.outward.dot(axis).abs() > 1.0 - 1e-9
}

/// Lines about `size` apart, from the first to the last and through the planes
/// between.
fn row([first, last]: [f64; 2], size: f64, planes: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut fixed: Vec<f64> = planes
        .chain([first, last])
        .filter(|x| (first..=last).contains(x))
        .collect();
    fixed.sort_by(f64::total_cmp);
    // Planes closer than half a cell cannot both have a line.
    fixed.dedup_by(|b, a| *b - *a < 0.5 * size && *b < last);
    // Several openings may lie in the plane of the end: none of them makes a row of no
    // thickness there.
    while fixed.len() > 2 && fixed[fixed.len() - 1] - fixed[fixed.len() - 2] < 0.5 * size {
        fixed.remove(fixed.len() - 2);
    }
    let mut out = vec![first];
    for pair in fixed.windows(2) {
        let n = ((pair[1] - pair[0]) / size).round().max(1.0) as usize;
        out.extend((1..=n).map(|i| {
            let t = i as f64 / n as f64;
            pair[0] * (1.0 - t) + pair[1] * t
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::row;

    #[test]
    fn planes_at_the_ends_make_no_row_without_thickness() {
        let planes = [4.0, 0.0, 4.0, 4.0, 2.2, 0.0, 3.9];
        let out = row([0.0, 4.0], 1.0, planes.into_iter());
        assert_eq!(out.len(), 5, "{out:?}");
        assert!(out.windows(2).all(|p| p[1] - p[0] > 0.8), "{out:?}");
        assert!(out.contains(&2.2) && out[4] == 4.0);
    }
}
