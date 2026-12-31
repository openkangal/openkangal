// SPDX-License-Identifier: AGPL-3.0-or-later
//! Arcs of a path file: level circles, or screws when they also rise.

use glam::DVec3;
use std::f64::consts::TAU;

/// An arc as it is run through.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arc {
    from: DVec3,
    to: DVec3,
    centre: DVec3,
    /// Radians, below zero clockwise from above.
    turn: f64,
}

/// A chord stays this near to its arc, mm, or this part of its radius.
const NEAR: f64 = 0.01;
const PART: f64 = 0.01;

impl Arc {
    /// Around `centre`; from a point back to itself it is a full turn.
    pub(super) fn about(from: DVec3, to: DVec3, centre: DVec3, is_clockwise: bool) -> Arc {
        let angle = |p: DVec3| (p.y - centre.y).atan2(p.x - centre.x);
        let ahead = match is_clockwise {
            true => angle(from) - angle(to),
            false => angle(to) - angle(from),
        };
        let ahead = ahead.rem_euclid(TAU);
        let ahead = if ahead < 1e-9 { TAU } else { ahead };
        Arc {
            from,
            to,
            centre,
            turn: if is_clockwise { -ahead } else { ahead },
        }
    }

    /// With `radius`, below zero: the longer way round. `None`: no such arc.
    pub(super) fn with(from: DVec3, to: DVec3, radius: f64, is_clockwise: bool) -> Option<Arc> {
        let way = (to - from).truncate();
        let far = way.length();
        let rest = 4.0 * radius * radius - far * far;
        // A radius that is a hair too small is one of half a turn.
        if far <= 0.0 || rest < -1e-3 * far * far {
            return None;
        }
        let side = rest.max(0.0).sqrt() / far;
        let side = if is_clockwise == (radius > 0.0) {
            -side
        } else {
            side
        };
        let middle = DVec3::new(way.x - way.y * side, way.y + way.x * side, 0.0) * 0.5;
        Some(Arc::about(from, to, from + middle, is_clockwise))
    }

    fn radius(&self) -> f64 {
        (self.from - self.centre).truncate().length()
    }

    pub(super) fn length(&self) -> f64 {
        (self.radius() * self.turn).hypot(self.to.z - self.from.z)
    }

    /// Places on it, both ends with it.
    pub(super) fn points(&self) -> Vec<DVec3> {
        let radius = self.radius();
        let off = (NEAR.max(PART * radius) / radius.max(1e-9)).min(0.5);
        let step = 2.0 * (1.0 - off).acos();
        let count = (self.turn.abs() / step).ceil().max(1.0) as usize;
        let start = (self.from - self.centre).truncate();
        let at = |k: usize| {
            if k == count {
                return self.to;
            }
            let part = k as f64 / count as f64;
            let flat = glam::DVec2::from_angle(self.turn * part).rotate(start);
            let z = self.from.z + (self.to.z - self.from.z) * part;
            DVec3::new(self.centre.x + flat.x, self.centre.y + flat.y, z)
        };
        (0..=count).map(at).collect()
    }
}
