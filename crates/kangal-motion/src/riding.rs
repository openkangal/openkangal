// SPDX-License-Identifier: AGPL-3.0-or-later
//! The places of bodies that bend, as bodies of their own that ride on them:
//! joints and loads stand on these as on any other body, and what they do to
//! a place is what they do to the whole body and to each of its shapes
//! (docs/design/motion.md, "Bodies that bend").
//!
//! A place is at `c + A (X + S y - y' G y / 2)`, its axes are `A exp([Q y]x)`.
//! Its motion follows from that of the body exactly; `Q y` need not be small.

use crate::bending::{mixed, Bending};
use crate::equation::Slope;
use crate::state::{turned_inertia, Place, Speed, State};
use crate::system::System;
use glam::{DMat3, DQuat, DVec3};

/// How everything moves, or speeds up: the bodies, those that ride among
/// them, and all shapes in one row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Change {
    pub bodies: Vec<Speed>,
    pub bent: Vec<f64>,
}

impl Change {
    pub fn add(&mut self, by: f64, other: &Change) {
        for (o, m) in self.bodies.iter_mut().zip(&other.bodies) {
            o.along += by * m.along;
            o.turning += by * m.turning;
        }
        for (o, m) in self.bent.iter_mut().zip(&other.bent) {
            *o += by * m;
        }
    }
}

/// The change of a number, or a push, over what is free to move: the bodies
/// that ride on none and the shapes. No shapes: none has a part in it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Reach {
    pub slopes: Vec<Slope>,
    pub bent: Vec<f64>,
}

impl Reach {
    fn on(&mut self, body: usize) -> &mut Slope {
        let known = self.slopes.iter().position(|s| s.body == body);
        let at = known.unwrap_or_else(|| {
            self.slopes.push(Slope {
                body,
                ..Slope::default()
            });
            self.slopes.len() - 1
        });
        &mut self.slopes[at]
    }

    /// What `self` finds of a motion `moved`.
    pub fn times(&self, moved: &Reach) -> f64 {
        let mut out = 0.0;
        for g in &self.slopes {
            for h in moved.slopes.iter().filter(|h| h.body == g.body) {
                out += g.along.dot(h.along) + g.turning.dot(h.turning);
            }
        }
        out + self
            .bent
            .iter()
            .zip(&moved.bent)
            .map(|(a, b)| a * b)
            .sum::<f64>()
    }
}

/// What a body does with forces.
#[derive(Clone, Debug)]
pub(crate) enum Weight {
    /// The inverse of its mass and of its inertia; 0 for one that stands
    /// still or rides.
    Stiff(f64, DMat3),
    Bends {
        inverse: f64,
        now: crate::bending::Now,
        axes: DMat3,
    },
}

/// The turning speed of `exp([r]x)` while `r` changes by `d`, and what it
/// gains when `d` stays the same.
fn turning_of(r: DVec3, d: DVec3) -> [DVec3; 2] {
    let square = r.length_squared();
    let [a, b, da, db] = if square < 1e-4 {
        [
            0.5 - square / 24.0 + square * square / 720.0,
            1.0 / 6.0 - square / 120.0 + square * square / 5040.0,
            -1.0 / 12.0 + square / 180.0,
            -1.0 / 60.0 + square / 1260.0,
        ]
    } else {
        let t = square.sqrt();
        let (sin, cos) = t.sin_cos();
        [
            (1.0 - cos) / square,
            (t - sin) / (square * t),
            (t * sin - 2.0 * (1.0 - cos)) / (square * square),
            ((1.0 - cos) * t - 3.0 * (t - sin)) / (square * square * t),
        ]
    };
    let across = r.cross(d);
    let along = r.dot(d);
    [
        d + a * across + b * r.cross(across),
        along * (da * across + db * r.cross(across)) + b * d.cross(across),
    ]
}

