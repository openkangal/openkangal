// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet part on its way from flat to folded: where each wall stands when
//! some of its bends are made and one of them is under the punch
//! (docs/design/manufacturability.md, "At the press").

use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;
use kangal_kernel::sheet::{BendRecord, BendSide, SheetPart};

/// A bend at some angle, seen from the wall it starts at.
struct Turning {
    /// The inner side in the middle of the bend: the tip of the punch.
    tip: DVec3,
    /// Along the sheet, square to the bend and to the punch; along the punch;
    /// along the bend.
    axes: [DVec3; 3],
    /// Where the wall behind it begins, as a frame: away from the bend, along
    /// it, through the sheet.
    behind: Frame,
}

#[derive(Clone, Copy)]
struct Frame {
    origin: DVec3,
    axes: [DVec3; 3],
}

impl Frame {
    #[cfg(test)]
    fn of(p: &Plane) -> Frame {
        Frame {
            origin: p.origin,
            axes: [p.x, p.y, p.normal()],
        }
    }

    fn local(&self, d: DVec3) -> DVec3 {
        DVec3::from(self.axes.map(|a| a.dot(d)))
    }

    fn global(&self, v: DVec3) -> DVec3 {
        self.axes[0] * v.x + self.axes[1] * v.y + self.axes[2] * v.z
    }

    /// `plane`, which stands so to this frame, as it stands to `now`.
    fn carried(&self, plane: &Plane, now: &Frame) -> Plane {
        Plane {
            origin: now.origin + now.global(self.local(plane.origin - self.origin)),
            x: now.global(self.local(plane.x)),
            y: now.global(self.local(plane.y)),
        }
    }
}

/// Bend `b` on `parent`, turned by `angle` so far; `flat`: how much of its
/// strip lies flat still, half of it on either side.
fn turning(parent: &Plane, b: &BendRecord, offset: f64, angle: f64, flat: f64) -> Turning {
    let [from, to] = b.edge_points;
    let along = (to - from).normalize_or_zero();
    // The bend turns out of the wall on the right of its edge.
    let out = DVec2::new(along.y, -along.x);
    let (s, e) = (
        parent.x * out.x + parent.y * out.y,
        parent.x * along.x + parent.y * along.y,
    );
    let n = parent.normal();
    let (sign, inner) = match b.side {
        BendSide::Positive => (1.0, offset + b.thickness),
        BendSide::Negative => (-1.0, offset),
    };
    let axis = inner + sign * b.radius;
    let start = parent.point(from, 0.0) + s * (0.5 * flat);
    let at = |turn: f64, r: f64| start + s * (r * turn.sin()) + n * (axis - sign * r * turn.cos());
    let away = |turn: f64| s * turn.cos() + n * (sign * turn.sin());
    // The fibre the planes of the walls lie in.
    let r = match b.side {
        BendSide::Positive => b.radius + offset + b.thickness,
        BendSide::Negative => b.radius - offset,
    };
    let half = 0.5 * angle;
    let x = away(angle);
    Turning {
        tip: at(half, b.radius),
        axes: [away(half), n * (sign * half.cos()) - s * half.sin(), e],
        behind: Frame {
            origin: at(angle, r) + x * (0.5 * flat),
            axes: [x, e, x.cross(e)],
        },
    }
}

/// The walls of a part folded so far.
pub struct Stage {
    pub planes: Vec<Plane>,
    /// The frame of the punch in the bend that is made.
    pub tip: DVec3,
    pub axes: [DVec3; 3],
}

/// Every wall with the bends of `made` done and those of `now` at `angle`, seen
/// from the punch in bend `under`, one of them; `None`: the records do not hang
/// together.
pub fn stage(
    sheet: &SheetPart,
    made: &[bool],
    now: &[usize],
    under: usize,
    angle: f64,
) -> Option<Stage> {
    let mut planes: Vec<Option<Plane>> = vec![None; sheet.walls.len()];
    *planes.first_mut()? = Some(sheet.walls[0].plane);
    let mut punch = None;
    let mut left: Vec<usize> = (0..sheet.bends.len()).collect();
    while !left.is_empty() {
        let before = left.len();
        left.retain(|i| {
            let b = &sheet.bends[*i];
            let Some(parent) = planes[b.parent] else {
                return true;
            };
            let turned = match (now.contains(i), made[*i]) {
                (true, _) => angle,
                (false, true) => b.angle,
                (false, false) => 0.0,
            };
            let flat = b.allowance() * (1.0 - turned / b.angle).max(0.0);
            // As the finished part has the wall behind the bend.
            let drawn = turning(&sheet.walls[b.parent].plane, b, sheet.offset, b.angle, 0.0);
            let there = turning(&parent, b, sheet.offset, turned, flat);
            if *i == under {
                punch = Some((there.tip, there.axes));
            }
            let own = &sheet.walls[b.child].plane;
            planes[b.child] = Some(drawn.behind.carried(own, &there.behind));
            false
        });
        if left.len() == before {
            return None;
        }
    }
    let (tip, axes) = punch?;
    Some(Stage {
        planes: planes.into_iter().collect::<Option<_>>()?,
        tip,
        axes,
    })
}

impl Stage {
    /// The outline of a wall in the middle of the sheet.
    pub fn middle(&self, sheet: &SheetPart, wall: usize) -> Vec<DVec3> {
        middle(sheet, wall, &self.planes[wall])
    }

    /// The outline of a wall at both of its sides, seen from the punch: across
    /// it, up along it, along the bend.
    pub fn outlines(&self, sheet: &SheetPart, wall: usize) -> [Vec<DVec3>; 2] {
        let ring = sheet.walls[wall].region.outer.outline();
        let plane = &self.planes[wall];
        [sheet.offset, sheet.offset + sheet.params.thickness].map(|height| {
            let seen = |p: &DVec2| {
                let d = plane.point(*p, height) - self.tip;
                DVec3::from(self.axes.map(|a| a.dot(d)))
            };
            ring.iter().map(seen).collect()
        })
    }
}

/// The outline of `wall`, standing in `plane`, in the middle of the sheet.
pub fn middle(sheet: &SheetPart, wall: usize, plane: &Plane) -> Vec<DVec3> {
    let ring = sheet.walls[wall].region.outer.outline();
    let up = sheet.offset + 0.5 * sheet.params.thickness;
    ring.iter().map(|p| plane.point(*p, up)).collect()
}

/// How many bends lie between a wall and the first one.
pub fn depth(sheet: &SheetPart, wall: usize) -> usize {
    let mut at = wall;
    for n in 0..=sheet.bends.len() {
        match sheet.bends.iter().find(|b| b.child == at) {
            Some(b) if at != 0 => at = b.parent,
            _ => return n,
        }
    }
    sheet.bends.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With all bends made the walls stand as they are drawn; `Frame` turns
    /// nothing over.
    #[test]
    fn a_frame_carries_a_plane_with_it() {
        let a = Frame::of(&Plane::XY);
        let turned = Plane {
            origin: DVec3::new(1.0, 2.0, 3.0),
            x: DVec3::Y,
            y: DVec3::Z,
        };
        let wall = Plane {
            origin: DVec3::new(5.0, 0.0, 1.0),
            x: DVec3::Z,
            y: DVec3::X,
        };
        let there = a.carried(&wall, &Frame::of(&turned));
        // x -> Y, y -> Z, z -> X.
        assert_eq!(there.origin, DVec3::new(2.0, 7.0, 3.0));
        assert_eq!((there.x, there.y), (DVec3::X, DVec3::Y));
    }
}
