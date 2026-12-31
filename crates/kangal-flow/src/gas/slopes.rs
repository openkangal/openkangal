// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the state changes within each cell, and how much of that may be used to
//! carry it to a face: near a shock little, else new peaks would appear
//! (Venkatakrishnan 1995, a limit that does not switch).

use super::edges::Edges;
use super::point::Point;
use super::Gas;
use crate::parallel;
use crate::scheme::{Alone, Cells, Gradient};
use glam::{DMat3, DVec3};

/// Changes within a cell below this many times its size to the power 3/2, both
/// over the size of the region, are left alone: ripples of a smooth flow.
const SMOOTH: f64 = 5.0;

/// The change of the state over a step.
#[derive(Clone, Copy, Debug)]
pub(super) struct Slope {
    pub velocity: DMat3,
    pub pressure: DVec3,
    pub temperature: DVec3,
}

impl Slope {
    /// Not the default: that of a matrix is not 0.
    const NONE: Slope = Slope {
        velocity: DMat3::ZERO,
        pressure: DVec3::ZERO,
        temperature: DVec3::ZERO,
    };
}

/// Parts of the slopes that may be used.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Part {
    velocity: DVec3,
    pressure: f64,
    temperature: f64,
}

pub(super) struct Slopes {
    pub all: Vec<Slope>,
    part: Vec<Part>,
}

/// The state of a cell carried on by a step from its centre, from its neighbours and
/// what the case itself tells of its boundary. What the boundary takes from the cell
/// is not used: it follows from this, and would else be a round behind.
pub(super) fn alone(
    cells: &Cells,
    gas: &Gas,
    edges: &Edges,
    now: &[Point],
    (cell, way): (usize, DVec3),
    size: f64,
) -> Point {
    let q = &now[cell];
    let beside = |k: usize, second: bool| {
        let f = &cells.faces[k];
        let far = &now[if second { f.from } else { f.to } as usize];
        let velocity = if second {
            cells.to_second(k, far.velocity)
        } else {
            cells.to_first(k, far.velocity)
        };
        Point { velocity, ..*far }
    };
    let moves = Alone::new(cells, cell, |k| edges.velocity(k).is_some());
    let velocity = [0, 1, 2].map(|c| {
        moves.of(
            |k, second| beside(k, second).velocity[c] - q.velocity[c],
            |k| edges.velocity(k).map(|u| u[c] - q.velocity[c]),
        )
    });
    let holds = Alone::new(cells, cell, |k| edges.stream(k).is_some());
    let scalar = |of: fn(&Point) -> f64| {
        holds.of(
            |k, second| of(&beside(k, second)) - of(q),
            |k| edges.stream(k).map(|s| of(&s) - of(q)),
        )
    };
    let slope = Slope {
        velocity: DMat3::from_cols(velocity[0], velocity[1], velocity[2]).transpose(),
        pressure: scalar(|q| q.pressure),
        temperature: scalar(|q| q.temperature),
    };
    let mut room = Room::around(cells, now, cell);
    for k in cells.skin.bounds(cell) {
        if let Some(s) = edges.stream(k) {
            room.meets(&s, s.velocity);
        } else if let Some(u) = edges.velocity(k) {
            room.meets(q, u);
        }
    }
    Part::of(cells, gas, (cell, q), &slope, &room, size).carry(&slope, q, way)
}

/// `by`: for velocity, pressure and temperature, with the pieces of the boundary
/// whose value is known.
pub(super) fn slopes(cells: &Cells, by: &[Gradient; 3], now: &[Point], at: &[Point]) -> Vec<Slope> {
    let each = |of: fn(&Point) -> f64| -> (Vec<f64>, Vec<f64>) {
        (now.iter().map(of).collect(), at.iter().map(of).collect())
    };
    let (p, p_at) = each(|q| q.pressure);
    let (t, t_at) = each(|q| q.temperature);
    let u: Vec<DVec3> = now.iter().map(|q| q.velocity).collect();
    let u_at: Vec<DVec3> = at.iter().map(|q| q.velocity).collect();
    let (p, t) = (by[1].of(cells, &p, &p_at), by[2].of(cells, &t, &t_at));
    let u = by[0].of_vector(cells, &u, &u_at);
    (u.into_iter().zip(p).zip(t))
        .map(|((velocity, pressure), temperature)| Slope {
            velocity,
            pressure,
            temperature,
        })
        .collect()
}

impl Slopes {
    /// Everything the same all over each cell.
    pub fn none(cells: usize) -> Slopes {
        Slopes {
            all: vec![Slope::NONE; cells],
            part: vec![Part::default(); cells],
        }
    }

    /// The gradients, but nothing carried to the faces.
    pub fn flat(all: Vec<Slope>) -> Slopes {
        Slopes {
            part: vec![Part::default(); all.len()],
            all,
        }
    }

    /// `size`: of the region, m.
    pub fn new(
        cells: &Cells,
        gas: &Gas,
        all: Vec<Slope>,
        now: &[Point],
        at: &[Point],
        size: f64,
    ) -> Slopes {
        let part = parallel::collect(now.len(), 600, |i| {
            let mut room = Room::around(cells, now, i);
            for k in cells.skin.bounds(i) {
                room.meets(&at[k], at[k].velocity);
            }
            Part::of(cells, gas, (i, &now[i]), &all[i], &room, size)
        });
        Slopes { all, part }
    }

