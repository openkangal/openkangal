// SPDX-License-Identifier: AGPL-3.0-or-later
//! The last way to a mesh, for a part no other way could mesh: tetrahedra
//! between two grids of cubes, cut by the skin of the part. It needs to know
//! only what is inside, so it always ends with sound elements. It is not
//! exact, and the mesh says by how much; a part it cannot show is refused.
//!
//! Design: `docs/design/mesh-in-any-case.md`.

mod close;
mod cut;
mod edges;
mod lattice;
mod output;
mod places;
mod skin;
mod told;

use crate::failure::FailedIn;
use crate::stop::{stoppable, triangles_of};
use crate::work::{MeshStage, Work};
use crate::{Failure, HashMap, MeshError, MeshOptions, Order, VolumeMesh};
use cut::{Side, Tets};
use edges::Fit;
use glam::DVec3;
use kangal_geom::brep::{EdgeId, FaceId, Solid};
use kangal_voxel::triangle_tree::{Tree, Triangle};
use lattice::{Cutting, Lattice, Level};
use skin::Skin;
use std::collections::BTreeMap;

/// A mesh is made in any case, if need be one that follows the part only nearly
/// and has one size of elements.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InAnyCase {
    /// Gaps narrower than this are filled.
    pub gaps: Option<f64>,
    /// Faces and edges a load or support stands on: without them there is no mesh.
    pub faces: Vec<FaceId>,
    pub edges: Vec<EdgeId>,
}

/// The first note of such a mesh begins with it.
pub const NOT_EXACT: &str = "NOT EXACT";

/// The sizes tried, as parts of the one asked for: walls thinner than about one
/// and a half elements tear.
const SIZES: [f64; 3] = [1.0, 0.6, 0.36];
/// A volume this near to the part's needs no finer mesh,
const NEAR: f64 = 0.03;
/// and one farther off than this is no mesh of it.
const FAR: f64 = 0.1;
/// The distance told about, as a part of the element size.
const TOLD: f64 = 0.1;
/// The part of an edge with a load on it that has to be there.
const KEPT: f64 = 0.8;
/// The most points of the lattice.
const MOST_POINTS: f64 = 4e7;

/// A mesh by this way, before it is judged.
struct Made {
    size: f64,
    mesh: Tets,
    sides: Vec<Side>,
    fit: Fit,
    /// The edges of the mesh on those of the part.
    edges: BTreeMap<(u32, u32), usize>,
    /// Volume against that of the part, less one.
    off: f64,
    lumps: usize,
    /// The faces that have no side.
    lost: Vec<FaceId>,
}

struct Last<'a> {
    solid: &'a Solid,
    skin: Skin,
    opts: &'a MeshOptions,
    how: &'a InAnyCase,
}

/// Meshes `solid` so; `why` is what kept the others from it.
pub(crate) fn run(
    solid: &Solid,
    opts: &MeshOptions,
    how: &InAnyCase,
    why: &MeshError,
) -> Result<VolumeMesh, MeshError> {
    // What the others worked is not counted against it.
    let own = MeshOptions {
        work: Work::new(opts.tell),
        ..opts.clone()
    };
    let shown = triangles_of(solid, &own)?;
    let of = |t: &kangal_geom::geom::Tri| (t.p, t.face);
    let (triangles, faces) = shown.tris.iter().map(of).unzip();
    let skin = stoppable(&own, || Skin::new(triangles, faces))?;
    let skin = skin.ok_or_else(|| MeshError::Surface("the solid has no faces".into()))?;
    let step = own.size * SIZES[2] / 4.0;
    let skin = stoppable(&own, || skin.with_edges(solid, &how.edges, step))?;
    let last = Last {
        solid,
        skin,
        opts: &own,
        how,
    };
    last.mesh(why)
}

