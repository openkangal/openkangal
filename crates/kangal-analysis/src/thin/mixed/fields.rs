// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fields of walls, bars and solids, body after body in their order.

use super::MixedPart;
use crate::compute::{largest, stresses, unloaded};
use crate::loads::free_strain;
use crate::refine::error_of;
use crate::skin::skin;
use crate::structure::BodyRange;
use crate::thin::bars::on_skin;
use crate::thin::in_words;
use crate::thin::on_beams::at_rest;
use crate::{AnalysisError, Extreme, Watch};
use glam::DVec3;
use kangal_shell::pipe::PipeWall;
use kangal_shell::view::{beam_skin, BeamSkin, ShellBody};
use kangal_shell::{BeamForces, Model, Rest};
use std::ops::Range;

/// Stretches a beam is drawn with.
const DRAWN: usize = 2;
/// Under a triangle that is on no wall.
const NO_WALL: u32 = u32::MAX;

/// What a body is in the model.
#[derive(Clone, Debug)]
pub(super) enum Kind {
    /// Its shells.
    Wall(Range<usize>),
    /// Its beams.
    Bar(Range<usize>),
    /// Its number.
    Solid(usize),
}

/// The skins of all bodies.
pub(super) struct View {
    pub nodes: Vec<DVec3>,
    pub skin: Vec<[u32; 3]>,
    /// The shell under each triangle.
    pub under: Vec<u32>,
    pub bodies: Vec<BodyRange>,
    pub thickness: Vec<f64>,
    pub elements: usize,
    walls: Option<ShellBody>,
    /// Of each body, its nodes among those of its kind.
    from: Vec<(Kind, Range<usize>)>,
}

fn beams(model: &Model, values: &[f64], forces: &[BeamForces]) -> Result<BeamSkin, AnalysisError> {
    beam_skin(model, values, forces, DRAWN).map_err(in_words)
}

/// The displacements of the nodes of a solid among the unknowns of the model.
fn of_solid<'v>(model: &Model, values: &'v [f64], body: usize) -> &'v [f64] {
    let nodes = |n: &kangal_shell::Solid| n.mesh.nodes.len();
    let before: usize = model.solids[..body].iter().map(nodes).sum();
    let first = 6 * model.points.len() + 3 * before;
    &values[first..first + 3 * nodes(&model.solids[body])]
}

impl View {
    pub fn new(model: &Model, kinds: &[Kind]) -> Result<View, AnalysisError> {
        let walls = ShellBody::new(model).map_err(in_words)?;
        let bars = beams(model, &vec![0.0; model.unknowns()], &[])?;
        let (mut wall_nodes, mut wall_skin, mut wall_under) = (Vec::new(), Vec::new(), Vec::new());
        let mut thickness = Vec::new();
        if let Some(own) = &walls {
            wall_nodes = own.mesh.nodes.iter().copied().map(DVec3::from).collect();
            wall_skin = skin(&own.mesh);
            let faces = own.mesh.outer_faces().into_iter();
            wall_under = faces
                .map(|(element, _)| own.shells[element as usize])
                .collect();
            thickness = own.thickness(model);
        }
        let mut out = View {
            nodes: Vec::new(),
            skin: Vec::new(),
            under: Vec::new(),
            bodies: Vec::new(),
            thickness: Vec::new(),
            elements: model.shells.len() + model.beams.len(),
            walls,
            from: Vec::new(),
        };
        for kind in kinds {
            let first = [out.nodes.len(), out.skin.len()];
            let own = match kind {
                Kind::Wall(shells) => {
                    // Shells, and with them nodes and triangles, come body by body.
                    let is_own = |t: &usize| shells.contains(&(wall_under[*t] as usize));
                    let triangles: Vec<usize> = (0..wall_skin.len()).filter(is_own).collect();
                    let nodes = triangles.iter().flat_map(|t| wall_skin[*t]);
                    let (low, high) = nodes.fold((u32::MAX, 0), |(l, h), n| (l.min(n), h.max(n)));
                    let nodes = low.min(high) as usize..high as usize + 1;
                    out.skin.extend(triangles.iter().map(|t| {
                        wall_skin[*t].map(|n| (n as usize - nodes.start + first[0]) as u32)
                    }));
                    out.under.extend(triangles.iter().map(|t| wall_under[*t]));
                    out.nodes.extend(&wall_nodes[nodes.clone()]);
                    out.thickness.extend(&thickness[nodes.clone()]);
                    nodes
                }
                Kind::Bar(own) => {
                    let at = |beam: usize| bars.beams.partition_point(|b| (*b as usize) < beam);
                    let nodes = at(own.start)..at(own.end);
                    let is_own = |t: &&[u32; 3]| nodes.contains(&(t[0] as usize));
                    let triangles = bars.triangles.iter().filter(is_own);
                    out.skin.extend(
                        triangles.map(|t| t.map(|n| (n as usize - nodes.start + first[0]) as u32)),
                    );
                    out.nodes.extend(&bars.points[nodes.clone()]);
                    nodes
                }
                Kind::Solid(body) => {
                    let mesh = &model.solids[*body].mesh;
                    out.elements += mesh.element_count();
                    out.skin
                        .extend(skin(mesh).iter().map(|t| t.map(|n| n + first[0] as u32)));
                    out.nodes
                        .extend(mesh.nodes.iter().copied().map(DVec3::from));
                    0..mesh.nodes.len()
                }
            };
            out.under.resize(out.skin.len(), NO_WALL);
            out.thickness.resize(out.nodes.len(), 0.0);
            out.bodies.push(BodyRange {
                nodes: first[0]..out.nodes.len(),
                skin: first[1]..out.skin.len(),
            });
            out.from.push((kind.clone(), own));
        }
        Ok(out)
    }

