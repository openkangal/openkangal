// SPDX-License-Identifier: AGPL-3.0-or-later
//! What one row of blades hands to the next: means over the turn, level by level from
//! the inside to the outside. The next row does not see single wakes, as if they had
//! mixed in the gap.

use super::outline::Way;
use glam::DVec3;
use kangal_field::larger;
use kangal_flow::{Flow, Gas, GasFlow, Mesh, Place};

/// Levels from the inside to the outside.
const LEVELS: usize = 15;
/// Of the way it goes at least this part leads on, so that the next row can take it.
const ONWARD: f64 = 0.1;

/// The means at one level. Pressures count as those of the flow they come from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Level {
    pub pressure: f64,
    pub total_pressure: f64,
    /// K, brought to rest; 0 in a liquid.
    pub total_temperature: f64,
    /// Along the way, away from the axis, and around it by the right hand, m/s.
    pub speed: DVec3,
}

impl Level {
    fn mixed(self, other: Level, part: f64) -> Level {
        let of = |a: f64, b: f64| a + (b - a) * part;
        Level {
            pressure: of(self.pressure, other.pressure),
            total_pressure: of(self.total_pressure, other.total_pressure),
            total_temperature: of(self.total_temperature, other.total_temperature),
            speed: self.speed.lerp(other.speed, part),
        }
    }

    /// The direction it goes in, never back.
    fn way(&self) -> DVec3 {
        let v = self.speed;
        let across = (v.y * v.y + v.z * v.z).sqrt();
        DVec3::new(v.x.max(ONWARD * across).max(f64::MIN_POSITIVE), v.y, v.z).normalize()
    }
}

/// The ring between two radii, m, that a level is told of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Height {
    pub inner: f64,
    pub outer: f64,
}

impl Height {
    /// Of the pieces of the boundary at `place`.
    pub fn of(mesh: &Mesh, way: &Way, place: Place) -> Height {
        let mut out = Height {
            inner: f64::INFINITY,
            outer: 0.0,
        };
        for b in mesh.bounds.iter().filter(|b| b.place == place) {
            let [_, r] = way.flat(mesh.bound_centre(b));
            let half = 0.5 * b.area.length().sqrt();
            out.inner = out.inner.min((r - half).max(0.0));
            out.outer = out.outer.max(r + half);
        }
        out
    }

    /// 0 inside to 1 outside.
    fn part(&self, r: f64) -> f64 {
        ((r - self.inner) / (self.outer - self.inner).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0)
    }

    fn at(&self, level: usize) -> f64 {
        self.inner + (self.outer - self.inner) * (level as f64 + 0.5) / LEVELS as f64
    }
}

/// The means over the turn from the inside to the outside, evenly over the height.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Spread {
    levels: Vec<Level>,
    /// Radius times speed around, m²/s, the mean over all that passes; `None` where the levels
    /// were told and not read from a flow.
    turning: Option<f64>,
}

/// A flow to read means from.
pub(super) enum Found {
    Liquid(Flow, f64),
    Gas(GasFlow, Gas),
}

impl Found {
    fn velocity(&self, cell: usize) -> DVec3 {
        match self {
            Found::Liquid(f, _) => f.velocity[cell],
            Found::Gas(f, _) => f.velocity[cell],
        }
    }

    /// Density, pressure, total pressure, total temperature.
    fn state(&self, cell: usize) -> [f64; 4] {
        let square = self.velocity(cell).length_squared();
        match self {
            Found::Liquid(f, density) => {
                let p = f.pressure[cell];
                [*density, p, p + 0.5 * density * square, 0.0]
            }
            Found::Gas(f, gas) => {
                let (p, t) = (f.pressure[cell], f.temperature[cell]);
                let rest = gas.at_enthalpy(gas.enthalpy(t) + 0.5 * square);
                [f.density[cell], p, p * gas.pressed_by(t, rest), rest]
            }
        }
    }

    pub fn start(&self) -> kangal_flow::Start {
        match self {
            Found::Liquid(f, _) => f.as_start(),
            Found::Gas(f, _) => f.as_start(),
        }
    }

    /// kg/s that pass `place` into the room.
    pub fn enters(&self, place: Place) -> f64 {
        match self {
            Found::Liquid(f, density) => f.opening(place).map_or(0.0, |o| o.volume_flow * density),
            Found::Gas(f, _) => f.opening(place).map_or(0.0, |o| o.mass_flow),
        }
    }
}

