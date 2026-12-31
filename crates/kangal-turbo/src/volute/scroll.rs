// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room of a volute as a solid, built face by face, a quarter of the
//! turn at a time (docs/design/volute.md, section 3).
//!
//! The section is a chain of strips: back wall, flank, belt, flank, front
//! wall, inlet. After the whole turn the belt has grown; between its last and
//! its first section an opening is left, in the half plane of the angle 0.
//! A part of it is the blunt edge of the tongue, the rest leads into the
//! outlet; without an outlet it is closed.

use super::section::{Flank, Frame, Section};
use super::shell::{back, forward, Place, Shell};
use super::spout::{Mouth, Spout};
use super::{face, Shaped};
use crate::wheel::{place as crowded, through_grid, WheelError};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{CoEdge, Curve, EdgeId, Surface, VertexId};
use kangal_kernel::bspline::BsplineSurface;
use kangal_kernel::geom::{Frame as Axes, Plane};
use kangal_kernel::surface::{Cone, Cylinder};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
use std::sync::Arc;

/// Intervals of the belt along a quarter, at first and at most.
const ALONG: [usize; 2] = [16, 128];
/// Intervals across it.
pub const ACROSS: usize = 40;
/// Largest distance of its edges from the flanks, mm.
const ON_FLANK: f64 = 4e-7;

pub struct Scroll<'a> {
    pub frame: &'a Frame,
    pub place: Place,
    /// Radius of the inlet.
    pub inner: f64,
    /// The size of the section at an angle from 0 to a whole turn.
    pub size: &'a dyn Fn(f64) -> Result<f64, WheelError>,
}

/// The edges of a flank in the half plane of the tongue, from the slit
/// outwards, each with the way from the slit to its end.
struct Ladder {
    steps: Vec<(f64, EdgeId, VertexId)>,
}

impl Ladder {
    /// The edges up to the corner at the end of `way`, from the slit outwards.
    fn up_to(&self, way: f64) -> Vec<EdgeId> {
        let inside = self.steps.iter().filter(|s| s.0 <= way);
        inside.map(|s| s.1).collect()
    }

    fn corner(&self, way: f64) -> VertexId {
        let found = self.steps.iter().find(|s| s.0 >= way);
        found.expect("a corner of the ladder").2
    }
}

