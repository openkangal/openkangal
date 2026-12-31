// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results of shells and beams as bodies with their thickness.
//!
//! A shell becomes two slabs of tetrahedra with nodes on its lower side, in
//! its middle and on its upper side. Strains are straight through the
//! thickness, so for a shell of one material the fields between those nodes are
//! exact; everything that reads fields of solids (sections, probes, extremes)
//! works on them. Side sets `top` and `bottom` name the two sides.

use crate::beam::{Bar, BeamForces};
use crate::element::Frame;
use crate::layers::Side;
use crate::model::{Model, ShellError};
use crate::parts::Parts;
use crate::rest::Rest;
use crate::result::{equivalent, spatial};
use crate::smooth::Smooth;
use crate::straight::Straight;
use glam::DVec3;
use kangal_field::{ElementBlock, ElementType, FieldKind, FieldLocation, Mesh};

/// The heights and layers of the three nodes over a corner.
fn sides(model: &Model, layers: usize) -> [(f64, usize, Side); 3] {
    let own = &model.layers[layers];
    let z = own.heights();
    let last = own.layers.len() - 1;
    let middle = own.offset;
    let n = (0..last).find(|n| middle < z[n + 1]).unwrap_or(last);
    [
        (z[0], 0, Side::Bottom),
        (middle, n, Side::Middle),
        (z[last + 1], last, Side::Top),
    ]
}

/// The stress at a height over a place, in the layer it lies in.
fn stress_at(
    model: &Model,
    layers: usize,
    (z, n, side): (f64, usize, Side),
    strains: &[f64; 8],
    free: f64,
) -> [f64; 3] {
    let own = &model.layers[layers];
    if side == Side::Middle {
        // The middle of the shell, not that of the layer.
        let heights = own.heights();
        let t = (z - heights[n]) / (heights[n + 1] - heights[n]);
        let low = own.stress(n, Side::Bottom, strains, free);
        let high = own.stress(n, Side::Top, strains, free);
        return [0, 1, 2].map(|i| low[i] + t * (high[i] - low[i]));
    }
    own.stress(n, side, strains, free)
}

/// The shells of a model as a body, for all results on it.
#[derive(Clone, Debug)]
pub struct ShellBody {
    /// Without fields.
    pub mesh: Mesh,
    /// The shell element each tetrahedron belongs to.
    pub shells: Vec<u32>,
    smooth: Smooth,
    /// From the point of the shell to each node over it.
    arms: Vec<DVec3>,
    /// Corners of each shell.
    counts: Vec<usize>,
}

impl ShellBody {
    /// `None` without shells.
    pub fn new(model: &Model) -> Result<Option<ShellBody>, ShellError> {
        if model.shells.is_empty() {
            return Ok(None);
        }
        let layers = Parts::new(model)?;
        let still = vec![0.0; 6 * model.points.len()];
        let smooth = Smooth::new(model, &model.states(&layers, &still)?);
        let mut mesh = Mesh::default();
        let mut arms = Vec::with_capacity(3 * smooth.shared.len());
        for s in &smooth.shared {
            let normal = s.normal.normalize();
            for (z, ..) in sides(model, s.layers) {
                let arm = normal * z;
                mesh.nodes
                    .push((model.points[s.point as usize] + arm).to_array());
                arms.push(arm);
            }
        }
        let mut shells = Vec::new();
        slabs(model, &smooth, &mut mesh, &mut shells);
        Ok(Some(ShellBody {
            mesh,
            shells,
            smooth,
            arms,
            counts: model.shells.iter().map(|s| s.corners().len()).collect(),
        }))
    }

    /// The displacement of each node for the unknowns of the whole model
    /// ([`Rest::values`], [`crate::Mode::shape`]).
    pub fn moved(&self, values: &[f64]) -> Vec<DVec3> {
        let nodes = self.arms.chunks_exact(3).zip(&self.smooth.shared);
        nodes
            .flat_map(|(arms, s)| {
                let own = &values[6 * s.point as usize..6 * s.point as usize + 6];
                let (u, turn) = (DVec3::from_slice(&own[..3]), DVec3::from_slice(&own[3..]));
                [0, 1, 2].map(|k| u + turn.cross(arms[k]))
            })
            .collect()
    }

