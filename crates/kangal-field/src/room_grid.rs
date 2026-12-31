// SPDX-License-Identifier: AGPL-3.0-or-later
//! The inside of a flow on an even grid of points: what pictures cut open,
//! put arrows on and draw the lines of the flow through, also when the cells
//! it was computed in are gone (docs/design/flow-case.md).

/// Values at points `step` apart, the first at `origin`, running along x
/// first, then y, then z.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomGrid {
    /// mm.
    pub origin: [f64; 3],
    pub step: f64,
    pub count: [u32; 3],
    /// How deep a point lies in the fluid, mm; 0 on a wall, negative outside. What the other
    /// lists say of a point that is not in the fluid was not computed there.
    pub depth: Vec<f32>,
    /// m/s; 0 where there is no fluid.
    pub velocity: Vec<[f32; 3]>,
    /// Pa.
    pub pressure: Vec<f32>,
    /// K; empty without heat.
    pub temperature: Vec<f32>,
    /// The part that is a carried substance; empty without one.
    pub share: Vec<f32>,
    /// The speed over that of sound; empty unless a gas is pressed together.
    pub mach: Vec<f32>,
    /// The part that is fuel not burnt yet; empty where nothing burns.
    pub unburnt: Vec<f32>,
    /// How long ago the fluid came in, s; empty when not asked for.
    pub age: Vec<f32>,
    /// The mean vote of people, -3 cold to 3 hot; empty when nobody is asked.
    pub felt: Vec<f32>,
    /// The part of the mass that is each of the gases mixed in; empty without.
    pub gases: [Vec<f32>; 3],
}

/// The values of a [`RoomGrid`] at one place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoomPoint {
    pub depth: f64,
    /// How much of the values comes from points in the fluid: 0 to 1.
    pub fluid: f64,
    pub velocity: [f64; 3],
    pub pressure: f64,
    pub temperature: f64,
    pub share: f64,
    pub mach: f64,
    pub unburnt: f64,
    pub age: f64,
    pub felt: f64,
    pub gases: [f64; 3],
}

impl RoomPoint {
    pub fn speed(&self) -> f64 {
        self.velocity.iter().map(|v| v * v).sum::<f64>().sqrt()
    }
}

/// A line along the flow.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomLine {
    pub points: Vec<[f64; 3]>,
    /// m/s at each point.
    pub speed: Vec<f64>,
}

impl RoomGrid {
    pub fn len(&self) -> usize {
        self.count.iter().map(|n| *n as usize).product()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every list is as long as the grid, or empty where it may be.
    pub fn is_sound(&self) -> bool {
        let n = self.len();
        self.step > 0.0
            && self.depth.len() == n
            && self.velocity.len() == n
            && self.pressure.len() == n
            && [&self.temperature, &self.share, &self.mach, &self.unburnt]
                .into_iter()
                .chain([&self.age, &self.felt])
                .chain(&self.gases)
                .all(|l| l.is_empty() || l.len() == n)
    }

    pub fn number(&self, at: [u32; 3]) -> usize {
        let [nx, ny, _] = self.count.map(|n| n as usize);
        let [i, j, k] = at.map(|n| n as usize);
        i + nx * (j + ny * k)
    }

    /// Where the point `at` is, mm.
    pub fn place(&self, at: [u32; 3]) -> [f64; 3] {
        [0, 1, 2].map(|k| self.origin[k] + self.step * f64::from(at[k]))
    }

    /// The first and the last corner of the grid.
    pub fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        (
            self.origin,
            self.place(self.count.map(|n| n.saturating_sub(1))),
        )
    }