impl Scroll<'_> {
    pub fn solid(&self, outlet: Option<(f64, Spout)>) -> Result<Shaped, WheelError> {
        let belts = (0..4)
            .map(|q| self.belt(q))
            .collect::<Result<Vec<_>, _>>()?;
        let first = self.frame.section((self.size)(0.0)?);
        let last = self.frame.section((self.size)(4.0 * FRAC_PI_2)?);
        let tongue = outlet.as_ref().map(|o| self.frame.section(o.0));

        let mut m = Shell::new(self.place);
        let walls = Walls::new(&mut m, self);
        let known: Vec<&Section> = [Some(&first), tongue.as_ref(), Some(&last)]
            .into_iter()
            .flatten()
            .collect();
        let ladders = [0, 1].map(|side| self.ladder(&mut m, &walls, side, &known));
        let corner = |side: usize, s: &Section| match &ladders[side] {
            Some(l) => l.corner(s.way(side)),
            None => walls.ends[side][0],
        };
        // The flanks at the quarters, and the ends of the belt there.
        let mut stations: Vec<Station> = Vec::new();
        for (q, belt) in belts.iter().enumerate() {
            let section = (q == 0).then_some(&first);
            let angle = FRAC_PI_2 * q as f64;
            let own = self.frame.section((self.size)(angle)?);
            let corners = [0, 1].map(|side| match (section, self.frame.flanks()[side]) {
                (Some(s), _) => corner(side, s),
                (None, Flank::None) => walls.ends[side][q],
                (None, _) => m.vertex(own.corners[side], angle),
            });
            let paths = [0, 1].map(|side| match (section, &ladders[side]) {
                (_, None) => Vec::new(),
                (Some(s), Some(l)) => l.up_to(s.way(side)),
                (None, Some(_)) => vec![m.line(walls.ends[side][q], corners[side])],
            });
            let across = iso(&mut m, belt, 0, 0.0, corners)?;
            stations.push(Station {
                corners,
                paths,
                across,
            });
        }
        let corners = [0, 1].map(|side| corner(side, &last));
        stations.push(Station {
            corners,
            paths: [0, 1].map(|side| match &ladders[side] {
                Some(l) => l.up_to(last.way(side)),
                None => Vec::new(),
            }),
            across: iso(&mut m, &belts[3], 0, 1.0, corners)?,
        });
        for (q, belt) in belts.into_iter().enumerate() {
            self.quarter(&mut m, &walls, [&stations[q], &stations[q + 1]], belt, q)?;
        }

        let (start, end) = (&stations[0], &stations[4]);
        match (outlet, &tongue) {
            (Some((_, spout)), Some(edge)) => {
                let ends = [0, 1].map(|side| corner(side, edge));
                let middle = Station {
                    corners: ends,
                    paths: [0, 1].map(|side| match &ladders[side] {
                        Some(l) => l.up_to(edge.way(side)),
                        None => Vec::new(),
                    }),
                    across: spline(&mut m, edge, ends)?,
                };
                self.step(&mut m, start, &middle, [&first, edge]);
                let mouth = Mouth::between(&m, [&middle.round(), &end.round()], [edge, &last]);
                spout.lead_on(&mut m, &mouth)?;
            }
            _ => self.step(&mut m, start, end, [&first, &last]),
        }
        m.finish()
    }

    /// The belt over a quarter: along the flow, then from back to front.
    fn belt(&self, quarter: usize) -> Result<Arc<BsplineSurface>, WheelError> {
        let angle = |x: f64| FRAC_PI_2 * (quarter as f64 + x);
        let mut n = ALONG[0];
        loop {
            let at = |i: usize| crowded(i as f64 / n as f64);
            let grid = (0..=n)
                .map(|i| {
                    let a = angle(at(i));
                    let s = self.frame.section((self.size)(a)?);
                    let across = (0..=ACROSS).map(|j| j as f64 / ACROSS as f64);
                    Ok(across.map(|u| self.place.at(s.belt.at(u), a)).collect())
                })
                .collect::<Result<Vec<Vec<DVec3>>, WheelError>>()?;
            let surface = through_grid(&grid)?;
            let off = |i: usize, side: usize| {
                let u = 0.5 * (at(i) + at(i + 1));
                let p = self.place.point(surface.eval(DVec2::new(u, side as f64)));
                let q = DVec2::new(p.truncate().length(), p.z);
                self.frame.off(side, q)
            };
            let good = (0..n).all(|i| off(i, 0) < ON_FLANK && off(i, 1) < ON_FLANK);
            if good {
                return Ok(surface);
            }
            n *= 2;
            if n > ALONG[1] {
                return Err(WheelError::BadValue("flow_angle"));
            }
        }
    }

    /// The line of a flank in the half plane of the tongue, cut at the
    /// corners of the sections that end there.
    fn ladder(
        &self,
        m: &mut Shell,
        walls: &Walls,
        side: usize,
        sections: &[&Section],
    ) -> Option<Ladder> {
        if self.frame.flanks()[side] == Flank::None {
            return None;
        }
        let mut corners: Vec<(f64, DVec2)> = sections
            .iter()
            .map(|s| (s.way(side), s.corners[side]))
            .collect();
        corners.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from = walls.ends[side][0];
        let steps = corners
            .into_iter()
            .map(|(way, q)| {
                let to = m.vertex(q, 0.0);
                let edge = m.line(from, to);
                from = to;
                (way, edge, to)
            })
            .collect();
        Some(Ladder { steps })
    }

    /// The faces of a quarter between two stations.
    fn quarter(
        &self,
        m: &mut Shell,
        walls: &Walls,
        [from, to]: [&Station; 2],
        belt: Arc<BsplineSurface>,
        q: usize,
    ) -> Result<(), WheelError> {
        let next = (q + 1) % 4;
        let middle = FRAC_PI_2 * q as f64 + FRAC_PI_4;
        let number = |n: u32| n + q as u32;
        let frame = self.frame;
        let half = frame.section((self.size)(middle)?);
        let at = |p: DVec2| UPRIGHT.at(p, middle);
        // Along the turn at the start of the strip, across at its end, back.
        let around = |low: EdgeId, high: EdgeId, start: Vec<CoEdge>, end: Vec<CoEdge>| {
            let mut lp = vec![CoEdge::fwd(low)];
            lp.extend(end);
            lp.push(CoEdge::rev(high));
            lp.extend(back(&start));
            lp
        };
        let rims = [0, 1].map(|side| match frame.flanks()[side] {
            Flank::None => Ok(walls.outer[side][q]),
            _ => iso(
                m,
                &belt,
                1,
                side as f64,
                [from.corners[side], to.corners[side]],
            ),
        });
        let [low, high] = rims;
        let (low, high) = (low?, high?);

        for (side, name) in [(0, face::BACK), (1, face::FRONT)] {
            let lines = [walls.spokes[side][q], walls.spokes[side][next]].map(|e| match side {
                0 => vec![CoEdge::fwd(e)],
                _ => vec![CoEdge::rev(e)],
            });
            let [start, end] = lines;
            let (inside, outside) = (walls.inner[side][q], walls.outer[side][q]);
            let lp = match side {
                0 => around(inside, outside, start, end),
                _ => around(outside, inside, start, end),
            };
            let p = DVec2::new(0.5 * (self.inner + frame.base), frame.walls[side]);
            let out = [DVec3::NEG_Z, DVec3::Z][side];
            m.flat(number(name), at(p), [DVec3::X, DVec3::Y], out, lp);
        }
        for side in 0..2 {
            if frame.flanks()[side] == Flank::None {
                continue;
            }
            let [start, end] = [from, to].map(|s| s.flank(side));
            let lp = match side {
                0 => around(walls.outer[0][q], low, start, end),
                _ => around(high, walls.outer[1][q], start, end),
            };
            let line = half.flank(side);
            let (p, out) = (line.at(0.5), at(line.outward(0.5)) - at(DVec2::ZERO));
            m.face(number(face::FLANKS[side]), self.flank(side), at(p), out, lp);
        }
        let lp = around(
            low,
            high,
            vec![CoEdge::fwd(from.across)],
            vec![CoEdge::fwd(to.across)],
        );
        let out = at(half.belt.outward(0.5)) - at(DVec2::ZERO);
        let surface = Surface::Bspline(belt);
        m.face(number(face::BELT), surface, at(half.belt.at(0.5)), out, lp);

        let lp = around(
            walls.inner[1][q],
            walls.inner[0][q],
            vec![CoEdge::fwd(walls.mouth[q])],
            vec![CoEdge::fwd(walls.mouth[next])],
        );
        let surface = Surface::Cylinder(Cylinder {
            frame: Axes::WORLD,
            radius: self.inner,
        });
        let p = DVec2::new(self.inner, 0.5 * (frame.walls[0] + frame.walls[1]));
        let out = at(DVec2::NEG_X) - at(DVec2::ZERO);
        m.face(number(face::INLET), surface, at(p), out, lp);
        Ok(())
    }

    /// The surface of a flank where it stands in space.
    fn flank(&self, side: usize) -> Surface {
        let end = DVec3::new(0.0, 0.0, self.frame.walls[side]);
        let axes = Axes {
            origin: self.place.point(end),
            ..Axes::WORLD
        };
        let radius = self.frame.base;
        match self.frame.flanks()[side] {
            Flank::Slope(slope) if slope > 0.0 => {
                let up = self.place.direction(DVec3::Z).z * [-1.0, 1.0][side];
                Surface::Cone(Cone {
                    frame: axes,
                    radius,
                    half_angle: up * (FRAC_PI_2 - slope.atan()),
                })
            }
            Flank::Upright => Surface::Cylinder(Cylinder {
                frame: axes,
                radius,
            }),
            _ => Surface::Plane(Plane {
                origin: axes.origin,
                x: DVec3::X,
                y: DVec3::Y,
            }),
        }
    }

    /// The flat face in the half plane of the tongue between a smaller and a
    /// larger section.
    fn step(&self, m: &mut Shell, small: &Station, large: &Station, [a, b]: [&Section; 2]) {
        let mut lp = small.round();
        lp.extend(back(&large.round()));
        let middle = 0.5 * (a.outside() + b.outside());
        m.flat(
            face::TONGUE,
            DVec3::new(middle, 0.0, a.eye().y),
            [DVec3::X, DVec3::Z],
            DVec3::Y,
            without_returns(lp),
        );
    }
}

