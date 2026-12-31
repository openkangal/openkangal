// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outlines of a layout: lines, and arcs about the axis, as a sketch has
//! them.

use super::Layout;
use crate::plane::{add, polar, times};
use crate::{Outline, P};
use std::f64::consts::{PI, TAU};

/// A line of a closed outline, drawn from its first end to its second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Line([P; 2]),
    /// About the axis, to the left when `to` is the larger.
    Arc {
        radius: f64,
        from: f64,
        to: f64,
    },
    Circle(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Rotor,
    Magnets,
    Stator,
    Windings,
}

/// A body: closed loops, one inside another where it has a hole, or side by
/// side.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub role: Role,
    pub loops: Vec<Vec<Edge>>,
}

/// Straight pieces of a circle.
const PIECES: f64 = 1440.0;

impl Edge {
    fn points(&self) -> Vec<P> {
        match *self {
            // The next one brings the second end.
            Edge::Line([a, _]) => vec![a],
            Edge::Arc { radius, from, to } => {
                let n = ((to - from).abs() / TAU * PIECES).ceil().max(2.0) as usize;
                let at = |i: usize| polar(radius, from + (to - from) * i as f64 / n as f64);
                (0..n).map(at).collect()
            }
            Edge::Circle(r) => Outline::ring(0.0, r, PIECES as usize).loops.remove(0),
        }
    }
}

fn points(all: &[Edge]) -> Vec<P> {
    all.iter().flat_map(Edge::points).collect()
}

impl Drawn {
    /// Its faces as the field takes them. The loops of rotor and stator are one
    /// face, the outside first; those of the others lie side by side.
    pub fn outlines(&self) -> Vec<Outline> {
        let loops = self.loops.iter().map(|l| points(l));
        match self.role {
            Role::Rotor | Role::Stator => vec![Outline {
                loops: loops.collect(),
            }],
            Role::Magnets | Role::Windings => loops.map(|l| Outline { loops: vec![l] }).collect(),
        }
    }
}

/// The side of a slot beside a tooth of constant width: the point on the circle
/// `r` at `half` from the middle line of the tooth, which stands at `tooth`.
fn beside(tooth: f64, r: f64, half: f64) -> P {
    let along = (r * r - half * half).max(0.0).sqrt();
    add(
        times(along, polar(1.0, tooth)),
        times(half, polar(1.0, tooth + 0.5 * PI)),
    )
}

fn angle(p: P) -> f64 {
    p[1].atan2(p[0])
}

fn turned(e: Edge, by: f64) -> Edge {
    match e {
        Edge::Line(ends) => Edge::Line(ends.map(|p| crate::plane::turned(p, by))),
        Edge::Arc { radius, from, to } => Edge::Arc {
            radius,
            from: from + by,
            to: to + by,
        },
        circle @ Edge::Circle(_) => circle,
    }
}

/// The room between two teeth from circle `low` to circle `high`, with `half`
/// of a tooth and what lines it on each side; from the angle `cut` on, or
/// all of it. The slot stands at 0.
fn room(slots: usize, [low, high]: [f64; 2], half: f64) -> [P; 4] {
    let tooth = PI / slots as f64;
    let right = [low, high].map(|r| beside(-tooth, r, half));
    let mirror = |p: P| [p[0], -p[1]];
    [right[0], right[1], mirror(right[1]), mirror(right[0])]
}

impl Layout {
    /// The inside of the stator: slots with openings, one after the other.
    fn inside(&self) -> Vec<Edge> {
        let step = TAU / self.slots as f64;
        let [bore, top, bottom, _] = self.standing;
        let [a, b, c, d] = room(self.slots, [top, bottom], 0.5 * self.tooth);
        let h = 0.5 * self.opening;
        let at = |r: f64, y: f64| [(r * r - y * y).sqrt(), y];
        let (e, f) = (at(bore, -h), at(top, -h));
        let up = |p: P| [p[0], -p[1]];
        let arc = |radius, p: P, q: P| Edge::Arc {
            radius,
            from: angle(p),
            to: angle(q),
        };
        let one = [
            Edge::Line([e, f]),
            arc(top, f, a),
            Edge::Line([a, b]),
            arc(bottom, b, c),
            Edge::Line([c, d]),
            arc(top, d, up(f)),
            Edge::Line([up(f), up(e)]),
            Edge::Arc {
                radius: bore,
                from: angle(up(e)),
                to: step + angle(e),
            },
        ];
        (0..self.slots)
            .flat_map(|j| one.map(|own| turned(own, step * j as f64)))
            .collect()
    }