impl Spread {
    pub fn even(level: Level) -> Spread {
        Spread {
            levels: vec![level; LEVELS],
            turning: None,
        }
    }

    /// Over the pieces at `place`: the pressure by their area, all else by what passes
    /// them outwards. Where nothing goes out at a level, that beside it counts.
    ///
    /// The speed along the way is what passes over the whole area, wakes and all. Its mean by
    /// what passes is larger behind blades with wakes; the next row, which gets no more than
    /// this one lets go, then got too little swirl by as much (docs/design/blade-passage.md).
    pub fn read(found: &Found, mesh: &Mesh, way: &Way, place: Place) -> Spread {
        let height = Height::of(mesh, way, place);
        let mut areas = [0.0; LEVELS];
        let mut masses = [0.0; LEVELS];
        // What would pass at 1 m/s.
        let mut whole = [0.0; LEVELS];
        // All that passes, and its moment about the axis; what comes back is taken off.
        let (mut passes, mut turns) = (0.0, 0.0);
        let mut sums = [Level::default(); LEVELS];
        for b in mesh.bounds.iter().filter(|b| b.place == place) {
            let c = b.cell as usize;
            let out = mesh.bound_centre(b) - way.through;
            let out = out - way.on * out.dot(way.on);
            let k = ((height.part(out.length()) * LEVELS as f64) as usize).min(LEVELS - 1);
            let u = found.velocity(c);
            let [density, p, total, warm] = found.state(c);
            let area = b.area.length();
            areas[k] += area;
            sums[k].pressure += area * p;
            let mass = density * u.dot(b.area).max(0.0);
            masses[k] += mass;
            whole[k] += density * area;
            let radius = out.length();
            let out = out.normalize_or(way.zero);
            let speed = DVec3::new(u.dot(way.on), u.dot(out), u.dot(way.on.cross(out)));
            let net = density * u.dot(b.area);
            passes += net;
            turns += net * radius * speed.z;
            sums[k].total_pressure += mass * total;
            sums[k].total_temperature += mass * warm;
            sums[k].speed += speed * mass;
        }
        for (k, s) in sums.iter_mut().enumerate() {
            s.pressure /= areas[k].max(f64::MIN_POSITIVE);
            let mass = masses[k].max(f64::MIN_POSITIVE);
            s.total_pressure /= mass;
            s.total_temperature /= mass;
            s.speed /= mass;
            s.speed.x = masses[k] / whole[k].max(f64::MIN_POSITIVE);
        }
        let near = |known: &[f64; LEVELS], k: usize| {
            let least = 1e-9 * known.iter().fold(0.0, |a: f64, b| a.max(*b));
            (0..LEVELS)
                .filter(|i| known[*i] > least)
                .min_by_key(|i| i.abs_diff(k))
                .unwrap_or(k)
        };
        let levels = (0..LEVELS).map(|k| Level {
            pressure: sums[near(&areas, k)].pressure,
            ..sums[near(&masses, k)]
        });
        Spread {
            levels: levels.collect(),
            turning: (passes > 0.0).then(|| turns / passes),
        }
    }

    /// Radius times speed around, m²/s, of all that passes.
    pub fn turning(&self) -> Option<f64> {
        self.turning
    }

    /// Of all levels alike.
    pub fn mean(&self) -> Level {
        let mut out = self.levels[0];
        for (k, l) in self.levels.iter().enumerate().skip(1) {
            out = out.mixed(*l, 1.0 / (k as f64 + 1.0));
        }
        out
    }

    /// The means at a part of the height, 0 inside to 1 outside.
    fn at(&self, part: f64) -> Level {
        let t = (part * LEVELS as f64 - 0.5).clamp(0.0, LEVELS as f64 - 1.0);
        let k = (t as usize).min(LEVELS - 2);
        self.levels[k].mixed(self.levels[k + 1], t - k as f64)
    }

    /// Goes a part of the way to `new`; tells how far off it was: the largest change of a
    /// pressure, Pa.
    pub fn follow(&mut self, new: &Spread, part: f64) -> f64 {
        let mut most: f64 = 0.0;
        for (a, b) in self.levels.iter_mut().zip(&new.levels) {
            most = larger(most, (b.pressure - a.pressure).abs());
            most = larger(most, (b.total_pressure - a.total_pressure).abs());
            *a = a.mixed(*b, part);
        }
        self.turning = match (self.turning, new.turning) {
            (Some(a), Some(b)) => Some(a + (b - a) * part),
            (_, new) => new,
        };
        most
    }

