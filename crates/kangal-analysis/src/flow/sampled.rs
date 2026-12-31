// SPDX-License-Identifier: AGPL-3.0-or-later
//! A computed flow on an even grid of points ([`RoomGrid`]).

use super::PER_MM;
use glam::{DMat3, DVec3};
use kangal_field::RoomGrid;
use kangal_flow::{Flow, Gas, Mesh, Opening, Reader, Walls};

/// Points this many steps outside still get a depth and a pressure, so that the wall
/// can be found between them.
const BESIDE: f64 = 1.8;
/// A point nearer to a wall than this part of a step is on it: rounding must not make one
/// side of a round bore fluid and the other not.
const ON: f64 = 1e-4;

/// What the grid is read from.
pub(super) struct Sampling<'a> {
    pub mesh: &'a Mesh,
    pub flow: &'a Flow,
    pub walls: &'a dyn Walls,
    pub openings: &'a [Opening],
    /// What is added to the temperatures to make them absolute.
    pub zero: f64,
    /// With it the speed over that of sound is told too.
    /// Its pressures count from this one, Pa.
    pub gas: Option<(Gas, f64)>,
    /// How people feel in each cell; empty: nobody is asked.
    pub felt: &'a [f64],
    /// The mesh is one part of a ring that stands for all of it.
    pub turned: Option<Turned<'a>>,
}

/// How places all around are read from one part of a ring.
pub(super) struct Turned<'a> {
    /// The place in the first part, and the turn that leads back from there.
    pub first: &'a dyn Fn(DVec3) -> (DVec3, DMat3),
    /// The speed of who looks at the flow, by place; it is taken away.
    pub seen_from: &'a dyn Fn(DVec3) -> DVec3,
}

impl Sampling<'_> {
    /// The grid over the box from `low` to `high`, m, with points no nearer than
    /// `least` m, and no more than `most` of them.
    pub fn grid(&self, low: DVec3, high: DVec3, least: f64, most: f64) -> RoomGrid {
        let size = high - low;
        let step = least.max((size.element_product() / most).cbrt());
        let count = (size / step).ceil().max(DVec3::ONE) + 1.0;
        // The points reach over the box on both sides alike.
        let origin = low - 0.5 * ((count - 1.0) * step - size);
        let mut out = RoomGrid {
            origin: (origin / PER_MM).to_array(),
            step: step / PER_MM,
            count: count.to_array().map(|n| n as u32),
            ..RoomGrid::default()
        };
        let reader = Reader::new(self.mesh);
        let warm = !self.flow.temperature.is_empty();
        let [nx, ny, nz] = out.count;
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let place = DVec3::from_array(out.place([i, j, k])) * PER_MM;
                    let own = self.turned.as_ref().map(|t| (t.first)(place));
                    let (p, back) = own.unwrap_or((place, DMat3::IDENTITY));
                    let depth = self.depth(&reader, p, step);
                    let depth = if depth.abs() < ON * step { 0.0 } else { depth };
                    out.depth.push((depth / PER_MM) as f32);
                    let around = (depth > -BESIDE * step).then(|| reader.around(p));
                    let number = |of: &[f64], zero: f64| {
                        let own = around.as_ref().map(|a| a.number(of) + zero);
                        own.unwrap_or(0.0) as f32
                    };
                    out.pressure.push(number(&self.flow.pressure, 0.0));
                    if warm {
                        let own = number(&self.flow.temperature, self.zero);
                        out.temperature.push(own);
                    }
                    if !self.flow.substance.is_empty() {
                        out.share.push(number(&self.flow.substance, 0.0));
                    }
                    if let Some(b) = &self.flow.burnt {
                        out.unburnt.push(number(&b.unburnt, 0.0));
                    }
                    if !self.flow.age.is_empty() {
                        out.age.push(number(&self.flow.age, 0.0));
                    }
                    if !self.felt.is_empty() {
                        out.felt.push(number(self.felt, 0.0));
                    }
                    for (list, own) in out.gases.iter_mut().zip(&self.flow.gases) {
                        list.push(number(own, 0.0));
                    }
                    // Nothing moves in the wall.
                    let velocity = around.as_ref().filter(|_| depth > 0.0);
                    let velocity = velocity.map(|a| {
                        let from = self.turned.as_ref();
                        let moves = from.map_or(DVec3::ZERO, |t| (t.seen_from)(place));
                        back * a.vector(&self.flow.velocity) - moves
                    });
                    if let Some((gas, around)) = &self.gas {
                        let kelvin = f64::from(number(&self.flow.temperature, self.zero));
                        let speed = velocity.map_or(0.0, DVec3::length);
                        let pressed = f64::from(number(&self.flow.pressure, *around));
                        let mach = if kelvin > 0.0 && pressed > 0.0 {
                            speed / gas.sound_at(pressed, kelvin)
                        } else {
                            0.0
                        };
                        out.mach.push(mach as f32);
                    }
                    out.velocity
                        .push(velocity.unwrap_or(DVec3::ZERO).as_vec3().to_array());
                }
            }
        }
        out
    }

    /// How deep `p` lies in the region, m; negative outside of it.
    fn depth(&self, reader: &Reader, p: DVec3, step: f64) -> f64 {
        let to_wall = self.walls.nearest(p).distance;
        let closed = (self.openings.iter())
            .map(|o| self.within(o, p))
            .fold(to_wall, f64::min);
        if closed <= 0.0 {
            return closed.max(-10.0 * step);
        }
        // Fluid of another room, or the air around the part, has no cells.
        let known = reader
            .cell(p)
            .is_some_and(|(middle, size)| middle.distance(p) < 2.0 * size && self.sees(p, middle));
        if known {
            closed.min(1e3 * step)
        } else {
            -closed.min(10.0 * step)
        }
    }

    /// The way to the plane that closes an opening, for places before or behind it.
    fn within(&self, o: &Opening, p: DVec3) -> f64 {
        let beyond = (p - o.through).dot(o.outward);
        let aside = (p - o.through - o.outward * beyond).length();
        let reach = (o.rim.iter().flatten())
            .map(|r| r.distance(o.through))
            .fold(0.0, kangal_field::larger);
        if aside < 1.05 * reach && beyond.abs() < reach {
            -beyond
        } else {
            f64::INFINITY
        }
    }

    /// Is there no wall between two places near each other?
    fn sees(&self, a: DVec3, b: DVec3) -> bool {
        let free = |t: &f64| self.walls.nearest(a.lerp(b, *t)).distance > 0.0;
        [0.25, 0.5, 0.75].iter().all(free) && !self.openings.iter().any(|o| leads_by(o, a, b))
    }
}

/// Whether the way from `a`, beyond the plane of an opening, to `b` before it leads round the
/// rim: the air at the edge of a flange is no fluid.
fn leads_by(o: &Opening, a: DVec3, b: DVec3) -> bool {
    let [out, before] = [a, b].map(|p| (p - o.through).dot(o.outward));
    if out <= 0.0 || before > 0.0 {
        return false;
    }
    let met = a.lerp(b, out / (out - before));
    let reach = (o.rim.iter().flatten()).map(|r| r.distance(o.through));
    met.distance(o.through) < 1.5 * reach.fold(0.0, kangal_field::larger)
}
