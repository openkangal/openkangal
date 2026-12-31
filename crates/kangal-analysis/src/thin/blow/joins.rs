// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints of walls, bars and solids in a blow: what of one body is fixed to which triangle of
//! the other (docs/design/walls-in-a-blow.md, "Joints"). Those between walls
//! and those between bars are found as in every study of them.

use super::bars::Bars;
use super::refuse;
use crate::supports::set;
use crate::thin::bars::BarPart;
use crate::thin::faces::{Faces, OnFace};
use crate::thin::mixed::ground::{Foot, Ground};
use crate::thin::mixed::solids::triangles;
use crate::thin::mixed::{MixedPart, SolidPart};
use crate::thin::several::Weld;
use crate::AnalysisError;
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_impact::{Bond, Follow, NodeRef, Study};
use kangal_shell::Place;
use std::collections::BTreeSet;

/// Two solids are bonded where they are nearer than this part of the size of the
/// triangles on their faces: curved faces cut into triangles do not meet.
const REACH: f64 = 0.1;
/// The end of a wall lies on a solid when it is nearer than this part of its
/// thickness, and a side when it is nearer than that one.
const END: f64 = 0.25;
const SIDE: f64 = 0.65;
/// A bar lies on something with its side when its line is nearer than this part of
/// its width.
const ASIDE: f64 = 0.55;

/// Where the places of the model are among the bodies of the engine.
pub(super) struct Seats {
    /// The number of the first solid and that of the first wall.
    pub solids: usize,
    pub walls: usize,
    /// That of the first bar.
    pub bars: usize,
    /// The first point of each wall in the model.
    pub starts: Vec<u32>,
}

impl Seats {
    pub fn of(&self, place: Place) -> NodeRef {
        match place {
            Place::Point(p) => {
                let own = self.starts.partition_point(|s| *s <= p) - 1;
                NodeRef {
                    body: self.walls + own,
                    node: p - self.starts[own],
                }
            }
            Place::Solid { body, node } => NodeRef {
                body: self.solids + body as usize,
                node,
            },
        }
    }
}

/// A body at a joint.
enum Side<'a> {
    Wall {
        faces: &'a Faces<'a>,
        on: Vec<OnFace>,
        /// Its first point in the model.
        first: u32,
    },
    Solid {
        part: &'a SolidPart<'a>,
        skin: Vec<[u32; 3]>,
        /// Its number among the solids.
        body: u32,
    },
    Bar {
        part: &'a BarPart<'a>,
        /// Its number among the bars.
        bar: usize,
        faces: &'a [FaceId],
        lines: &'a Bars,
    },
}

/// Nodes that touch, and what lies under them.
type Feet = Vec<(NodeRef, Foot)>;

struct Joining<'a> {
    study: &'a mut Study,
    seats: &'a Seats,
    /// Nodes that are held, those that are fixed to others, and those that carry
    /// them.
    held: BTreeSet<(usize, u32)>,
    fixed: BTreeSet<(usize, u32)>,
    carries: BTreeSet<(usize, u32)>,
    made: usize,
    busy: usize,
}

fn of(node: NodeRef) -> (usize, u32) {
    (node.body, node.node)
}

