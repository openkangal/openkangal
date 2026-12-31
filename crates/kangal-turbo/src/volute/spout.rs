// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outlet of a volute: from the opening beside the tongue along the
//! tangent to a round end (docs/design/volute.md, section 3). Every line
//! along it is straight, so its sections change evenly from the one shape to
//! the other.

use super::scroll::{iso, spline, without_returns, ACROSS};
use super::section::{Piece, Section};
use super::shell::{back, Place, Shell};
use super::{face, Shaped};
use crate::wheel::{place as crowded, through_grid, WheelError};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{CoEdge, Surface, VertexId};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Intervals of its faces along it.
const ALONG: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct Spout {
    /// The point of the opening from which its corners are led to the round
    /// end in the direction they are seen, `(r, z)`.
    pub eye: DVec2,
    /// Of the round end, in the same half plane.
    pub center: DVec2,
    pub radius: f64,
    pub length: f64,
    /// It goes on this far behind that end, on the same lines.
    pub on: f64,
}

/// A side of the opening: its edge as the round of the opening runs it, from
/// back to front on the outside, and its shape.
struct Side {
    edge: CoEdge,
    shape: Shape,
    number: u32,
}

#[derive(Clone, Copy)]
enum Shape {
    Along(Piece),
    Against(Piece),
}

impl Shape {
    fn at(&self, u: f64) -> DVec2 {
        match self {
            Shape::Along(p) => p.at(u),
            Shape::Against(p) => p.at(1.0 - u),
        }
    }

    /// Out of the opening, half way along the side.
    fn outward(&self) -> DVec2 {
        match self {
            Shape::Along(p) => p.outward(0.5),
            Shape::Against(p) => -p.outward(0.5),
        }
    }
}

/// The opening the outlet starts from.
pub struct Mouth(Vec<Side>);

impl Mouth {
    /// Between the sections of the tongue and of the end of the room, whose
    /// rounds are given.
    pub fn between(m: &Shell, rounds: [&[CoEdge]; 2], [tongue, last]: [&Section; 2]) -> Mouth {
        let mut lp = rounds[1].to_vec();
        lp.extend(back(rounds[0]));
        let lp = without_returns(lp);
        // What is left: at most a piece of either flank beside the belts.
        let belts = rounds.map(|r| r.iter().map(|c| c.edge).find(|e| !straight(m, *e)));
        let mut sides = Vec::new();
        for c in lp {
            let place = belts.iter().position(|b| *b == Some(c.edge));
            let side = match place {
                Some(0) => Side {
                    edge: c,
                    shape: Shape::Against(tongue.belt),
                    number: 3,
                },
                Some(_) => Side {
                    edge: c,
                    shape: Shape::Along(last.belt),
                    number: 1,
                },
                None => {
                    let front = sides.iter().any(|s: &Side| s.number == 1);
                    let k = usize::from(front);
                    let ends = [tongue.corners[k], last.corners[k]];
                    let [a, b] = if front { [ends[1], ends[0]] } else { ends };
                    Side {
                        edge: c,
                        shape: Shape::Along(Piece::Line(a, b)),
                        number: [0, 2][k],
                    }
                }
            };
            sides.push(side);
        }
        Mouth(sides)
    }

    /// The whole of a section, closed by a straight line across its slit.
    fn of(m: &mut Shell, s: &Section) -> Result<Mouth, WheelError> {
        let ends = s.ends.map(|q| m.vertex(q, 0.0));
        let same = [0, 1].map(|k| s.way(k) < 1e-9);
        let corners = [0, 1].map(|k| match same[k] {
            true => ends[k],
            false => m.vertex(s.corners[k], 0.0),
        });
        let mut sides = Vec::new();
        let line = |m: &mut Shell, [a, b]: [VertexId; 2], [p, q]: [DVec2; 2], number| Side {
            edge: CoEdge::fwd(m.line(a, b)),
            shape: Shape::Along(Piece::Line(p, q)),
            number,
        };
        if !same[0] {
            let points = [s.ends[0], s.corners[0]];
            sides.push(line(m, [ends[0], corners[0]], points, 0));
        }
        sides.push(Side {
            edge: CoEdge::fwd(spline(m, s, corners)?),
            shape: Shape::Along(s.belt),
            number: 1,
        });
        if !same[1] {
            let points = [s.corners[1], s.ends[1]];
            sides.push(line(m, [corners[1], ends[1]], points, 2));
        }
        let points = [s.ends[1], s.ends[0]];
        sides.push(line(m, [ends[1], ends[0]], points, 3));
        Ok(Mouth(sides))
    }
}