    /// The point of the shell under each node, and the way from it as drawn.
    pub(crate) fn over(&self) -> impl Iterator<Item = (u32, DVec3)> + '_ {
        let nodes = self.arms.chunks_exact(3).zip(&self.smooth.shared);
        nodes.flat_map(|(arms, s)| [0, 1, 2].map(|k| (s.point, arms[k])))
    }

    /// Every corner of every shell with the first of its three nodes and the part it
    /// has of what is there.
    pub(crate) fn each_corner(&self, mut take: impl FnMut(usize, usize, usize, f64)) {
        for (shell, own) in self.smooth.corners.iter().enumerate() {
            for (a, n) in own.iter().enumerate().take(self.counts[shell]) {
                let shared = &self.smooth.shared[*n as usize];
                take(shell, a, 3 * *n as usize, 1.0 / shared.count);
            }
        }
    }

    /// How thick the shell is at each node.
    pub fn thickness(&self, model: &Model) -> Vec<f64> {
        let own = self.smooth.shared.iter();
        own.flat_map(|s| [model.layers[s.layers].thickness(); 3])
            .collect()
    }

    /// The stress at each node (`xx yy zz yz xz xy`), the mean of the elements
    /// around it.
    pub fn stress(&self, model: &Model, rest: &Rest) -> Vec<[f64; 6]> {
        let mut out = vec![[0.0; 6]; self.arms.len()];
        for (own, state) in self.smooth.corners.iter().zip(&rest.shells) {
            for (a, n) in own.iter().enumerate().take(state.corners()) {
                let here = state.corner(a);
                let shared = &self.smooth.shared[*n as usize];
                let nodes = &mut out[3 * *n as usize..3 * *n as usize + 3];
                for (sum, side) in nodes.iter_mut().zip(sides(model, shared.layers)) {
                    let flat = stress_at(model, shared.layers, side, &here.strains, rest.free);
                    let own = spatial(&here.frame, flat);
                    sum.iter_mut()
                        .zip(own)
                        .for_each(|(s, v)| *s += v / shared.count);
                }
            }
        }
        out
    }
}

/// Cuts the shells into tetrahedra.
fn slabs(model: &Model, smooth: &Smooth, mesh: &mut Mesh, shells: &mut Vec<u32>) {
    let mut conn = Vec::new();
    let (mut top, mut bottom) = (Vec::new(), Vec::new());
    for (number, (shell, own)) in model.shells.iter().zip(&smooth.corners).enumerate() {
        let threes: &[[usize; 3]] = if shell.corners().len() == 3 {
            &[[0, 1, 2]]
        } else {
            &[[0, 1, 2], [0, 2, 3]]
        };
        for three in threes {
            // By rising number: neighbours then cut their common wall alike.
            let mut n = three.map(|a| own[a]);
            n.sort_unstable();
            for slab in 0..2 {
                let low = n.map(|n| 3 * n + slab);
                let high = n.map(|n| 3 * n + slab + 1);
                let cut = [
                    [low[0], low[1], low[2], high[2]],
                    [low[0], low[1], high[1], high[2]],
                    [low[0], high[0], high[1], high[2]],
                ];
                for (k, mut c) in cut.into_iter().enumerate() {
                    if mesh.tet_volume(c) < 0.0 {
                        c.swap(1, 2);
                    }
                    let element = shells.len() as u32;
                    // A face has the number of the corner across it.
                    if slab == 0 && k == 0 {
                        bottom.push((element, 3));
                    }
                    if slab == 1 && k == 2 {
                        top.push((element, 0));
                    }
                    conn.extend(c);
                    shells.push(number as u32);
                }
            }
        }
    }
    mesh.blocks.push(ElementBlock {
        ty: ElementType::Tet4,
        conn,
    });
    mesh.side_sets.insert("top".into(), top);
    mesh.side_sets.insert("bottom".into(), bottom);
}

/// The shells of a model with `displacement`, `stress` and `von_mises` at the
/// nodes. `None` without shells.
pub fn shells_as_solid(model: &Model, rest: &Rest) -> Result<Option<Mesh>, ShellError> {
    let Some(body) = ShellBody::new(model)? else {
        return Ok(None);
    };
    let moved = body.moved(rest.values());
    let stress = body.stress(model, rest);
    let mises = stress.iter().map(kangal_fe::von_mises).collect();
    let mut mesh = body.mesh;
    for (name, kind, data) in [
        (
            "displacement",
            FieldKind::Vector,
            moved.iter().flat_map(|u| u.to_array()).collect(),
        ),
        (
            "stress",
            FieldKind::Tensor,
            stress.iter().flatten().copied().collect(),
        ),
        ("von_mises", FieldKind::Scalar, mises),
    ] {
        mesh.set_field(name, FieldLocation::Node, kind, data)
            .map_err(|_| ShellError::Reference("field"))?;
    }
    Ok(Some(mesh))
}

