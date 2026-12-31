// SPDX-License-Identifier: AGPL-3.0-or-later
//! The drop test: bodies fall from a height onto a rigid floor. Design:
//! `docs/design/impact.md`, "Drop test".

use crate::search::Bounds;
use crate::vec3::{dot, scale, unit, V3};
use crate::{Body, End, Floor, ImpactError, Outcome, Peak, Settings, Study};

/// How it falls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    /// From where it is let go down to the floor, mm.
    pub height: f64,
    /// The way it falls, any length: says with which side it hits.
    pub direction: V3,
    /// Out of the floor; `None`: straight against the fall.
    pub floor: Option<V3>,
    /// Coulomb's coefficient on the floor.
    pub friction: f64,
    /// 9810 mm/s² on earth.
    pub gravity: f64,
    /// The longest time to follow it, s; `None`: long enough for waves to run
    /// through it forty times. It ends sooner when it leaves the floor.
    pub most: Option<f64>,
}

impl Drop {
    pub fn from(height: f64, direction: V3) -> Drop {
        Drop {
            height,
            direction,
            floor: None,
            friction: 0.0,
            gravity: 9810.0,
            most: None,
        }
    }

    /// The speed with which it hits, `sqrt(2 g h)`.
    pub fn speed(&self) -> f64 {
        (2.0 * self.gravity * self.height).sqrt()
    }

    /// The study of the moment it hits, the lowest point just on the floor.
    pub fn study(&self, mut bodies: Vec<Body>) -> Result<Study, ImpactError> {
        let positive = |v: f64| v > 0.0 && v.is_finite();
        if !positive(self.height) || !positive(self.gravity) {
            return Err(ImpactError::Input(
                "the height of the fall must be above zero",
            ));
        }
        let way = unit(self.direction).ok_or(ImpactError::Input("the fall needs a direction"))?;
        let normal = match self.floor {
            Some(n) => unit(n).ok_or(ImpactError::Input("the floor needs a direction"))?,
            None => scale(way, -1.0),
        };
        if dot(way, normal) > -0.05 {
            return Err(ImpactError::Input("it does not fall onto the floor"));
        }
        // Where they are at the start, when something bent them before.
        let of = |b: &Body, n: usize, x: V3| match b.displacement.get(3 * n..3 * n + 3) {
            Some(u) => [x[0] + u[0], x[1] + u[1], x[2] + u[2]],
            None => x,
        };
        let nodes = || {
            (bodies.iter()).flat_map(|b| {
                let each = b.mesh.nodes.iter().enumerate();
                each.map(move |(n, x)| of(b, n, *x))
            })
        };
        let lowest = nodes()
            .map(|x| dot(x, normal))
            .fold(f64::INFINITY, f64::min);
        let bounds = Bounds::of(nodes());
        if !lowest.is_finite() {
            return Err(ImpactError::Input("there is no body"));
        }
        let size = (0..3)
            .map(|k| (bounds.hi[k] - bounds.lo[k]).powi(2))
            .sum::<f64>()
            .sqrt();
        let slowest = |b: &Body| (b.law.shear() / b.density).sqrt();
        let sound = bodies.iter().map(slowest).fold(f64::INFINITY, f64::min);
        let pass = size / sound;
        let velocity = scale(way, self.speed());
        bodies.iter_mut().for_each(|b| b.velocity = velocity);
        let most = self.most.unwrap_or(40.0 * pass);
        let mut out = Study::new(
            bodies,
            Settings {
                end: End::Left {
                    most,
                    after: 2.0 * pass,
                },
                samples: 400,
                ..Settings::until(most)
            },
        );
        out.floors.push(Floor {
            point: scale(normal, lowest),
            normal,
            friction: self.friction,
        });
        out.gravity = scale(way, self.gravity);
        Ok(out)
    }
}

/// A drop in numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropReport {
    /// The largest equivalent stress over all steps, where, and when (s).
    pub stress: Peak,
    pub stress_time: f64,
    /// The largest force of the floor, mean over a point of the history, and
    /// when.
    pub force: f64,
    pub force_time: f64,
    /// The first and the last time it stood on the floor, s.
    pub contact: Option<[f64; 2]>,
    /// The energy of the fall, and the part of it that plastic flow, friction
    /// and breaking took up for good.
    pub energy: f64,
    pub taken: f64,
    /// The speed of the centre of mass after it over that before; 0 when it
    /// stays on the floor.
    pub rebound: f64,
}

impl DropReport {
    /// Reads the outcome of a study made by [`Drop::study`].
    pub fn of(outcome: &Outcome) -> DropReport {
        let push = |h: &crate::HistoryPoint| {
            let f = h.floors.first().copied().unwrap_or_default();
            dot(f, f).sqrt()
        };
        let mut force = (0.0, 0.0);
        let mut contact: Option<[f64; 2]> = None;
        for h in &outcome.history {
            let own = push(h);
            if own > force.0 {
                force = (own, h.time);
            }
            if own > 0.0 {
                contact = Some([contact.map_or(h.time, |c| c[0]), h.time]);
            }
        }
        let (stress, stress_time) = outcome.largest;
        let (first, last) = (outcome.history.first(), outcome.history.last());
        let mut out = DropReport {
            stress,
            stress_time,
            force: force.0,
            force_time: force.1,
            contact,
            energy: 0.0,
            taken: 0.0,
            rebound: 0.0,
        };
        if let (Some(first), Some(last)) = (first, last) {
            let e = &last.energies;
            out.energy = first.energies.start;
            out.taken = (e.plastic + e.friction + e.broken) / out.energy;
            let before = dot(first.momentum, first.momentum);
            out.rebound = (-dot(last.momentum, first.momentum) / before).max(0.0);
        }
        out
    }
}
