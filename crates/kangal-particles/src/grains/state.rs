// SPDX-License-Identifier: AGPL-3.0-or-later
//! The grains as they are now: whole bodies, and the balls they are made of.

use super::{Grain, Study};
use glam::{DMat3, DQuat, DVec3};

/// A grain on its way.
#[derive(Clone, Debug)]
pub(super) struct Body {
    /// The same as long as it is there, and rising.
    pub id: u32,
    pub kind: u32,
    pub mark: u32,
    pub size: f64,
    pub reach: f64,
    /// kg, and kg·m² about its main axes.
    pub mass: f64,
    inertia: DVec3,
    pub at: DVec3,
    pub turn: DQuat,
    pub velocity: DVec3,
    /// How it turns, rad/s, and its angular momentum, both in space.
    pub spin: DVec3,
    momentum: DVec3,
    /// N and N·m about its middle, in space, with its weight.
    pub force: DVec3,
    pub moment: DVec3,
    /// How hard it is pressed all together, N.
    pub press: f64,
    /// It touched an outlet and is taken away soon.
    pub leaves: Option<u16>,
    /// °C, and J that came since it was brought up to date.
    pub temperature: f64,
    pub heat: f64,
    /// m³ of water that is in no bridge to another grain.
    pub water: f64,
    /// J/kg it stands; `None`: it broke, or that is not asked for.
    pub strength: Option<f64>,
}

impl Body {
    pub fn new(study: &Study, g: &Grain, id: u32) -> Body {
        let shape = &study.kinds[g.kind].shape;
        let density = study.stuffs[study.kinds[g.kind].stuff].density;
        let mass = study.mass(g.kind, g.size);
        let mut out = Body {
            id,
            kind: g.kind as u32,
            mark: g.mark,
            size: g.size,
            reach: shape.reach() * g.size,
            mass,
            inertia: shape.inertia() * density * g.size.powi(5),
            at: g.at,
            turn: g.turn,
            velocity: g.velocity,
            spin: g.spin,
            momentum: DVec3::ZERO,
            force: study.gravity * mass,
            moment: DVec3::ZERO,
            press: 0.0,
            leaves: None,
            temperature: g.temperature,
            heat: 0.0,
            water: study.more.damp.map_or(0.0, |d| d.water(mass)),
            strength: None,
        };
        let own = out.turn.inverse() * out.spin;
        out.momentum = out.turn * (own * out.inertia);
        out
    }

    /// How it turns with its momentum when it lies as `turn` says.
    fn turning(&self, turn: DQuat) -> DVec3 {
        turn * ((turn.inverse() * self.momentum) / self.inertia)
    }

    /// The first half of a step: the pushes of its start for half of it, then
    /// all of the way (L. Verlet, 1967, in the form with velocities).
    pub fn set_off(&mut self, dt: f64) {
        self.velocity += self.force * (0.5 * dt / self.mass);
        self.momentum += self.moment * (0.5 * dt);
        self.at += self.velocity * dt;
        // Turned as it turns in the middle of the step.
        let half = DQuat::from_scaled_axis(self.turning(self.turn) * (0.5 * dt)) * self.turn;
        let turn = DQuat::from_scaled_axis(self.turning(half) * dt) * self.turn;
        self.turn = turn.normalize();
        self.spin = self.turning(self.turn);
    }

    /// The second half, with the pushes of its end.
    pub fn arrive(&mut self, dt: f64) {
        self.velocity += self.force * (0.5 * dt / self.mass);
        self.momentum += self.moment * (0.5 * dt);
        self.spin = self.turning(self.turn);
    }

    /// J.
    pub fn energy(&self) -> f64 {
        0.5 * (self.mass * self.velocity.length_squared() + self.spin.dot(self.momentum))
    }

    pub fn axes(&self) -> DMat3 {
        DMat3::from_quat(self.turn)
    }
}

