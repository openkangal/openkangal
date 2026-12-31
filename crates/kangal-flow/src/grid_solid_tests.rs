// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cells of a solid whose walls are about as thick as they are.

use super::build;

use crate::{Fineness, Nearest, Opening, Room, Walls};
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

/// A block with a round bore along z; the outside is face 0, the bore 1.
struct Bored {
    low: DVec3,
    high: DVec3,
    radius: f64,
}

impl Bored {
    fn axis(&self) -> DVec3 {
        (0.5 * (self.low + self.high)).with_z(0.0)
    }

    fn ends(&self) -> [Opening; 2] {
        [(0, self.low.z, -1.0), (1, self.high.z, 1.0)].map(|(id, z, way)| {
            let through = self.axis().with_z(z);
            let at =
                |i: i32| DVec2::from_angle(TAU * f64::from(i) / 64.0).extend(0.0) * self.radius;
            Opening {
                id,
                through,
                outward: DVec3::Z * way,
                rim: vec![(0..64).map(|i| through + at(i)).collect()],
            }
        })
    }
}

impl Walls for Bored {
    fn nearest(&self, p: DVec3) -> Nearest {
        let on = p.clamp(self.low, self.high);
        let out = (p - self.axis()).with_z(0.0);
        let bore = self.axis() + out.normalize_or(DVec3::X) * self.radius;
        let point = if out.length() < self.radius {
            bore.with_z(on.z)
        } else {
            on
        };
        if point != p {
            return Nearest {
                distance: p.distance(point),
                point,
                face: u32::from(out.length() < self.radius),
            };
        }
        let mut best = Nearest {
            distance: self.radius - out.length(),
            point: bore.with_z(p.z),
            face: 1,
        };
        for (axis, end) in (0..3).flat_map(|a| [(a, self.low), (a, self.high)]) {
            let deep = (p[axis] - end[axis]).abs();
            if -deep > best.distance {
                let mut point = p;
                point[axis] = end[axis];
                best = Nearest {
                    distance: -deep,
                    point,
                    face: 0,
                };
            }
        }
        best
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        (self.low, self.high)
    }
}

/// Millimetres, as the parts of a study are, with skins on the lines of the cells and
/// beside them, near the origin and far from it.
fn sweep(radius: f64, look: &dyn Fn(&Bored, Fineness) -> Result<(), String>) {
    let far = DVec3::new(97.3, -41.0, 12.7);
    let mut refused = Vec::new();
    for i in 0..60 {
        let size = 1e-3 * (2.0 + 0.137 * f64::from(i));
        for shift in [DVec3::ZERO, DVec3::new(0.31, 1.13, -0.47), far, far * 10.0] {
            let low = 1e-3 * shift;
            let walls = Bored {
                low,
                high: low + DVec3::new(0.02, 0.02, 0.06),
                radius,
            };
            let coarse = u32::from(size > 4.5e-3);
            for at_walls in coarse..coarse + 2 {
                let fine = Fineness {
                    solid: true,
                    at_walls,
                    ..Fineness::even(size)
                };
                if let Err(e) = look(&walls, fine) {
                    refused.push(format!("{size:.6} {shift} {at_walls}: {e}"));
                }
            }
        }
    }
    let n = refused.len();
    assert!(n == 0, "{n} refused\n{}", refused.join("\n"));
}

fn built(walls: &Bored, room: Room, fine: &Fineness) -> Result<(f64, f64), String> {
    let r = build(walls, &room, fine, &|| false).map_err(|e| format!("{e:?}"))?;
    let (fluid, solid) = r.mesh.volume.split_at(r.mesh.fluid);
    let cell = fine.size.element_product() / 8f64.powi(fine.at_walls as i32);
    // One that is hardly there takes any temperature.
    match solid.iter().find(|v| **v < 1e-12 * cell) {
        Some(v) => Err(format!("a cell of {v:e}")),
        None => Ok((fluid.iter().sum(), solid.iter().sum())),
    }
}

/// The fluid in the bore and the heat in the block.
#[test]
fn a_bored_block_closes_whatever_the_cells() {
    sweep(5e-3, &|walls, fine| {
        let (_, solid) = built(walls, Room::Inside(walls.ends().to_vec()), &fine)?;
        let share = solid / (2.4e-5 - PI * 2.5e-5 * 0.06);
        let near = (share - 1.0).abs() < 0.15;
        near.then_some(()).ok_or(format!("{share} of the block"))
    });
}

/// The same in a box full of fluid, its walls thinner than most cells.
#[test]
fn a_thin_bored_block_closes_whatever_the_cells() {
    sweep(8.5e-3, &|walls, fine| {
        let gap = DVec3::splat(0.013);
        let (low, high) = (walls.low - gap, walls.high + gap);
        let room = Room::Box {
            low,
            high,
            openings: Vec::new(),
            repeats: [false; 3],
        };
        let (fluid, solid) = built(walls, room, &fine)?;
        let share = (fluid + solid) / (high - low).element_product();
        let all = (share - 1.0).abs() < 1e-9;
        all.then_some(()).ok_or(format!("{share} of the box"))
    });
}