impl System<'_> {
    /// The bending body `i`, with the place of its first shape in the row.
    fn bends(&self, i: usize) -> Option<(&Bending, usize)> {
        let own = self.model.bodies.get(i)?.bends.as_deref()?;
        Some((own, self.first[i]))
    }

    /// The shapes of all bodies.
    pub fn shapes(&self) -> usize {
        let all = self.model.bodies.iter().filter_map(|b| b.bends.as_ref());
        all.map(|b| b.count()).sum()
    }

    /// Puts the places that ride where their bodies have them, with their
    /// speeds.
    pub fn carry(&self, s: &mut State) {
        for (i, b) in self.model.bodies.iter().enumerate() {
            let Some(([on, node], (own, first))) =
                b.rides.and_then(|r| Some((r, self.bends(r[0])?)))
            else {
                continue;
            };
            let range = first..first + own.count();
            let (y, z) = (&s.bent[range.clone()], &s.bending[range]);
            let k = &own.nodes[node];
            let (place, speed) = (s.places[on], s.speeds[on]);
            let turned = mixed(&k.turns, y);
            let arm = place.direction(k.place(y));
            let [relative, _] = turning_of(turned, mixed(&k.turns, z));
            s.places[i] = Place {
                at: place.at + arm,
                turn: (place.turn * DQuat::from_scaled_axis(turned)).normalize(),
            };
            s.speeds[i] = Speed {
                along: speed.at(arm) + place.direction(mixed(&k.ways_at(y), z)),
                turning: speed.turning + place.direction(relative),
            };
        }
    }

    /// What the places that ride gain while neither their bodies nor the
    /// shapes speed up; 0 for all others.
    pub fn carried_faster(&self, s: &State) -> Vec<Speed> {
        let mut out = vec![Speed::default(); s.places.len()];
        for (i, b) in self.model.bodies.iter().enumerate() {
            let Some(([on, node], (own, first))) =
                b.rides.and_then(|r| Some((r, self.bends(r[0])?)))
            else {
                continue;
            };
            let range = first..first + own.count();
            let (y, z) = (&s.bent[range.clone()], &s.bending[range]);
            let k = &own.nodes[node];
            let (place, w) = (s.places[on], s.speeds[on].turning);
            let arm = s.places[i].at - place.at;
            let [relative, gained] = turning_of(mixed(&k.turns, y), mixed(&k.turns, z));
            out[i] = Speed {
                along: w.cross(w.cross(arm))
                    + 2.0 * w.cross(place.direction(mixed(&k.ways_at(y), z)))
                    + place.direction(k.gained(z)),
                turning: w.cross(place.direction(relative)) + place.direction(gained),
            };
        }
        out
    }

    /// How the place that rides as body `i` moves with each shape.
    fn with_shapes(&self, s: &State, i: usize) -> Option<(usize, usize, Vec<[DVec3; 2]>)> {
        let [on, node] = self.model.bodies[i].rides?;
        let (own, first) = self.bends(on)?;
        let y = &s.bent[first..first + own.count()];
        let k = &own.nodes[node];
        let (place, turned) = (&s.places[on], mixed(&k.turns, y));
        let of = |(way, turn): (&DVec3, &DVec3)| {
            let [relative, _] = turning_of(turned, *turn);
            [place.direction(*way), place.direction(relative)]
        };
        Some((
            on,
            first,
            k.ways_at(y).iter().zip(&k.turns).map(of).collect(),
        ))
    }

    /// `row`, slopes or pushes on any bodies, over what is free to move.
    pub fn reach(&self, s: &State, row: &[Slope]) -> Reach {
        let mut out = Reach::default();
        for g in row {
            let Some((on, first, moves)) = self.with_shapes(s, g.body) else {
                let own = out.on(g.body);
                own.along += g.along;
                own.turning += g.turning;
                continue;
            };
            let arm = s.places[g.body].at - s.places[on].at;
            let own = out.on(on);
            own.along += g.along;
            own.turning += g.turning + arm.cross(g.along);
            if s.stiff {
                continue;
            }
            if out.bent.is_empty() {
                out.bent = vec![0.0; self.shapes()];
            }
            for (o, [way, turn]) in out.bent[first..].iter_mut().zip(&moves) {
                *o += g.along.dot(*way) + g.turning.dot(*turn);
            }
        }
        out
    }

    /// What each body does with forces in state `s`.
    pub fn weights(&self, s: &State) -> Vec<Weight> {
        let of = |(i, p): (usize, &Place)| match self.bends(i).filter(|_| !s.stiff) {
            Some((own, first)) => {
                let y = &s.bent[first..first + own.count()];
                Weight::Bends {
                    inverse: self.inverse[i].0,
                    now: own.now(&self.model.bodies[i].inertia, y),
                    axes: DMat3::from_quat(p.turn),
                }
            }
            None => {
                let (mass, inertia) = &self.inverse[i];
                Weight::Stiff(*mass, turned_inertia(inertia, p))
            }
        };
        s.places.iter().enumerate().map(of).collect()
    }

    /// The motion that the pushes `on` bring, with that of all places that
    /// ride.
    pub fn moved_by(&self, s: &State, weights: &[Weight], on: &Reach) -> Reach {
        let shapes = self.shapes();
        let mut out = Reach {
            slopes: Vec::with_capacity(on.slopes.len()),
            bent: vec![0.0; if s.stiff { 0 } else { shapes }],
        };
        // A shape can be pushed where nothing pushes its body as a whole.
        let mut on = on.clone();
        if on.bent.iter().any(|v| *v != 0.0) {
            for (i, b) in self.model.bodies.iter().enumerate() {
                if b.bends.is_some() {
                    on.on(i);
                }
            }
        }
        for g in &on.slopes {
            let (along, turning) = match &weights[g.body] {
                Weight::Stiff(mass, inertia) => (*mass * g.along, *inertia * g.turning),
                Weight::Bends { inverse, now, axes } => {
                    let (first, count) = (self.first[g.body], now.carried.len());
                    let none = vec![0.0; count];
                    let pushes = match on.bent.is_empty() {
                        true => &none[..],
                        false => &on.bent[first..first + count],
                    };
                    let (turning, bent) = now.solve(axes.transpose() * g.turning, pushes);
                    out.bent[first..first + count].copy_from_slice(&bent);
                    (*inverse * g.along, *axes * turning)
                }
            };
            out.slopes.push(Slope {
                body: g.body,
                along,
                turning,
            });
        }
        let mut riding = Vec::new();
        for i in 0..self.model.bodies.len() {
            let Some((on, first, moves)) = self.with_shapes(s, i) else {
                continue;
            };
            let Some(own) = out.slopes.iter().find(|g| g.body == on) else {
                continue;
            };
            let arm = s.places[i].at - s.places[on].at;
            let mut slope = Slope {
                body: i,
                along: own.along + own.turning.cross(arm),
                turning: own.turning,
            };
            for ([way, turn], z) in moves.iter().zip(out.bent.iter().skip(first)) {
                slope.along += *z * *way;
                slope.turning += *z * *turn;
            }
            riding.push(slope);
        }
        out.slopes.extend(riding);
        out
    }

    /// `moved` as the motion of all bodies and shapes.
    pub fn whole(&self, moved: &Reach) -> Change {
        let mut out = Change {
            bodies: vec![Speed::default(); self.model.bodies.len()],
            bent: vec![0.0; self.shapes()],
        };
        for g in &moved.slopes {
            out.bodies[g.body].along += g.along;
            out.bodies[g.body].turning += g.turning;
        }
        for (o, b) in out.bent.iter_mut().zip(&moved.bent) {
            *o += b;
        }
        out
    }

    /// What the turning and the bending of the bodies that bend do by
    /// themselves, as pushes.
    pub fn by_themselves(&self, s: &State, weights: &[Weight], out: &mut Reach) {
        for (i, weight) in weights.iter().enumerate() {
            let (Weight::Bends { now, axes, .. }, Some((own, first))) = (weight, self.bends(i))
            else {
                continue;
            };
            let range = first..first + own.count();
            let w = axes.transpose() * s.speeds[i].turning;
            let (y, z) = (&s.bent[range.clone()], &s.bending[range.clone()]);
            let (torque, pushes) = own.own(now, w, y, z);
            out.on(i).turning += *axes * torque;
            if out.bent.is_empty() {
                out.bent = vec![0.0; self.shapes()];
            }
            for (o, p) in out.bent[range].iter_mut().zip(pushes) {
                *o += p;
            }
        }
    }

    /// The energy of the bending bodies about their centres, that of their
    /// bending, and the power their damping takes.
    pub fn bending_energy(&self, s: &State) -> [f64; 3] {
        let mut out = [0.0; 3];
        for (i, body) in self.model.bodies.iter().enumerate() {
            let Some((own, first)) = self.bends(i) else {
                continue;
            };
            let range = first..first + own.count();
            let w = s.places[i].back(s.speeds[i].turning);
            let (y, z) = (&s.bent[range.clone()], &s.bending[range]);
            let [moving, stored] = own.energy(&body.inertia, w, y, z);
            out[0] += moving;
            out[1] += stored;
            out[2] += own.lost(z);
        }
        out
    }
}