    /// The pressure that holds the swirl of `self` in a ring where nothing goes out or in:
    /// it rises outwards by density times the square of the speed around over the
    /// radius. `mean`: that over the area. `density`: by level.
    pub fn held(&self, height: Height, density: impl Fn(&Level) -> f64, mean: f64) -> Spread {
        let step = (height.outer - height.inner) / LEVELS as f64;
        let mut p = 0.0;
        let mut before = 0.0;
        let mut out = self.clone();
        for (k, l) in out.levels.iter_mut().enumerate() {
            let r = height.at(k);
            let rises = density(l) * l.speed.z * l.speed.z / r.max(f64::MIN_POSITIVE);
            if k > 0 {
                p += 0.5 * (before + rises) * step;
            }
            before = rises;
            l.pressure = p;
        }
        let area: f64 = (0..LEVELS).map(|k| height.at(k)).sum();
        let whole: f64 = (out.levels.iter().enumerate())
            .map(|(k, l)| l.pressure * height.at(k))
            .sum();
        for l in &mut out.levels {
            l.pressure += mean - whole / area;
        }
        out
    }

    /// The speed with which `flow`, m³/s, of a liquid comes in at `place`. Whatever the levels
    /// lost, as much comes as the row before let go, and with the same moment about the axis:
    /// what the blades of the next row take up hangs on it. The moment that is missing is added
    /// as one more turning of the whole, which leaves the profile as it is.
    pub fn comes_in(
        &self,
        mesh: &Mesh,
        way: Way,
        place: Place,
        flow: f64,
    ) -> impl Fn(DVec3) -> DVec3 + Send + Sync + 'static {
        let by = self.by_place(way, Height::of(mesh, &way, place));
        let (mut through, mut turns, mut squares) = (0.0, 0.0, 0.0);
        for b in mesh.bounds.iter().filter(|b| b.place == place) {
            let at = mesh.bound_centre(b);
            let (speed, radius) = (by(at).speed, way.flat(at)[1]);
            let passes = -turned(&way, at, speed).dot(b.area);
            through += passes;
            turns += passes * radius * speed.z;
            squares += passes * radius * radius;
        }
        let part = if through > 0.0 { flow / through } else { 1.0 };
        let spin = match self.turning {
            Some(wanted) if squares > 0.0 => (wanted * through - turns) / squares,
            _ => 0.0,
        };
        move |p| {
            let speed = by(p).speed;
            let around = speed.z + spin * way.flat(p)[1];
            turned(&way, p, DVec3::new(speed.x * part, speed.y * part, around))
        }
    }

    /// The means by the place, in a ring that may be another one than they were read in:
    /// parts of the height stand for each other.
    pub fn by_place(
        &self,
        way: Way,
        height: Height,
    ) -> impl Fn(DVec3) -> Level + Send + Sync + 'static {
        let own = self.clone();
        move |p| own.at(height.part(way.flat(p)[1]))
    }
}

/// `speed`, told along, away and around, as a vector at `p`; `None` for its direction.
pub(super) fn turned(way: &Way, p: DVec3, speed: DVec3) -> DVec3 {
    let out = p - way.through;
    let out = (out - way.on * out.dot(way.on)).normalize_or(way.zero);
    way.on * speed.x + out * speed.y + way.on.cross(out) * speed.z
}