/// Joins what the welds name, but for those between two walls or two bars. The names of the
/// joints behind the bonds between solids.
pub(super) fn join(
    study: &mut Study,
    (parts, welds): (&[MixedPart], &[Weld]),
    (seats, of_parts): (&Seats, &[usize]),
    (walls, of_walls): (&[Faces], &[usize]),
    lines: &Bars,
) -> Result<Vec<String>, AnalysisError> {
    let mut own = Joining {
        held: study.holds.iter().map(|h| (h.body, h.node)).collect(),
        fixed: study.follows.iter().map(|f| of(f.node)).collect(),
        carries: BTreeSet::new(),
        made: 0,
        busy: 0,
        seats,
        study,
    };
    for follow in &own.study.follows {
        own.carries.extend(follow.of.map(|n| (follow.body, n)));
    }
    let mut bonds = Vec::new();
    for weld in welds {
        let [a, b] = weld.bodies;
        if a == b || a.max(b) >= parts.len() {
            return Err(AnalysisError::BadInput("the bodies of a weld"));
        }
        let side = |k: usize| -> Result<Side, AnalysisError> {
            let (n, faces) = (weld.bodies[k], &weld.faces[k]);
            Ok(match &parts[n] {
                MixedPart::Solid(part) => Side::Solid {
                    skin: triangles(&part.mesh.mesh, faces)?,
                    body: (of_parts[n] - seats.solids) as u32,
                    part,
                },
                MixedPart::Bar(part) => Side::Bar {
                    part,
                    bar: of_parts[n] - seats.bars,
                    faces,
                    lines,
                },
                MixedPart::Wall { .. } => {
                    let own = of_walls.iter().position(|w| *w == n);
                    let own = own.ok_or(AnalysisError::BadInput("the bodies of a weld"))?;
                    let on = faces.iter().map(|f| walls[own].on(*f));
                    Side::Wall {
                        faces: &walls[own],
                        on: on.collect::<Result<_, _>>()?,
                        first: seats.starts[own],
                    }
                }
            })
        };
        (own.made, own.busy) = (0, 0);
        match (side(0)?, side(1)?) {
            (Side::Wall { .. }, Side::Wall { .. }) | (Side::Bar { .. }, Side::Bar { .. }) => {
                continue
            }
            (bar @ Side::Bar { .. }, other) | (other, bar @ Side::Bar { .. }) => {
                own.hang(&bar, &other, weld.gap);
            }
            (
                Side::Solid {
                    skin: s,
                    part,
                    body,
                },
                Side::Solid {
                    skin: t,
                    part: other,
                    body: on,
                },
            ) => {
                own.bond([(part, s, body, 0), (other, t, on, 1)], weld);
                if own.made > 0 {
                    bonds.push(weld.name.clone());
                }
            }
            (wall, solid) => own.fix(&wall, &solid, weld.gap),
        }
        if own.made == 0 {
            return refuse(match own.busy {
                0 => format!("{}: its faces do not lie on each other", weld.name),
                _ => format!(
                    "{}: what it joins is held, or joined to something else, already: hold only \
                     one of both bodies there",
                    weld.name
                ),
            });
        }
    }
    Ok(bonds)
}

fn at(part: &SolidPart, node: u32) -> DVec3 {
    DVec3::from(part.mesh.mesh.nodes[node as usize])
}

fn nodes(skin: &[[u32; 3]]) -> BTreeSet<u32> {
    skin.iter().flatten().copied().collect()
}

/// The mean side of the triangles of a skin.
fn size(part: &SolidPart, skin: &[[u32; 3]]) -> f64 {
    let area = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|n| at(part, n));
        0.5 * (b - a).cross(c - a).length()
    };
    (2.3 * skin.iter().map(area).sum::<f64>() / skin.len().max(1) as f64).sqrt()
}