/// The skin of the beams: the outline of each section at some places along it.
#[derive(Clone, Debug, Default)]
pub struct BeamSkin {
    pub points: Vec<DVec3>,
    pub moved: Vec<DVec3>,
    /// The stress along the beam; empty for a shape without forces.
    pub stress: Vec<f64>,
    /// The beam of each point.
    pub beams: Vec<u32>,
    pub triangles: Vec<[u32; 3]>,
}

/// The beams with `pieces` stretches each, moved by the unknowns of the whole
/// model ([`Rest::values`], [`crate::Mode::shape`]); `forces`: [`Rest::beams`].
pub fn beam_skin(
    model: &Model,
    values: &[f64],
    forces: &[BeamForces],
    pieces: usize,
) -> Result<BeamSkin, ShellError> {
    outlines(model, pieces, forces, |n, straight, bar, t, p| {
        let own = model.of_beam(n, values);
        let from = model.points[model.beams[n].ends[0] as usize] + straight.start();
        let along = straight.axes[0];
        let (middle, turn, rate) = straight.moved(&own, t);
        let arm = straight.arm(bar, p.at);
        let drawn = from + along * (t * straight.length) + arm;
        (
            drawn,
            drawn + middle + turn.cross(arm) + along * (p.warp * rate),
        )
    })
}

/// A point of the outline of a section with its warping.
pub(crate) struct OnOutline {
    pub at: [f64; 2],
    pub warp: f64,
}

/// The outlines of the beams at some places along them. `place` says of a beam, a
/// part of its length and a point there where that is as drawn and now.
pub(crate) fn outlines(
    model: &Model,
    pieces: usize,
    forces: &[BeamForces],
    place: impl Fn(usize, &Straight, &Bar, f64, &OnOutline) -> (DVec3, DVec3),
) -> Result<BeamSkin, ShellError> {
    let pieces = pieces.max(1);
    let mut out = BeamSkin::default();
    for n in 0..model.beams.len() {
        let (straight, bar) = model.straight(n)?;
        let mut done = 0;
        for (line, warp) in bar.section.outline.iter().zip(&bar.section.warp) {
            let first = out.points.len() as u32;
            let around = line.len() as u32;
            for k in 0..=pieces {
                let t = k as f64 / pieces as f64;
                for (at, warp) in line.iter().zip(warp) {
                    let own = OnOutline {
                        at: *at,
                        warp: *warp,
                    };
                    let (drawn, now) = place(n, &straight, bar, t, &own);
                    out.points.push(drawn);
                    out.moved.push(now - drawn);
                    out.beams.push(n as u32);
                }
                if let Some(f) = forces.get(n) {
                    let all = f.on_outline(&bar.section, t);
                    out.stress.extend(&all[done..done + line.len()]);
                }
            }
            done += line.len();
            for k in 0..pieces as u32 {
                for i in 0..around {
                    let j = (i + 1) % around;
                    let [a, b] = [first + k * around + i, first + k * around + j];
                    out.triangles.push([a, b, b + around]);
                    out.triangles.push([a, b + around, a + around]);
                }
            }
        }
    }
    Ok(out)
}

/// The largest equivalent stress of a shell element over all layers and sides,
/// in the middle of the element.
pub fn largest_stress(model: &Model, rest: &Rest, shell: usize) -> f64 {
    let own = &model.layers[model.shells[shell].layers];
    let strains = rest.shells[shell].middle().strains;
    (0..own.layers.len())
        .flat_map(|n| [Side::Bottom, Side::Top].map(|side| (n, side)))
        .map(|(n, side)| equivalent(own.stress(n, side, &strains, rest.free)))
        .fold(0.0, kangal_field::larger)
}

/// The axes of each shell element in its middle: the first one is the direction
/// its layers count from.
pub fn directions(rest: &Rest) -> Vec<Frame> {
    rest.shells.iter().map(|s| s.middle().frame).collect()
}