    /// Uses no more of any slope than was used before.
    pub fn at_most(mut self, before: &Slopes) -> Slopes {
        for (new, old) in self.part.iter_mut().zip(&before.part) {
            new.velocity = new.velocity.min(old.velocity);
            new.pressure = new.pressure.min(old.pressure);
            new.temperature = new.temperature.min(old.temperature);
        }
        self
    }

    /// The state of a cell carried on by a step from its centre.
    pub fn carried(&self, cell: usize, q: &Point, way: DVec3) -> Point {
        self.part[cell].carry(&self.all[cell], q, way)
    }
}

impl Part {
    /// For a cell with this state among neighbours that leave it this room.
    fn of(
        cells: &Cells,
        gas: &Gas,
        (cell, q): (usize, &Point),
        slope: &Slope,
        room: &Room,
        size: f64,
    ) -> Part {
        let ripple = (SMOOTH * cells.volume[cell].cbrt() / size).powi(3);
        let limits = Limits::new(gas, q, room, ripple);
        let mut part = Part {
            velocity: DVec3::ONE,
            pressure: 1.0,
            temperature: 1.0,
        };
        for (k, second) in cells.skin.faces(cell) {
            let f = &cells.faces[k];
            let way = if second {
                cells.to_second(k, f.end)
            } else {
                f.start
            };
            limits.lower(&mut part, slope, way);
        }
        part
    }

    fn carry(&self, s: &Slope, q: &Point, way: DVec3) -> Point {
        let out = Point {
            velocity: q.velocity + s.velocity * way * self.velocity,
            pressure: q.pressure + s.pressure.dot(way) * self.pressure,
            temperature: q.temperature + s.temperature.dot(way) * self.temperature,
        };
        // Never near to nothing, whatever a slope says.
        if out.pressure > 0.1 * q.pressure && out.temperature > 0.1 * q.temperature {
            out
        } else {
            *q
        }
    }
}

/// The least and the largest values around a cell.
struct Room {
    velocity: [DVec3; 2],
    pressure: [f64; 2],
    temperature: [f64; 2],
}

impl Room {
    /// Of a cell with its neighbours, without its boundary.
    fn around(cells: &Cells, now: &[Point], cell: usize) -> Room {
        let q = &now[cell];
        let mut room = Room {
            velocity: [q.velocity; 2],
            pressure: [q.pressure; 2],
            temperature: [q.temperature; 2],
        };
        for (k, second) in cells.skin.faces(cell) {
            let f = &cells.faces[k];
            if second {
                let far = &now[f.from as usize];
                room.meets(far, cells.to_second(k, far.velocity));
            } else {
                let far = &now[f.to as usize];
                room.meets(far, cells.to_first(k, far.velocity));
            }
        }
        room
    }

    fn meets(&mut self, q: &Point, velocity: DVec3) {
        let wider = |r: &mut [f64; 2], v: f64| *r = [r[0].min(v), r[1].max(v)];
        let [low, high] = self.velocity;
        self.velocity = [low.min(velocity), high.max(velocity)];
        wider(&mut self.pressure, q.pressure);
        wider(&mut self.temperature, q.temperature);
    }
}

/// How far each value may go up and down, and what counts as a ripple, squared.
struct Limits {
    velocity: [DVec3; 2],
    pressure: [f64; 2],
    temperature: [f64; 2],
    ripple: [f64; 3],
}

impl Limits {
    fn new(gas: &Gas, q: &Point, room: &Room, ripple: f64) -> Limits {
        let from = |r: [f64; 2], v: f64| [r[0] - v, r[1] - v];
        let sound = q.sound(gas);
        Limits {
            velocity: room.velocity.map(|v| v - q.velocity),
            pressure: from(room.pressure, q.pressure),
            temperature: from(room.temperature, q.temperature),
            ripple: [sound, q.pressure, q.temperature].map(|v| ripple * v * v),
        }
    }

    fn lower(&self, part: &mut Part, s: &Slope, way: DVec3) {
        let [ru, rp, rt] = self.ripple;
        let u = s.velocity * way;
        for k in 0..3 {
            let room = [self.velocity[0][k], self.velocity[1][k]];
            part.velocity[k] = part.velocity[k].min(limit(room, u[k], ru));
        }
        part.pressure = (part.pressure).min(limit(self.pressure, s.pressure.dot(way), rp));
        part.temperature =
            (part.temperature).min(limit(self.temperature, s.temperature.dot(way), rt));
    }
}

fn limit(room: [f64; 2], change: f64, ripple: f64) -> f64 {
    let may = if change > 0.0 { room[1] } else { room[0] };
    let (both, own, far) = (may * change, change * change, may * may);
    let below = far + 2.0 * own + both + ripple;
    if below > 0.0 {
        (far + 2.0 * both + ripple) / below
    } else {
        1.0
    }
}