    /// The conductors of one slot, in one or two pieces.
    pub(super) fn wires(&self) -> Vec<Vec<Edge>> {
        let e = self.liner;
        let [_, top, bottom, _] = self.standing;
        let (low, high) = (top + e, bottom - e);
        let [a, b, c, d] = room(self.slots, [low, high], 0.5 * self.tooth + e);
        let arc = |radius, p: P, q: P| Edge::Arc {
            radius,
            from: angle(p),
            to: angle(q),
        };
        if !self.is_beside {
            return vec![vec![
                Edge::Line([a, b]),
                arc(high, b, c),
                Edge::Line([c, d]),
                arc(low, d, a),
            ]];
        }
        // Two coil sides beside each other, a lining between them.
        let y = 0.5 * e;
        let at = |r: f64, y: f64| [(r * r - y * y).sqrt(), y];
        let (p, q) = (at(low, y), at(high, y));
        let down = |p: P| [p[0], -p[1]];
        vec![
            vec![
                Edge::Line([a, b]),
                arc(high, b, down(q)),
                Edge::Line([down(q), down(p)]),
                arc(low, down(p), a),
            ],
            vec![
                Edge::Line([p, q]),
                arc(high, q, c),
                Edge::Line([c, d]),
                arc(low, d, p),
            ],
        ]
    }

    fn magnets(&self) -> Vec<Vec<Edge>> {
        let [_, low, high] = self.turning;
        let pole = PI / self.pairs as f64;
        let half = 0.5 * self.covered * pole;
        (0..2 * self.pairs)
            .map(|k| {
                let middle = pole * k as f64;
                let (from, to) = (middle - half, middle + half);
                let side = |r: [f64; 2], angle: f64| Edge::Line(r.map(|r| polar(r, angle)));
                vec![
                    side([low, high], from),
                    Edge::Arc {
                        radius: high,
                        from,
                        to,
                    },
                    side([high, low], to),
                    Edge::Arc {
                        radius: low,
                        from: to,
                        to: from,
                    },
                ]
            })
            .collect()
    }

    /// Rotor, magnets, stator and windings; the first slot and the first
    /// magnet stand to the right.
    pub fn drawn(&self) -> Vec<Drawn> {
        let step = TAU / self.slots as f64;
        let wires = self.wires();
        let windings = (0..self.slots).flat_map(|j| {
            let own = wires.iter();
            own.map(move |w| w.iter().map(|e| turned(*e, step * j as f64)).collect())
        });
        let of = |role, loops| Drawn { role, loops };
        vec![
            of(
                Role::Rotor,
                vec![
                    vec![Edge::Circle(self.turning[1])],
                    vec![Edge::Circle(self.turning[0])],
                ],
            ),
            of(Role::Magnets, self.magnets()),
            of(
                Role::Stator,
                vec![vec![Edge::Circle(self.standing[3])], self.inside()],
            ),
            of(Role::Windings, windings.collect()),
        ]
    }

    /// Of the conductors as drawn in one slot, mm²; 0 when nothing fits.
    pub(super) fn slot_area(&self) -> f64 {
        let own = self.wires().into_iter().map(|w| {
            let outline = Outline {
                loops: vec![points(&w)],
            };
            // Turned inside out when the teeth meet.
            let twice: f64 = {
                let l = &outline.loops[0];
                let next = l.iter().cycle().skip(1);
                l.iter()
                    .zip(next)
                    .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
                    .sum()
            };
            0.5 * twice
        });
        own.reduce(|a, b| if a < 0.0 || b < 0.0 { -1.0 } else { a + b })
            .unwrap_or(0.0)
            .max(0.0)
    }
}