/// The half plane as it is, no image of it.
const UPRIGHT: Place = Place {
    sense: 1.0,
    turned_over: None,
};

/// The section at one angle: the ends of the belt, the flanks from the slit
/// outwards, the belt.
pub struct Station {
    corners: [VertexId; 2],
    paths: [Vec<EdgeId>; 2],
    across: EdgeId,
}

impl Station {
    /// A flank as the section runs it: outwards at the back, inwards at the
    /// front.
    fn flank(&self, side: usize) -> Vec<CoEdge> {
        let out = forward(&self.paths[side]);
        match side {
            0 => out,
            _ => back(&out),
        }
    }

    /// From the end of the slit at the back round to that at the front.
    fn round(&self) -> Vec<CoEdge> {
        let mut path = self.flank(0);
        path.push(CoEdge::fwd(self.across));
        path.extend(self.flank(1));
        path
    }
}

/// The loop without the edges that are run to and fro.
pub fn without_returns(lp: Vec<CoEdge>) -> Vec<CoEdge> {
    let uses = |c: &CoEdge| lp.iter().filter(|x| x.edge == c.edge).count();
    lp.iter().filter(|c| uses(c) == 1).copied().collect()
}

/// What stays the same all around: the inlet and the walls of the slit, at
/// the four quarters.
struct Walls {
    /// The ends of the slit, `[back, front][quarter]`.
    ends: [[VertexId; 4]; 2],
    /// Arcs at the inlet and at the ends of the slit.
    inner: [[EdgeId; 4]; 2],
    outer: [[EdgeId; 4]; 2],
    /// Lines from the inlet to the ends of the slit.
    spokes: [[EdgeId; 4]; 2],
    /// Lines of the inlet from front to back.
    mouth: [EdgeId; 4],
}

