// SPDX-License-Identifier: AGPL-3.0-or-later
//! `F = m g (c cos b + sin b) + 1/2 rho c_dA (v + w)² + (m + m_r) dv/dt`. In
//! a piece of the course the speed changes evenly, so its work is a sum of
//! powers of the speed at both ends.

use crate::VehicleError;

pub const GRAVITY: f64 = 9.806_65;

/// The force at a speed: `(rolling + slope) + by_speed v + by_square v²`, N.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Road {
    /// kg; with what turning parts add.
    pub mass: f64,
    /// N, only while it moves.
    pub rolling: f64,
    /// N; below 0 downhill.
    pub slope: f64,
    /// N s/m and N s²/m²: air, and what grows with the speed otherwise.
    pub by_speed: f64,
    pub by_square: f64,
    /// N: what the wind pushes at standstill.
    pub wind: f64,
}

/// J over a piece.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Work {
    /// At the wheels: driven, and what is braked, both 0 or more.
    pub drive: f64,
    pub brake: f64,
    pub rolling: f64,
    pub slope: f64,
    pub air: f64,
    /// Into the speed.
    pub moving: f64,
    /// m.
    pub way: f64,
}

/// Without drive until it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coasted {
    pub time: f64,
    pub way: f64,
}

impl Road {
    /// `mass` and `turning` kg, `angle` rad, `drag_area` m², `air` kg/m³, a
    /// head wind m/s.
    pub fn new(
        [mass, turning]: [f64; 2],
        rolling: f64,
        angle: f64,
        [drag_area, air]: [f64; 2],
        wind: f64,
    ) -> Road {
        let half = 0.5 * air * drag_area;
        Road {
            mass: mass + turning,
            rolling: mass * GRAVITY * rolling * angle.cos(),
            slope: mass * GRAVITY * angle.sin(),
            by_speed: 2.0 * half * wind,
            by_square: half,
            wind: half * wind * wind,
        }
    }

    pub fn check(&self) -> Result<(), VehicleError> {
        let all = [self.rolling, self.by_speed, self.by_square, self.wind];
        let is_good = self.mass > 0.0 && self.mass.is_finite() && self.slope.is_finite();
        match is_good && all.iter().all(|v| *v >= 0.0 && v.is_finite()) {
            true => Ok(()),
            false => VehicleError::told(
                "a vehicle has a mass above 0, and rolling, air and wind are 0 or more",
            ),
        }
    }

    /// N at `v` while the speed grows by `faster` m/s².
    pub fn force(&self, v: f64, faster: f64) -> f64 {
        let held = self.rolling + self.slope + self.wind;
        held + self.by_speed * v + self.by_square * v * v + self.mass * faster
    }

    /// The work of a part of a piece in which the force keeps its sign.
    fn part(&self, [v, w]: [f64; 2], dt: f64) -> Work {
        let way = 0.5 * (v + w) * dt;
        let squares = (v * v + v * w + w * w) / 3.0 * dt;
        let cubes = (v + w) * (v * v + w * w) / 4.0 * dt;
        let mut out = Work {
            rolling: self.rolling * way,
            slope: self.slope * way,
            air: self.wind * way + self.by_speed * squares + self.by_square * cubes,
            moving: 0.5 * self.mass * (w * w - v * v),
            way,
            ..Work::default()
        };
        let all = out.rolling + out.slope + out.air + out.moving;
        (out.drive, out.brake) = (all.max(0.0), (-all).max(0.0));
        out
    }

    /// Where in `0..1` of a piece the force changes its sign.
    pub fn turns(&self, [v, w]: [f64; 2], dt: f64) -> Option<f64> {
        let faster = (w - v) / dt;
        let (a, b) = (self.force(v, faster), self.force(w, faster));
        // It only grows with the speed, so it turns once at most.
        if a * b >= 0.0 {
            return None;
        }
        let held = self.force(0.0, faster);
        let at = match self.by_square > 0.0 {
            true => {
                let half = 0.5 * self.by_speed;
                let root = (half * half - self.by_square * held).max(0.0).sqrt();
                // The form without a small difference.
                -held / (half + root)
            }
            false => -held / self.by_speed,
        };
        Some(((at - v) / (w - v)).clamp(0.0, 1.0))
    }

    /// The exact work of a piece from speed `v` to `w` in `dt` s, drive and
    /// brake apart.
    pub fn work(&self, [v, w]: [f64; 2], dt: f64) -> Work {
        let Some(at) = self.turns([v, w], dt) else {
            return self.part([v, w], dt);
        };
        let between = v + at * (w - v);
        let mut out = self.part([v, between], at * dt);
        out.add(&self.part([between, w], (1.0 - at) * dt));
        out
    }

    /// From `v` to rest without drive and brakes; `None`: it never stops.
    pub fn coasted(&self, v: f64) -> Option<Coasted> {
        let held = self.force(0.0, 0.0);
        if !(held > 0.0 && v >= 0.0) {
            return None;
        }
        // `t = m int dv / F`, `s = m int v dv / F`, by Gauss over pieces; F is
        // above 0 and smooth.
        let (mut time, mut way) = (0.0, 0.0);
        const PIECES: usize = 200;
        for i in 0..PIECES {
            let (at, h) = (v * i as f64 / PIECES as f64, v / PIECES as f64);
            for (x, weight) in GAUSS {
                let own = at + x * h;
                let slow = weight * h * self.mass / self.force(own, 0.0);
                time += slow;
                way += slow * own;
            }
        }
        Some(Coasted { time, way })
    }
}

/// Places in `0..1` and their weights.
pub(crate) const GAUSS: [(f64, f64); 3] = [
    (0.112_701_665_379_258_31, 5.0 / 18.0),
    (0.5, 8.0 / 18.0),
    (0.887_298_334_620_741_7, 5.0 / 18.0),
];

impl Work {
    pub fn add(&mut self, o: &Work) {
        self.drive += o.drive;
        self.brake += o.brake;
        self.rolling += o.rolling;
        self.slope += o.slope;
        self.air += o.air;
        self.moving += o.moving;
        self.way += o.way;
    }
}