impl Last<'_> {
    fn mesh(&self, why: &MeshError) -> Result<VolumeMesh, MeshError> {
        if self.skin.volume <= 0.0 {
            return Err(self.fail("the faces do not enclose a volume", Vec::new(), DVec3::ZERO));
        }
        let closed = match self.how.gaps {
            Some(width) if width > 0.0 => Some(close::Closed::new(&self.skin, width, self.opts)?),
            _ => None,
        };
        let mut best: Option<Made> = None;
        for (n, part) in SIZES.into_iter().enumerate() {
            self.opts.work.rough(n);
            let size = self.opts.size * part;
            let made = match &closed {
                Some(level) => self.made(level, size),
                None => self.made(&self.skin, size),
            };
            match made {
                Ok(made) => {
                    let good = self.is_good(&made);
                    best = Some(made);
                    if good {
                        break;
                    }
                }
                // The coarser one is there.
                Err(MeshError::TooManyNodes(_)) if best.is_some() => break,
                Err(e) => return Err(e),
            }
        }
        let made = best.ok_or(MeshError::TooManyNodes(self.opts.max_nodes))?;
        self.opts.work.stage(MeshStage::Check);
        let [out, lost] = self.distances(&made)?;
        self.check(&made, &lost)?;
        let mut mesh = output::output(&made.mesh, &made.sides, &made.fit, &made.edges, self.opts);
        mesh.stats.notes = self.notes(&made, why, &out, &lost);
        Ok(mesh)
    }

    fn made(&self, level: &impl Level, size: f64) -> Result<Made, MeshError> {
        let span = (self.skin.high - self.skin.low) / size + 4.0;
        let points = 2.0 * span.element_product();
        if points.is_nan() || points > MOST_POINTS {
            return Err(MeshError::TooManyNodes(self.opts.max_nodes));
        }
        let lattice = Lattice::around(self.skin.low, self.skin.high, size);
        let cutting = Cutting::new(level, lattice, self.opts)?;
        let mut mesh = cutting.elements(level, self.opts)?;
        drop(cutting);
        let sides = mesh.skin();
        let fit = edges::fit(&mut mesh, &self.skin, &sides, size, self.opts)?;
        let nodes = match self.opts.order {
            Order::Linear => mesh.points.len(),
            Order::Quadratic => mesh.points.len() + mesh.edges().len(),
        };
        if nodes > self.opts.max_nodes {
            return Err(MeshError::TooManyNodes(self.opts.max_nodes));
        }
        let creases = self.skin.creases.iter();
        let ends: HashMap<usize, [usize; 2]> = creases.map(|c| (c.edge, c.ends)).collect();
        let edges = output::on_edges(&sides, &fit, &ends);
        let mut there = vec![false; self.solid.faces.len()];
        for f in &fit.faces {
            there[*f as usize] = true;
        }
        Ok(Made {
            size,
            off: mesh.volume() / self.skin.volume - 1.0,
            lumps: lumps(&mesh),
            lost: (0..there.len()).filter(|f| !there[*f]).collect(),
            edges,
            mesh,
            sides,
            fit,
        })
    }

    /// The first face or edge with something on it that is not in the mesh.
    fn needed_and_lost(&self, made: &Made) -> Option<(Vec<FaceId>, Vec<EdgeId>)> {
        let face = self.how.faces.iter().find(|f| made.lost.contains(f));
        if let Some(face) = face {
            return Some((vec![*face], Vec::new()));
        }
        let edge = self.how.edges.iter().find(|&&edge| {
            let Some(crease) = self.skin.creases.iter().find(|c| c.edge == edge) else {
                return true;
            };
            let long: f64 = crease.line.windows(2).map(|w| w[0].distance(w[1])).sum();
            let own = made.edges.iter().filter(|e| *e.1 == edge);
            let at = |v: u32| made.mesh.points[v as usize];
            let there: f64 = own.map(|((a, b), _)| at(*a).distance(at(*b))).sum();
            there < KEPT * long
        });
        edge.map(|e| (Vec::new(), vec![*e]))
    }

    /// Is the volume within `limit` of that of the part? Gaps that are closed add to it.
    fn has_volume(&self, made: &Made, limit: f64) -> bool {
        made.off > -limit && (made.off < limit || self.how.gaps.is_some())
    }

    /// No piece torn off or lost; closed gaps may join some.
    fn has_lumps(&self, made: &Made) -> bool {
        let own = self.solid.lumps.len().max(1);
        made.lumps == own || (self.how.gaps.is_some() && (1..own).contains(&made.lumps))
    }

    fn is_good(&self, made: &Made) -> bool {
        self.has_volume(made, NEAR) && self.has_lumps(made) && self.needed_and_lost(made).is_none()
    }

    /// The mesh from the part, and the part from the mesh.
    fn distances(&self, made: &Made) -> Result<[told::Away; 2], MeshError> {
        if made.sides.is_empty() {
            return Err(self.torn(made, self.skin.triangles[0][0], Vec::new()));
        }
        let at = |v: u32| made.mesh.points[v as usize];
        let own: Vec<Triangle> = made.sides.iter().map(|s| s.nodes.map(at)).collect();
        let limit = TOLD * made.size;
        let out = told::away(&own, &self.skin.tree, limit, limit, self.opts)?;
        let tree = Tree::new(own);
        let lost = told::away(&self.skin.triangles, &tree, limit, limit, self.opts)?;
        Ok([out, lost])
    }

    fn check(&self, made: &Made, lost: &told::Away) -> Result<(), MeshError> {
        if let Some((faces, edges)) = self.needed_and_lost(made) {
            let at = match (faces.first(), edges.first()) {
                (Some(f), _) => {
                    let own = self.skin.faces.iter().position(|g| *g as usize == *f);
                    own.map(|t| self.skin.triangles[t][0])
                }
                (_, Some(e)) => {
                    let own = self.solid.edges.get(*e);
                    own.map(|e| e.eval((e.t0 + e.t1) / 2.0))
                }
                _ => None,
            };
            let mut e = self.failure(
                format!(
                    "a load or support stands on a detail that elements of {:.3} do not show",
                    made.size
                ),
                faces,
                at.unwrap_or(lost.at),
            );
            e.names
                .extend(edges.iter().map(|e| self.opts.edge_name(*e)));
            e.edges = edges;
            return Err(MeshError::At(Box::new(e)));
        }
        if !(self.has_volume(made, FAR) && self.has_lumps(made)) {
            let face = self.skin.faces[lost.triangle] as usize;
            return Err(self.torn(made, lost.at, vec![face]));
        }
        Ok(())
    }

    /// Walls too thin for the elements.
    fn torn(&self, made: &Made, at: DVec3, faces: Vec<FaceId>) -> MeshError {
        let reason = format!(
            "also the mesh for any case does not show the part: with elements of {:.3} it has \
             {} pieces instead of {} and {:+.1} % of volume; walls thinner than one and a half \
             elements tear, so ask for smaller ones",
            made.size,
            made.lumps,
            self.solid.lumps.len().max(1),
            100.0 * made.off
        );
        self.fail(&reason, faces, at)
    }

    fn fail(&self, reason: &str, faces: Vec<FaceId>, at: DVec3) -> MeshError {
        MeshError::At(Box::new(self.failure(reason.into(), faces, at)))
    }

    fn failure(&self, reason: String, faces: Vec<FaceId>, at: DVec3) -> Failure {
        Failure {
            stage: FailedIn::AnyCase,
            reason,
            names: faces.iter().map(|f| self.opts.face_name(*f)).collect(),
            faces,
            edges: Vec::new(),
            point: at.to_array(),
            size: self.opts.size,
            tried: String::new(),
        }
    }

    /// What is not as asked for, in plain words: the way first.
    fn notes(
        &self,
        made: &Made,
        why: &MeshError,
        out: &told::Away,
        lost: &told::Away,
    ) -> Vec<String> {
        let place = |a: &told::Away| {
            let [x, y, z] = a.at.to_array();
            format!("({x:.3}, {y:.3}, {z:.3})")
        };
        let mut notes = vec![
            format!(
                "{NOT_EXACT}: a mesh for any case, elements of {:.3} everywhere with flat sides, \
                 volume {:+.2} %. Stresses at edges and roundings are not those of the part. \
                 The exact mesh failed: {why}",
                made.size,
                100.0 * made.off
            ),
            format!(
                "the mesh lies within {:.3} of the part's shown faces, farthest near {}; {:.1} % \
                 of it is farther off than {:.3}",
                out.within,
                place(out),
                100.0 * out.beyond,
                TOLD * made.size
            ),
            format!(
                "the part lies within {:.3} of the mesh, farthest near {}",
                lost.within,
                place(lost)
            ),
        ];
        if let Some(width) = self.how.gaps {
            notes.push(format!(
                "gaps narrower than {width:.3} are filled, and hollow corners rounded with \
                 {:.3}",
                width / 2.0
            ));
        }
        if made.fit.beside > 0 {
            notes.push(format!(
                "sharp edges are cut off at {} places",
                made.fit.beside
            ));
        }
        if !made.lost.is_empty() {
            let names = made.lost.iter().take(5).map(|f| self.opts.face_name(*f));
            let more = match made.lost.len() {
                0..=5 => String::new(),
                n => format!(" and {} others", n - 5),
            };
            let names: Vec<String> = names.collect();
            notes.push(format!(
                "faces too small for the elements are not in the mesh: {}{more}",
                names.join(", ")
            ));
        }
        let o = self.opts;
        let given = [
            (!o.layers.is_empty(), "thin layers"),
            (o.turned.is_some(), "sides meshed alike"),
            (!o.divisions.is_empty(), "divided edges"),
            (
                !(o.local_sizes.is_empty()
                    && o.edge_sizes.is_empty()
                    && o.vertex_sizes.is_empty()
                    && o.influences.is_empty()
                    && o.bodies.is_empty()
                    && o.points.is_empty()),
                "local sizes",
            ),
        ];
        let given: Vec<&str> = given.iter().filter(|g| g.0).map(|g| g.1).collect();
        if !given.is_empty() {
            notes.push(format!("not kept in it: {}", given.join(", ")));
        }
        notes
    }
}

/// How many pieces of the mesh hang together.
fn lumps(mesh: &Tets) -> usize {
    fn root(same: &mut [u32], mut i: u32) -> u32 {
        while same[i as usize] != i {
            same[i as usize] = same[same[i as usize] as usize];
            i = same[i as usize];
        }
        i
    }
    let mut same: Vec<u32> = (0..mesh.points.len() as u32).collect();
    for t in &mesh.tets {
        for &v in &t[1..] {
            let (a, b) = (root(&mut same, t[0]), root(&mut same, v));
            same[a.max(b) as usize] = a.min(b);
        }
    }
    (0..same.len() as u32)
        .filter(|i| same[*i as usize] == *i)
        .count()
}

#[cfg(test)]
mod tests;