const QUARTERS: [usize; 4] = [0, 1, 2, 3];

impl Walls {
    fn new(m: &mut Shell, scroll: &Scroll) -> Walls {
        let heights = scroll.frame.walls;
        let mut corners = |r: f64| {
            heights.map(|z| QUARTERS.map(|q| m.vertex(DVec2::new(r, z), FRAC_PI_2 * q as f64)))
        };
        let inside = corners(scroll.inner);
        let ends = corners(scroll.frame.base);
        let mut arcs = |v: &[[VertexId; 4]; 2], radius: f64| {
            [0, 1].map(|side| {
                QUARTERS.map(|q| {
                    let start = FRAC_PI_2 * q as f64;
                    let direction = |a: f64| UPRIGHT.at(DVec2::X, a);
                    m.arc(
                        [v[side][q], v[side][(q + 1) % 4]],
                        [
                            DVec3::Z * heights[side],
                            direction(start),
                            direction(start + FRAC_PI_2),
                        ],
                        radius,
                        FRAC_PI_2,
                    )
                })
            })
        };
        let inner = arcs(&inside, scroll.inner);
        let outer = arcs(&ends, scroll.frame.base);
        Walls {
            inner,
            outer,
            spokes: [0, 1].map(|side| QUARTERS.map(|q| m.line(inside[side][q], ends[side][q]))),
            mouth: QUARTERS.map(|q| m.line(inside[1][q], inside[0][q])),
            ends,
        }
    }
}

/// The edge of a surface where its parameter `dir` is `at`.
pub fn iso(
    m: &mut Shell,
    surface: &BsplineSurface,
    dir: usize,
    at: f64,
    [a, b]: [VertexId; 2],
) -> Result<EdgeId, WheelError> {
    let curve = surface
        .iso(dir, at)
        .map_err(|_| WheelError::BadValue("grid"))?;
    let curve = Curve::Bspline(Arc::new(curve));
    Ok(m.solid.add_edge(curve, [0.0, 1.0], a, b, false))
}

/// The belt of a section in the half plane of the tongue: the same curve a
/// surface through its points has as its edge.
pub fn spline(m: &mut Shell, s: &Section, ends: [VertexId; 2]) -> Result<EdgeId, WheelError> {
    let row: Vec<DVec3> = (0..=ACROSS)
        .map(|j| m.place.at(s.belt.at(j as f64 / ACROSS as f64), 0.0))
        .collect();
    // Drawn along the turn a little, to have a surface.
    let grid: Vec<Vec<DVec3>> = (0..=8)
        .map(|i| row.iter().map(|p| *p + DVec3::Y * f64::from(i)).collect())
        .collect();
    let surface = through_grid(&grid)?;
    iso(m, &surface, 0, 0.0, ends)
}