fn straight(m: &Shell, edge: usize) -> bool {
    matches!(
        m.solid.edges[edge].curve,
        kangal_kernel::brep::Curve::Line(_)
    )
}

impl Spout {
    /// The outlet as a body of its own, from the whole of a section on.
    pub fn solid(&self, section: &Section, place: Place) -> Result<Shaped, WheelError> {
        let mut m = Shell::new(place);
        let mouth = Mouth::of(&mut m, section)?;
        self.lead_on(&mut m, &mouth)?;
        let lp = mouth.0.iter().map(|s| s.edge).collect();
        let eye = section.eye();
        let at = DVec3::new(eye.x, 0.0, eye.y);
        m.flat(
            face::SPOUT_START,
            at,
            [DVec3::X, DVec3::Z],
            DVec3::NEG_Y,
            lp,
        );
        m.finish()
    }

    /// Adds the faces of the outlet to the opening `mouth`.
    pub fn lead_on(&self, m: &mut Shell, mouth: &Mouth) -> Result<(), WheelError> {
        let sides = &mouth.0;
        let n = sides.len();
        // Between the corners the angle on the round end grows evenly.
        let mut angles: Vec<f64> = Vec::new();
        for s in sides {
            let a = (s.shape.at(0.0) - self.eye).to_angle();
            angles.push(match angles.last() {
                Some(before) => before + (a - before).rem_euclid(TAU),
                None => a,
            });
        }
        angles.push(angles[0] + TAU);
        if angles.windows(2).any(|w| w[1] - w[0] < 1e-3) {
            return Err(WheelError::BadValue("tongue"));
        }
        let whole = self.length + self.on;
        let stretch = whole / self.length;
        let end = |from: DVec2, angle: f64| {
            let to = self.center + DVec2::from_angle(angle) * self.radius;
            from + (to - from) * stretch
        };
        let raised = |q: DVec2, y: f64| DVec3::new(q.x, y, q.y);
        let corners: Vec<VertexId> = (0..n)
            .map(|k| {
                let q = end(sides[k].shape.at(0.0), angles[k]);
                let p = m.place.point(raised(q, whole));
                m.solid.add_vertex(p)
            })
            .collect();
        let starts: Vec<VertexId> = sides.iter().map(|s| m.solid.coedge_start(s.edge)).collect();
        let lines: Vec<_> = (0..n).map(|k| m.line(starts[k], corners[k])).collect();
        let mut rim = Vec::new();
        for (k, side) in sides.iter().enumerate() {
            let next = (k + 1) % n;
            let sweep = angles[k + 1] - angles[k];
            let point = |x: f64, u: f64| {
                let from = side.shape.at(u);
                raised(from.lerp(end(from, angles[k] + sweep * u), x), whole * x)
            };
            let grid: Vec<Vec<DVec3>> = (0..=ALONG)
                .map(|i| {
                    let x = crowded(i as f64 / ALONG as f64);
                    (0..=ACROSS)
                        .map(|j| m.place.point(point(x, j as f64 / ACROSS as f64)))
                        .collect()
                })
                .collect();
            let surface = through_grid(&grid)?;
            let ends = [corners[k], corners[next]];
            let edge = if self.on > 0.0 {
                iso(m, &surface, 0, 1.0, ends)?
            } else {
                let direction = |a: f64| raised(DVec2::from_angle(a), 0.0);
                let axes = [
                    raised(self.center, whole),
                    direction(angles[k]),
                    direction(angles[k] + FRAC_PI_2),
                ];
                m.arc(ends, axes, self.radius, sweep)
            };
            rim.push(CoEdge::fwd(edge));
            // The room runs the edge of the opening forwards, this face
            // back; then out, along the round end, and in again.
            let mut lp = back(&[side.edge]);
            lp.extend([
                CoEdge::fwd(lines[k]),
                CoEdge::fwd(edge),
                CoEdge::rev(lines[next]),
            ]);
            m.face(
                face::SPOUT + side.number,
                Surface::Bspline(surface),
                point(0.5, 0.5),
                raised(side.shape.outward(), 0.0),
                lp,
            );
        }
        m.flat(
            face::OUTLET,
            raised(self.center, whole),
            [DVec3::X, DVec3::Z],
            DVec3::Y,
            back(&rim),
        );
        Ok(())
    }
}