impl Joining<'_> {
    /// Fixes the end of a wall to a solid, or a wall and a solid that lie on each
    /// other: the finer one follows.
    fn fix(&mut self, one: &Side, other: &Side, gap: f64) {
        let (Side::Wall { faces, on, first }, Side::Solid { part, skin, body }) =
            (match (one, other) {
                (Side::Solid { .. }, _) => (other, one),
                _ => (one, other),
            })
        else {
            return;
        };
        let ground = Ground::of_skin(&part.mesh.mesh, *body, skin);
        let below = |points: BTreeSet<u32>, part: f64| -> Feet {
            let own = points.into_iter().filter_map(|p| {
                let n = p as usize;
                let x = faces.middle.points[n] + faces.normals[n] * faces.aside(p);
                let foot = ground.under(x, part * faces.reach_at(p) + gap)?;
                Some((self.seats.of(Place::Point(p + first)), foot))
            });
            own.collect()
        };
        let mut ends = BTreeSet::new();
        let mut sides = BTreeSet::new();
        for own in on {
            match own {
                OnFace::End(_) => ends.extend(own.points(faces.middle)),
                OnFace::Side(_) => sides.extend(own.points(faces.middle)),
            }
        }
        self.follow(below(ends, END));
        if sides.is_empty() {
            return;
        }
        let wall = Ground::of_walls(faces, *first, on);
        let laid = nodes(skin).into_iter().filter_map(|node| {
            let foot = wall.under(at(part, node), gap)?;
            Some((self.seats.of(Place::Solid { body: *body, node }), foot))
        });
        let laid: Feet = laid.collect();
        let lies = below(sides, SIDE);
        self.follow(if laid.len() > lies.len() { laid } else { lies });
    }

    /// Fixes a bar to a wall or a solid: its ends, or every point of it that lies
    /// there with its side.
    fn hang(&mut self, bar: &Side, other: &Side, gap: f64) {
        let Side::Bar {
            part,
            bar,
            faces,
            lines,
        } = bar
        else {
            return;
        };
        let ground = match other {
            Side::Solid { part, skin, body } => Ground::of_skin(&part.mesh.mesh, *body, skin),
            Side::Wall { faces, on, first } => {
                // At the end of a wall too it is its elements that hold.
                let all = on.iter().map(|f| match f {
                    OnFace::End(rims) => {
                        OnFace::Side(rims.iter().map(|r| (r.shell, true)).collect())
                    }
                    side => side.clone(),
                });
                Ground::of_walls(faces, *first, &all.collect::<Vec<_>>())
            }
            Side::Bar { .. } => return,
        };
        let points = &lines.bars[*bar].1.points;
        let last = points.len() - 1;
        let is_on = |end: usize| part.shape.end_faces[end].iter().any(|f| faces.contains(f));
        let ends: Vec<usize> = (0..2).filter(|e| is_on(*e)).map(|e| e * last).collect();
        let (nodes, reach) = match ends.is_empty() {
            true => ((0..=last).collect(), ASIDE * part.shape.width()),
            false => (ends, 0.1 * part.shape.width()),
        };
        let feet = nodes.into_iter().filter_map(|n| {
            let foot = ground.under(points[n], reach + gap)?;
            // What is one with others moves by the one that leads.
            let (bar, node) = lines.root((*bar, n as u32));
            let body = self.seats.bars + bar;
            Some((NodeRef { body, node }, foot))
        });
        let feet: Feet = feet.collect();
        self.follow(feet);
    }

    fn follow(&mut self, feet: Feet) {
        for (node, foot) in feet {
            let [a, b, c] = foot.of.map(|o| self.seats.of(o.0));
            let taken = self.is_bound(node) || self.carries.contains(&of(node));
            // One that is held can carry.
            if taken || [a, b, c].iter().any(|n| self.fixed.contains(&of(*n))) {
                self.busy += 1;
                continue;
            }
            self.fixed.insert(of(node));
            self.carries.extend([a, b, c].map(of));
            self.study.follows.push(Follow {
                node,
                body: a.body,
                of: [a.node, b.node, c.node],
                shares: foot.of.map(|o| o.1),
            });
            self.made += 1;
        }
    }

    fn is_bound(&self, node: NodeRef) -> bool {
        self.held.contains(&of(node)) || self.fixed.contains(&of(node))
    }

    /// Two solids with their skins, their numbers and which side of the joint
    /// each is.
    fn bond(&mut self, sides: [(&SolidPart, Vec<[u32; 3]>, u32, usize); 2], weld: &Weld) {
        let [a, b] = &sides;
        let (first, second) = match nodes(&a.1).len() >= nodes(&b.1).len() {
            true => (a, b),
            false => (b, a),
        };
        let reach = REACH * size(second.0, &second.1) + weld.gap;
        let ground = Ground::of_skin(&second.0.mesh.mesh, second.2, &second.1);
        for node in nodes(&first.1) {
            if ground.under(at(first.0, node), reach).is_none() {
                continue;
            }
            let body = first.2;
            match self.is_bound(self.seats.of(Place::Solid { body, node })) {
                true => self.busy += 1,
                false => self.made += 1,
            }
        }
        if self.made == 0 {
            return;
        }
        let faces = |own: &(&SolidPart, Vec<[u32; 3]>, u32, usize)| -> (usize, Vec<(u32, u8)>) {
            let sets = &own.0.mesh.mesh.side_sets;
            let all = weld.faces[own.3]
                .iter()
                .filter_map(|f: &FaceId| sets.get(&set(*f)));
            (
                self.seats.solids + own.2 as usize,
                all.flatten().copied().collect(),
            )
        };
        let (first, second) = (faces(first), faces(second));
        // What is joined does not touch besides.
        self.study.apart.push([first.0, second.0]);
        self.study.bonds.push(Bond {
            first,
            second,
            reach,
        });
    }
}
