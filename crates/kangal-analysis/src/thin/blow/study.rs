// SPDX-License-Identifier: AGPL-3.0-or-later
//! A blow on thin parts as a study of `kangal-impact`.

use super::bars::{bars, Lined, On};
use super::drawn::rims;
use super::joins::{join, Seats};
use super::stands::Stands;
use super::{refuse, BlowAsked, Striker};
use crate::frequency::TONNE_PER_MM3;
use crate::thin::mixed::{among, solids, MixedPart, SolidPart};
use crate::thin::several::{whole, Weld};
use crate::thin::{ThinPart, Wall};
use crate::{AnalysisError, Material};
use glam::DVec3;
use kangal_fe::nonlinear::{Hardening, Law};
use kangal_field::generate::{box_tet4, linspace};
use kangal_impact::{Body, End, Floor, Follow, Hold, Meet, NodeRef, Settings, Study, Wall as Thin};
use kangal_shell::{Link, Place};

pub(super) struct Made {
    pub study: Study,
    /// The number of each part among the bodies of the engine.
    pub seats: Vec<usize>,
    /// The joints behind the bonds.
    pub bonds: Vec<String>,
    pub notes: Vec<String>,
    /// The bars as they are drawn, in the order of the parts.
    pub lines: Vec<Lined>,
}

pub(super) fn law(material: Material, yields: Option<Hardening>) -> Law {
    let Material { young, poisson } = material;
    match yields {
        Some(hardening) => Law::Plastic {
            young,
            poisson,
            hardening,
        },
        None => Law::Elastic { young, poisson },
    }
}

/// Said of a wall or a bar whose yield limit moves.
pub(super) fn falls_back(name: &str) -> String {
    format!(
        "{name}: its yield limit grows alike both ways here; that it falls when a wall or a bar \
         is bent back is left out"
    )
}

/// What the parts take up in space.
#[derive(Default)]
struct Room {
    /// Places with what lies around them on each side.
    places: Vec<(DVec3, f64)>,
}

impl Room {
    /// From where to where it goes along `axis`.
    fn span(&self, axis: DVec3) -> (f64, f64) {
        let none = (f64::INFINITY, f64::NEG_INFINITY);
        self.places.iter().fold(none, |(low, high), (x, half)| {
            let at = x.dot(axis);
            (low.min(at - half), high.max(at + half))
        })
    }
}