/// The direction in which `level` goes on at `p`.
pub(super) fn direction(way: &Way, p: DVec3, level: &Level) -> DVec3 {
    turned(way, p, level.way())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way() -> Way {
        Way {
            through: DVec3::ZERO,
            on: DVec3::Z,
            zero: DVec3::X,
            quarter: DVec3::Y,
            pitch: 0.5,
        }
    }

    /// A swirl with the same moment everywhere, w r = 2: the pressure rises by
    /// ρ w²/2 from the inside less that outside.
    #[test]
    fn the_pressure_holds_the_swirl() {
        let height = Height {
            inner: 0.5,
            outer: 1.0,
        };
        let mut s = Spread::even(Level::default());
        for (k, l) in s.levels.iter_mut().enumerate() {
            l.speed.z = 2.0 / height.at(k);
        }
        let held = s.held(height, |_| 3.0, 7.0);
        let (a, b) = (height.at(0), height.at(LEVELS - 1));
        let rises = 1.5 * 4.0 * (1.0 / (a * a) - 1.0 / (b * b));
        let found = held.levels[LEVELS - 1].pressure - held.levels[0].pressure;
        assert!((found / rises - 1.0).abs() < 0.01, "{found} {rises}");
        let mean: f64 = (0..LEVELS)
            .map(|k| held.levels[k].pressure * height.at(k))
            .sum::<f64>()
            / (0..LEVELS).map(|k| height.at(k)).sum::<f64>();
        assert!((mean - 7.0).abs() < 1e-9);
    }

    /// Behind a row half of each turn is a wake that stands still, and the rest goes on at
    /// 2 m/s with the swirl of a wheel of 30 rad/s: 1 m/s pass the area, with the moment of the
    /// wheel in every kg. The next row, in other cells, gets both whole. With the mean of the
    /// speed by what passes, 2 m/s, it got half of the moment.
    #[test]
    fn the_next_row_gets_all_the_moment() {
        let ring = |around: usize, high: usize| {
            kangal_flow::blocks([high, around, 2], [false; 3], |p| {
                let (r, a) = (0.01 + 0.02 * p.x, 0.5 * p.y);
                DVec3::new(r * a.cos(), r * a.sin(), 0.01 * p.z)
            })
        };
        let (before, behind) = (ring(8, 40), ring(5, 17));
        let half = |p: &DVec3| (p.y.atan2(p.x) / 0.125) as usize % 2 == 0;
        let one = |p: &DVec3| match half(p) {
            true => DVec3::Z * 2.0 + DVec3::Z.cross(*p) * 30.0,
            false => DVec3::ZERO,
        };
        let flow = Flow {
            velocity: before.centre.iter().map(one).collect(),
            pressure: vec![0.0; before.fluid],
            ..Flow::default()
        };
        let found = Found::Liquid(flow, 1000.0);
        let way = way();
        let s = Spread::read(&found, &before, &way, Place::Side(5));
        assert!(s.levels.iter().all(|l| (l.speed.x - 1.0).abs() < 1e-9));
        // The mean of r² in the ring.
        let known = 30.0 * 0.5 * (0.01f64.powi(2) + 0.03f64.powi(2));
        assert!((s.turning.unwrap() / known - 1.0).abs() < 5e-3);
        let area = 0.25 * (0.03f64.powi(2) - 0.01f64.powi(2));
        let comes = s.comes_in(&behind, way, Place::Side(4), area);
        let (mut passes, mut turns) = (0.0, 0.0);
        for b in behind.bounds.iter().filter(|b| b.place == Place::Side(4)) {
            let at = behind.bound_centre(b);
            let own = -comes(at).dot(b.area);
            passes += own;
            turns += own * DVec3::Z.dot(at.cross(comes(at)));
        }
        assert!((passes / area - 1.0).abs() < 1e-9);
        assert!((turns / area / s.turning.unwrap() - 1.0).abs() < 1e-9);
        // What a study tells is not touched.
        let told = Spread::even(Level {
            speed: DVec3::new(1.0, 0.0, 0.5),
            ..Level::default()
        });
        let at = DVec3::X * 0.02;
        let speed = told.comes_in(&behind, way, Place::Side(4), area)(at);
        assert!(
            (speed - DVec3::new(0.0, 0.5, 1.0)).length() < 0.01,
            "{speed}"
        );
    }

    #[test]
    fn levels_are_read_by_the_part_of_the_height() {
        let mut s = Spread::even(Level::default());
        for (k, l) in s.levels.iter_mut().enumerate() {
            l.pressure = k as f64 + 0.5;
        }
        let narrow = Height {
            inner: 1.0,
            outer: 2.0,
        };
        let by = s.by_place(way(), narrow);
        let at = by(DVec3::new(0.0, 1.5, 9.0)).pressure;
        assert!((at - 0.5 * LEVELS as f64).abs() < 1e-9, "{at}");
        assert_eq!(by(DVec3::X * 3.0).pressure, LEVELS as f64 - 0.5);
        let mut other = Spread::even(Level::default());
        assert!((other.follow(&s, 0.5) - (LEVELS as f64 - 0.5)).abs() < 1e-12);
        assert_eq!(other.levels[3].pressure, 1.75);
    }

    #[test]
    fn what_goes_back_is_sent_on() {
        let back = Level {
            speed: DVec3::new(-3.0, 0.0, 4.0),
            ..Level::default()
        };
        let at = DVec3::X * 2.0;
        let d = direction(&way(), at, &back);
        assert!(d.z > 0.05 && d.y > 0.9 && (d.length() - 1.0).abs() < 1e-12);
    }
}