    pub fn largest(&self, values: impl Iterator<Item = f64>) -> Extreme {
        largest(&self.nodes, values)
    }

    /// The displacement of every node for the unknowns of the model.
    pub fn moved(&self, model: &Model, values: &[f64]) -> Result<Vec<DVec3>, AnalysisError> {
        let walls = self.walls.as_ref().map(|w| w.moved(values));
        let walls = walls.unwrap_or_default();
        let bars = beams(model, values, &[])?.moved;
        let mut out = Vec::with_capacity(self.nodes.len());
        for (kind, own) in &self.from {
            match kind {
                Kind::Wall(_) => out.extend(&walls[own.clone()]),
                Kind::Bar(_) => out.extend(&bars[own.clone()]),
                Kind::Solid(body) => {
                    let own = of_solid(model, values, *body);
                    out.extend(own.chunks_exact(3).map(DVec3::from_slice));
                }
            }
        }
        Ok(out)
    }

    /// The stress at every node, in the walls of `pipes` that of a pipe, and how far that of the solids is off, percent.
    pub fn stress(
        &self,
        (model, rest, pipes): (&Model, &Rest, &[Option<PipeWall>]),
        parts: &[MixedPart],
        watch: &Watch,
    ) -> Result<(Vec<[f64; 6]>, f64), AnalysisError> {
        let walls = self.walls.as_ref().map(|w| w.stress(model, rest));
        let walls = walls.unwrap_or_default();
        let bars = match model.beams.is_empty() {
            true => Vec::new(),
            false => {
                let skin = beams(model, rest.values(), &rest.beams)?;
                let mut field = at_rest(model, rest, &skin, Vec::new());
                on_skin(model, &rest.beams, pipes, &skin, &mut field);
                field.stress
            }
        };
        let mut off = 0.0f64;
        let mut out = Vec::with_capacity(self.nodes.len());
        for ((kind, own), part) in self.from.iter().zip(parts) {
            match (kind, part) {
                (Kind::Wall(_), _) => out.extend(&walls[own.clone()]),
                (Kind::Bar(_), _) => out.extend(&bars[own.clone()]),
                (Kind::Solid(body), MixedPart::Solid(part)) => {
                    let mesh = &model.solids[*body].mesh;
                    let displacement = of_solid(model, rest.values(), *body).to_vec();
                    let error = error_of(
                        part.material,
                        &part.loads,
                        mesh,
                        &displacement,
                        &watch.stopped,
                    );
                    off = kangal_field::larger(off, error.map_or(0.0, |e| e.percent()));
                    let solution = kangal_fe::Solution {
                        reaction: vec![0.0; displacement.len()],
                        displacement,
                    };
                    let free = free_strain(&part.loads);
                    let problem = unloaded(part.material);
                    out.extend(stresses(mesh, &problem, &solution, free, &watch.stopped)?);
                }
                _ => return Err(AnalysisError::BadInput("a body")),
            }
        }
        Ok((out, off))
    }
}