/// The study of the engine: the block, when there is one, then the solids, then
/// the walls, then the bars, each in the order of the parts.
pub(super) fn study(
    parts: &[MixedPart],
    welds: &[Weld],
    asked: &BlowAsked,
    toward: DVec3,
) -> Result<Made, AnalysisError> {
    let mut walls = Vec::new();
    let mut of_walls = Vec::new();
    let mut of_solids: Vec<(usize, &SolidPart)> = Vec::new();
    let (mut of_bars, mut bar_parts) = (Vec::new(), Vec::new());
    for (n, part) in parts.iter().enumerate() {
        match part {
            MixedPart::Wall { part, .. } => {
                of_walls.push(n);
                walls.push(ThinPart {
                    case: part.case.clone(),
                    ..*part
                });
            }
            MixedPart::Solid(part) => of_solids.push((n, part)),
            MixedPart::Bar(part) => {
                of_bars.push(n);
                bar_parts.push(part.clone());
            }
        }
    }
    let own = whole(&walls, &among(welds, &of_walls))?;
    let (mut model, starts, faces) = (own.model, own.starts, own.walls);
    for (_, part) in &of_solids {
        let mut held = vec![Vec::new(); part.restraints.len()];
        let own = solids::add(&mut model, &mut Vec::new(), &mut held, part);
        own.map_err(|e| match e {
            AnalysisError::Condition(why) => {
                AnalysisError::Condition(format!("{}: {why}", part.name))
            }
            e => e,
        })?;
    }
    let stands = Stands::of(&model)?;
    let bonded = among(welds, &of_bars);
    let lines = bars(&bar_parts, (&of_bars, &bonded), asked)?;
    let is_held = !stands.moves.is_empty() || !lines.moves.is_empty();
    if asked.striker == Striker::Wall && is_held {
        return refuse(
            "parts that fly cannot be held: take the restraints away, or let a block strike the \
             part",
        );
    }
    let mut settings = Settings::until(asked.time);
    settings.end = End::Time(asked.time);
    (settings.samples, settings.frames) = (asked.samples, asked.frames);
    let mut out = Study::new(Vec::new(), settings);
    (out.friction, out.itself) = (asked.friction, true);
    let mut notes = lines.notes.clone();
    let mut room = Room::default();
    let blocks = usize::from(asked.striker != Striker::Wall);
    let mut seats = vec![0; parts.len()];
    for (k, (n, part)) in of_solids.iter().enumerate() {
        seats[*n] = blocks + k;
        let mesh = kangal_field::Mesh::clone(&part.mesh.mesh);
        let nodes = mesh.nodes.iter().copied().map(DVec3::from);
        room.places.extend(nodes.map(|x| (x, 0.0)));
        let law = law(part.material, asked.yields[*n].clone());
        let density = part.density * TONNE_PER_MM3;
        out.bodies.push(Body::new(part.name, mesh, law, density));
    }
    for ((part, n), start) in walls.iter().zip(&of_walls).zip(&starts) {
        let Wall::Even { material } = &part.case.wall else {
            continue;
        };
        seats[*n] = blocks + of_solids.len() + out.walls.len();
        let middle = &part.mesh.middle;
        let yields = asked.yields[*n].clone();
        if yields.as_ref().is_some_and(|h| h.kinematic != 0.0) {
            notes.push(falls_back(part.name));
        }
        let law = law(*material, yields.map(|h| h.moving(0.0)));
        let points = middle.points.iter().map(DVec3::to_array).collect();
        let mesh = (points, middle.triangles.clone());
        let mut own = Thin::new(part.name, mesh, 1.0, law, part.density * TONNE_PER_MM3);
        own.thickness.clone_from(&middle.thickness);
        own.layers = asked.points;
        for [a, b] in rims(&middle.triangles) {
            let along = middle.points[b as usize] - middle.points[a as usize];
            let along = along.normalize_or_zero();
            if [a, b]
                .iter()
                .all(|p| stands.is_still(start.point + p, along))
            {
                own.still.push([a, b]);
            }
        }
        for (t, h) in middle.triangles.iter().zip(&middle.thickness) {
            let corners = t.iter().map(|n| middle.points[*n as usize]);
            room.places.extend(corners.map(|x| (x, 0.5 * h)));
        }
        out.walls.push(own);
    }
    let first_bar = blocks + of_solids.len() + out.walls.len();
    for (k, ((bar, line), n)) in lines.bars.iter().zip(&of_bars).enumerate() {
        seats[*n] = first_bar + k;
        let half = bar.section.radius;
        room.places.extend(line.points.iter().map(|x| (*x, half)));
        out.bars.push(bar.clone());
    }
    strike(&mut out, &room, asked, toward);
    let bar_node = |(bar, node): On| NodeRef {
        body: first_bar + bar,
        node,
    };
    out.meets
        .extend(lines.leads.iter().map(|(goes, leads)| Meet {
            node: bar_node(*goes),
            with: bar_node(*leads),
        }));
    out.holds.extend(lines.moves.iter().map(|(on, d)| {
        let NodeRef { body, node } = bar_node(*on);
        Hold {
            body,
            node,
            direction: d.to_array(),
            speed: None,
        }
    }));
    let seat = Seats {
        solids: blocks,
        walls: blocks + of_solids.len(),
        starts: starts.iter().map(|s| s.point).collect(),
        bars: first_bar,
    };
    for (place, directions) in &stands.moves {
        let NodeRef { body, node } = seat.of(*place);
        out.holds.extend(directions.iter().map(|d| Hold {
            body,
            node,
            direction: d.to_array(),
            speed: None,
        }));
    }
    for link in &model.links {
        let Link::Follow { place, of } = link else {
            continue;
        };
        let [(a, u), (b, v), (c, w)] = of[..] else {
            return Err(AnalysisError::BadInput("what a point of a wall hangs on"));
        };
        let [a, b, c] = [a, b, c].map(|p| seat.of(Place::Point(p)));
        out.follows.push(Follow {
            node: seat.of(*place),
            body: a.body,
            of: [a.node, b.node, c.node],
            shares: [u, v, w],
        });
    }
    let bonds = join(
        &mut out,
        (parts, welds),
        (&seat, &seats),
        (&faces, &of_walls),
        &lines,
    )?;
    Ok(Made {
        study: out,
        seats,
        bonds,
        notes,
        lines: lines.bars.into_iter().map(|b| b.1).collect(),
    })
}

/// Lets the parts fly against a wall, or a block against them.
fn strike(out: &mut Study, room: &Room, asked: &BlowAsked, toward: DVec3) {
    let velocity = (asked.speed * toward).to_array();
    let (low, high) = room.span(toward);
    // Right-handed with the way of the block, or its elements lie inside out.
    let one = toward.any_orthonormal_vector();
    let two = toward.cross(one);
    match asked.striker {
        Striker::Wall => {
            out.bodies.iter_mut().for_each(|b| b.velocity = velocity);
            out.walls.iter_mut().for_each(|w| w.velocity = velocity);
            out.bars.iter_mut().for_each(|b| b.velocity = velocity);
            out.floors.push(Floor {
                point: (high * toward).to_array(),
                normal: (-toward).to_array(),
                friction: asked.friction,
            });
        }
        Striker::Block { mass } => {
            // Half as wide again as the parts, so that what folds outward meets it
            // too.
            let span = |axis: DVec3| {
                let (from, to) = room.span(axis);
                (0.5 * (from + to), 0.75 * (to - from))
            };
            let ((u, a), (v, b)) = (span(one), span(two));
            let half = a.max(b).max(0.5 * (high - low));
            let thick = 0.5 * half;
            let across = |m: f64| linspace(m - half, m + half, 1);
            let mut mesh = box_tet4(&across(u), &across(v), &linspace(low - thick, low, 1));
            for x in &mut mesh.nodes {
                *x = (x[0] * one + x[1] * two + x[2] * toward).to_array();
            }
            let volume = 4.0 * half * half * thick;
            let steel = Law::Elastic {
                young: 210_000.0,
                poisson: 0.3,
            };
            // kg to t.
            let nodes = mesh.nodes.len() as u32;
            let block = Body::new("block", mesh, steel, 1e-3 * mass / volume);
            out.bodies.insert(0, block.moving(velocity));
            out.rigid.push(0);
            for (node, axis) in (0..nodes).flat_map(|n| [(n, one), (n, two)]) {
                out.holds.push(Hold {
                    body: 0,
                    node,
                    direction: axis.to_array(),
                    speed: None,
                });
            }
            out.watched.push(NodeRef { body: 0, node: 0 });
        }
    }
}