    /// The values at `p`, straight between the eight points around it. `None`
    /// outside the grid.
    ///
    /// Beside a wall only the points in the fluid count: between them and the wall their
    /// values are carried on, for what stands behind it says nothing. Outside the fluid,
    /// where `depth` is not positive, that is no computed value.
    pub fn at(&self, p: [f64; 3]) -> Option<RoomPoint> {
        if self.count.iter().any(|n| *n < 2) {
            return None;
        }
        let mut low = [0_u32; 3];
        let mut part = [0.0; 3];
        for k in 0..3 {
            let t = (p[k] - self.origin[k]) / self.step;
            let last = f64::from(self.count[k] - 1);
            // A place on the border may be off by a rounding.
            if !(-1e-9..=last + 1e-9).contains(&t) {
                return None;
            }
            let t = t.clamp(0.0, last);
            let cell = t.floor().min(last - 1.0);
            (low[k], part[k]) = (cell as u32, t - cell);
        }
        let mut out = RoomPoint::default();
        let mut corners = [(0, 0.0); 8];
        for (corner, place) in (0..8_u32).zip(&mut corners) {
            let side = [corner & 1, corner >> 1 & 1, corner >> 2 & 1];
            let weight: f64 = (0..3)
                .map(|k| match side[k] {
                    0 => 1.0 - part[k],
                    _ => part[k],
                })
                .product();
            let i = self.number([0, 1, 2].map(|k| low[k] + side[k]));
            out.depth += weight * f64::from(self.depth[i]);
            *place = (i, weight);
        }
        let wet = |i: usize| self.depth[i] > 0.0;
        let fluid: f64 = corners.iter().filter(|c| wet(c.0)).map(|c| c.1).sum();
        out.fluid = fluid;
        for (i, weight) in corners {
            let weight = match fluid > 0.0 {
                true if wet(i) => weight / fluid,
                true => continue,
                false => weight,
            };
            out.pressure += weight * f64::from(self.pressure[i]);
            for (sum, v) in out.velocity.iter_mut().zip(self.velocity[i]) {
                *sum += weight * f64::from(v);
            }
            let known = |of: &[f32]| of.get(i).copied().map_or(0.0, f64::from);
            out.temperature += weight * known(&self.temperature);
            out.share += weight * known(&self.share);
            out.mach += weight * known(&self.mach);
            out.unburnt += weight * known(&self.unburnt);
            out.age += weight * known(&self.age);
            out.felt += weight * known(&self.felt);
            for (sum, own) in out.gases.iter_mut().zip(&self.gases) {
                *sum += weight * known(own);
            }
        }
        Some(out)
    }

    /// The largest speed at a point in the fluid, m/s.
    pub fn fastest(&self) -> f64 {
        let speed = |v: &[f32; 3]| v.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>();
        let inside = self.depth.iter().zip(&self.velocity);
        let squares = inside.filter(|(d, _)| **d > 0.0).map(|(_, v)| speed(v));
        squares.fold(0.0, f64::max).sqrt()
    }

    /// The line the fluid follows through `start`, against the flow and along
    /// it, until it leaves the fluid or hardly moves.
    pub fn line(&self, start: [f64; 3]) -> RoomLine {
        let slow = 1e-3 * self.fastest();
        let mut back = self.half_line(start, -1.0, slow);
        let along = self.half_line(start, 1.0, slow);
        back.points.reverse();
        back.speed.reverse();
        // Both begin at the start.
        back.points.pop();
        back.speed.pop();
        back.points.extend(along.points);
        back.speed.extend(along.speed);
        back
    }

    fn half_line(&self, start: [f64; 3], sign: f64, slow: f64) -> RoomLine {
        /// Steps of half a grid step.
        const MOST: usize = 4000;
        let mut out = RoomLine::default();
        let inside = |p| self.at(p).filter(|v| v.depth > 0.0 && v.speed() > slow);
        let mut p = start;
        for _ in 0..MOST {
            let Some(here) = inside(p) else { break };
            out.points.push(p);
            out.speed.push(here.speed());
            let go = |from: [f64; 3], v: RoomPoint, far: f64| {
                let speed = v.speed();
                [0, 1, 2].map(|k| from[k] + sign * far * v.velocity[k] / speed)
            };
            // Fourth order (Runge-Kutta), so a line that closes stays closed
            // over many turns. Beside the fluid the last direction holds.
            let h = 0.5 * self.step;
            let first = inside(go(p, here, 0.5 * h)).unwrap_or(here);
            let second = inside(go(p, first, 0.5 * h)).unwrap_or(first);
            let last = inside(go(p, second, h)).unwrap_or(second);
            let ends = [(here, 1.0), (first, 2.0), (second, 2.0), (last, 1.0)];
            for (v, weight) in ends {
                p = go(p, v, h * weight / 6.0);
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "room_grid_tests.rs"]
mod tests;