/// A ball of a grain.
#[derive(Clone, Copy, Debug)]
pub(super) struct Part {
    pub body: u32,
    pub stuff: u32,
    pub radius: f64,
    /// From the middle of the grain, along its axes.
    offset: DVec3,
    pub at: DVec3,
}

/// The balls of `bodies`, one body after the other, and where each starts.
pub(super) fn parts(study: &Study, bodies: &[Body]) -> (Vec<Part>, Vec<u32>) {
    let mut out = Vec::with_capacity(bodies.len());
    let mut first = Vec::with_capacity(bodies.len() + 1);
    for (i, b) in bodies.iter().enumerate() {
        first.push(out.len() as u32);
        let kind = &study.kinds[b.kind as usize];
        out.extend(kind.shape.balls().iter().map(|ball| Part {
            body: i as u32,
            stuff: kind.stuff as u32,
            radius: ball.radius * b.size,
            offset: ball.at * b.size,
            at: b.at,
        }));
    }
    first.push(out.len() as u32);
    follow(bodies, &mut out);
    (out, first)
}

/// Puts the balls where their grains are.
pub(super) fn follow(bodies: &[Body], parts: &mut [Part]) {
    let mut axes = (u32::MAX, DMat3::IDENTITY);
    for p in parts {
        let body = &bodies[p.body as usize];
        p.at = body.at;
        if p.offset != DVec3::ZERO {
            if axes.0 != p.body {
                axes = (p.body, body.axes());
            }
            p.at += axes.1 * p.offset;
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::grains::{Kind, More, Rub, Shape, Stuff};
    use crate::Room;

    /// One grain of three balls, with nothing about it.
    pub(in crate::grains) fn study() -> Study {
        let balls = [(-1.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 0.6, 0.0)];
        let ball = |(x, y, z): (f64, f64, f64)| crate::grains::Ball {
            at: DVec3::new(x, y, z),
            radius: 0.5,
        };
        let rub = Rub {
            bounce: 0.5,
            friction: 0.5,
            rolling: 0.0,
            sticky: 0.0,
            soft: false,
        };
        Study {
            stuffs: vec![Stuff {
                name: "stone".into(),
                young: 1e9,
                poisson: 0.2,
                density: 2000.0,
            }],
            rubs: vec![vec![rub]],
            kinds: vec![Kind {
                shape: Shape::of(balls.map(ball).to_vec()).unwrap(),
                stuff: 0,
                sizes: [1.0, 1.0],
            }],
            walls: Vec::new(),
            start: Vec::new(),
            inflows: Vec::new(),
            gravity: DVec3::ZERO,
            room: Room::around([DVec3::ZERO, DVec3::ONE]),
            end: 1.0,
            more: More::default(),
        }
    }

    /// A block turned about its middle axis tumbles, and keeps its energy and
    /// its momentum while it does.
    #[test]
    fn a_tumbling_grain_keeps_its_energy() {
        let study = study();
        let inertia = study.kinds[0].shape.inertia();
        let (lo, hi) = (inertia.min_element(), inertia.max_element());
        let middle = (0..3)
            .find(|k| inertia[*k] > lo && inertia[*k] < hi)
            .unwrap();
        let mut spin = DVec3::splat(0.01);
        spin[middle] = 3.0;
        let grain = Grain {
            spin,
            ..Grain::at(0, DVec3::ZERO)
        };
        let mut body = Body::new(&study, &grain, 0);
        let (energy, momentum) = (body.energy(), body.momentum);
        let mut turned_over = false;
        for _ in 0..20_000 {
            body.set_off(1e-3);
            body.arrive(1e-3);
            let own = body.turn.inverse() * body.spin;
            turned_over |= own[middle] < -2.0;
        }
        assert!(turned_over, "it has to tumble");
        assert!((body.energy() / energy - 1.0).abs() < 1e-4);
        assert!(body.momentum.distance(momentum) < 1e-9 * momentum.length());
    }
}
