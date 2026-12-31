// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a rotor is made of.

use crate::{Housing, RotorError};

/// A shaft with discs on bearings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rotor {
    /// Places along the axis, rising: ends of the pieces of the shaft, discs
    /// and bearings. Long pieces should be divided: two stations between
    /// neighbouring bearings or discs give the first modes well.
    pub stations: Vec<f64>,
    pub shaft: Vec<ShaftPiece>,
    pub discs: Vec<Disc>,
    pub bearings: Vec<Bearing>,
    /// What the bearings stand on; `None`: it does not move.
    pub housing: Option<Housing>,
    /// Leaves out that a shaft also gives way in shear (the theory of
    /// Rayleigh instead of Timoshenko); for comparisons only.
    pub without_shear: bool,
}

/// A round, hollow or full piece between station `gap` and the next one. More
/// than one may lie over each other: a sleeve on a shaft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaftPiece {
    pub gap: usize,
    /// Diameters.
    pub outer: f64,
    pub inner: f64,
    pub young: f64,
    pub poisson: f64,
    pub density: f64,
    /// The damping of the material as a time: stress = E (strain + this times
    /// its change). It turns with the shaft, so above the first critical speed
    /// it drives the whirling. 0: none.
    pub loss_time: f64,
}

/// A rigid wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub station: usize,
    pub mass: f64,
    /// Moment of inertia about the axis.
    pub polar: f64,
    /// About a line across it through its centre.
    pub diametral: f64,
}

/// A bearing at rest: it pushes the shaft back by its stiffness and damping.
#[derive(Clone, Debug, PartialEq)]
pub struct Bearing {
    pub station: usize,
    /// By rising speed; between two points it changes evenly, beyond them it
    /// stays. One point: the same at all speeds.
    pub points: Vec<BearingPoint>,
}

/// Force on the bearing in `x` and `y` (rows) for a displacement or a speed in
/// `x` and `y` (columns).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BearingPoint {
    pub speed: f64,
    pub stiffness: [[f64; 2]; 2],
    pub damping: [[f64; 2]; 2],
    /// Stiffness against tilting, the same both ways.
    pub tilting: f64,
}

impl Bearing {
    /// The same in all directions and at all speeds.
    pub fn even(station: usize, stiffness: f64, damping: f64) -> Bearing {
        let both = |v: f64| [[v, 0.0], [0.0, v]];
        Bearing {
            station,
            points: vec![BearingPoint {
                stiffness: both(stiffness),
                damping: both(damping),
                ..BearingPoint::default()
            }],
        }
    }

    pub(crate) fn at(&self, speed: f64) -> BearingPoint {
        let next = self.points.partition_point(|p| p.speed <= speed);
        let (Some(a), Some(b)) = (
            next.checked_sub(1).map(|i| self.points[i]),
            self.points.get(next),
        ) else {
            return self.points[next.min(self.points.len() - 1)];
        };
        let part = (speed - a.speed) / (b.speed - a.speed);
        let mix = |a: f64, b: f64| a + part * (b - a);
        let both = |a: [[f64; 2]; 2], b: [[f64; 2]; 2]| {
            [0, 1].map(|i| [0, 1].map(|j| mix(a[i][j], b[i][j])))
        };
        BearingPoint {
            speed,
            stiffness: both(a.stiffness, b.stiffness),
            damping: both(a.damping, b.damping),
            tilting: mix(a.tilting, b.tilting),
        }
    }

    fn is_usable(&self) -> bool {
        let sound = |p: &BearingPoint| {
            let all = p.stiffness.iter().chain(&p.damping).flatten();
            all.chain([&p.speed, &p.tilting]).all(|v| v.is_finite()) && p.tilting >= 0.0
        };
        let rising = self.points.windows(2).all(|w| w[1].speed > w[0].speed);
        !self.points.is_empty() && rising && self.points.iter().all(sound)
    }
}

impl Rotor {
    pub(crate) fn check(&self) -> Result<(), RotorError> {
        let count = self.stations.len();
        let rising = self.stations.windows(2).all(|w| w[1] > w[0]);
        if count < 2 || !rising || !self.stations.iter().all(|z| z.is_finite()) {
            return Err(RotorError::BadValue("the places of the stations"));
        }
        let positive = |v: f64| v > 0.0 && v.is_finite();
        for p in &self.shaft {
            if p.gap + 1 >= count {
                return Err(RotorError::NoSuchStation(p.gap + 1));
            }
            let round = p.inner >= 0.0 && p.outer > p.inner && p.outer.is_finite();
            let sound = positive(p.young) && positive(p.density);
            let elastic = p.poisson > -1.0 && p.poisson < 0.5;
            if !(round && sound && elastic && p.loss_time >= 0.0 && p.loss_time.is_finite()) {
                return Err(RotorError::BadValue("a piece of the shaft"));
            }
        }
        if let Some(gap) = (0..count - 1).find(|g| !self.shaft.iter().any(|p| p.gap == *g)) {
            return Err(RotorError::Gap(gap));
        }
        for d in &self.discs {
            if d.station >= count {
                return Err(RotorError::NoSuchStation(d.station));
            }
            let all = [d.mass, d.polar, d.diametral];
            if !all.iter().all(|v| *v >= 0.0 && v.is_finite()) {
                return Err(RotorError::BadValue("a disc"));
            }
        }
        for b in &self.bearings {
            if b.station >= count {
                return Err(RotorError::NoSuchStation(b.station));
            }
            if !b.is_usable() {
                return Err(RotorError::BadValue("a bearing"));
            }
        }
        if let Some(h) = &self.housing {
            h.check(self.bearings.len())?;
        }
        Ok(())
    }

    /// The mass of shaft and discs, and the place of its centre on the axis.
    pub fn mass(&self) -> (f64, f64) {
        let shaft = self.shaft.iter().map(|p| {
            let (a, b) = (self.stations[p.gap], self.stations[p.gap + 1]);
            (p.density * p.area() * (b - a), 0.5 * (a + b))
        });
        let discs = self
            .discs
            .iter()
            .map(|d| (d.mass, self.stations[d.station]));
        let (mass, first) = shaft
            .chain(discs)
            .fold((0.0, 0.0), |s, (m, z)| (s.0 + m, s.1 + m * z));
        (mass, first / mass)
    }
}

impl ShaftPiece {
    pub(crate) fn area(&self) -> f64 {
        std::f64::consts::PI / 4.0 * (self.outer.powi(2) - self.inner.powi(2))
    }

    /// The second moment of area about a line across the axis.
    pub(crate) fn second_moment(&self) -> f64 {
        std::f64::consts::PI / 64.0 * (self.outer.powi(4) - self.inner.powi(4))
    }

    /// The part of the area that carries the shear. G. R. Cowper, Journal of
    /// Applied Mechanics 33 (1966), a hollow round section.
    pub(crate) fn shear_part(&self) -> f64 {
        let (nu, m) = (self.poisson, self.inner / self.outer);
        let ring = (1.0 + m * m).powi(2);
        6.0 * (1.0 + nu) * ring / ((7.0 + 6.0 * nu) * ring + (20.0 + 12.0 * nu) * m * m)
    }
}

/// How far the centre of mass may be off the axis for a balance quality grade
/// (ISO 21940-11): grade over speed. A grade in mm/s, such as 2.5 for a
/// turbine, and a speed in rad/s give mm.
pub fn permitted_offset(grade: f64, speed: f64) -> f64 {
    grade / speed
}
