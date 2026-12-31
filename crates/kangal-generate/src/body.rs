// SPDX-License-Identifier: AGPL-3.0-or-later
//! From densities to a body.
//!
//! The densities are averaged a little, continued past the sides of the
//! space so that flat sides stay flat, and cut at the level that keeps the
//! volume. The distance to that level is stored as a grid and joined with
//! the exact shapes: what is kept is added, what is empty is cut away, so
//! holes and mating faces are those of the part, not of the voxels.

use kangal_implicit::{BuildError, Graph, GridLeaf, NodeId};
use kangal_voxel::blur::Cone;
use kangal_voxel::distance::signed_distance;
use kangal_voxel::parts::parts;
use kangal_voxel::{Dense, Frame, Smoothness, Sparse, SparseError};
use std::fmt;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodySpec {
    /// The radius over which densities are averaged, in voxels.
    pub smooth: f64,
    /// Loose pieces go: those that hold none of the anchored voxels.
    pub drop_loose: bool,
    /// Rounds the edges where the grown shape meets what is kept, mm.
    pub blend: f64,
}

impl Default for BodySpec {
    fn default() -> BodySpec {
        BodySpec {
            smooth: 2.0,
            drop_loose: true,
            blend: 0.0,
        }
    }
}

/// The exact shapes around the densities, as nodes of the graph.
#[derive(Clone, Debug, Default)]
pub struct Around {
    /// The design space.
    pub space: Option<NodeId>,
    pub kept: Vec<NodeId>,
    /// Holes and clearances.
    pub empty: Vec<NodeId>,
}

/// The body with what was found on the way.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub root: NodeId,
    /// The density at which the surface was laid.
    pub level: f64,
    /// Loose pieces that were left out, and the voxels in them.
    pub dropped: (usize, usize),
    /// The bricks of the stored distance: their memory in bytes.
    pub memory: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BodyError {
    /// The lists do not have an entry for each voxel.
    Voxels,
    /// No voxel is more than half full.
    Nothing,
    Value(&'static str),
    Grid(SparseError),
    Build(BuildError),
}

impl fmt::Display for BodyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BodyError::Voxels => write!(f, "the lists do not fit the grid"),
            BodyError::Nothing => write!(f, "the densities hold no solid material"),
            BodyError::Value(what) => write!(f, "{what} is out of range"),
            BodyError::Grid(e) => e.fmt(f),
            BodyError::Build(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for BodyError {}

impl From<SparseError> for BodyError {
    fn from(e: SparseError) -> BodyError {
        BodyError::Grid(e)
    }
}

impl From<BuildError> for BodyError {
    fn from(e: BuildError) -> BodyError {
        BodyError::Build(e)
    }
}

/// Voxels added around the grid, over which the densities are continued.
const MARGIN: usize = 3;
/// The band of the stored distance, in voxels.
const BAND: f64 = 4.0;

/// The surface of an optimised part as signed distances, before the exact
/// shapes are joined to it.
#[derive(Clone, Debug)]
pub struct Surface {
    pub distance: Sparse,
    /// The density at which it was laid.
    pub level: f64,
    /// Loose pieces that were left out, and the voxels in them.
    pub dropped: (usize, usize),
}

/// The surface of `density`. `space`: the voxels of the design space (free or
/// kept); `anchored`: voxels that are held, loaded or kept.
pub fn surface(
    density: &Dense<f32>,
    space: &[bool],
    anchored: &[usize],
    spec: &BodySpec,
) -> Result<Surface, BodyError> {
    let count = density.values().len();
    if space.len() != count || anchored.iter().any(|e| *e >= count) {
        return Err(BodyError::Voxels);
    }
    if !(0.0..=20.0).contains(&spec.smooth) {
        return Err(BodyError::Value("the smoothing radius"));
    }
    let mut own = density.clone();
    let dropped = if spec.drop_loose {
        drop_loose(&mut own, anchored)
    } else {
        (0, 0)
    };
    let wide = widened(&own, space);
    let cone = Cone::new(wide.frame().dims, spec.smooth);
    let there = cone.sum(&vec![1.0; wide.values().len()]);
    let mut smooth = cone.sum(wide.values());
    for (s, t) in smooth.iter_mut().zip(there) {
        *s /= t;
    }
    let smooth = Dense::new(*wide.frame(), smooth);
    let level = level_of_volume(&own, &smooth, space).ok_or(BodyError::Nothing)?;
    let away =
        signed_distance(&smooth, level as f32, Smoothness::Cubic).ok_or(BodyError::Nothing)?;
    Ok(Surface {
        distance: Sparse::of_dense(&away, BAND * density.frame().cell)?,
        level,
        dropped,
    })
}

/// Makes the body of `density` in `graph`: its [`surface`] joined with the
/// exact shapes `around` it.
pub fn body(
    graph: &mut Graph,
    density: &Dense<f32>,
    space: &[bool],
    anchored: &[usize],
    around: &Around,
    spec: &BodySpec,
) -> Result<Made, BodyError> {
    if !(spec.blend.is_finite() && spec.blend >= 0.0) {
        return Err(BodyError::Value("the blend radius"));
    }
    let Surface {
        distance,
        level,
        dropped,
    } = surface(density, space, anchored, spec)?;
    let memory = distance.memory();
    let leaf = graph.leaf(Arc::new(GridLeaf::distance("densities", distance)));
    Ok(Made {
        root: join(graph, leaf, around, spec.blend)?,
        level,
        dropped,
        memory,
    })
}

/// `((shape ∪ kept) ∩ (space ∪ kept)) − empty`.
fn join(
    graph: &mut Graph,
    shape: NodeId,
    around: &Around,
    blend: f64,
) -> Result<NodeId, BuildError> {
    let mut root = shape;
    if !around.kept.is_empty() {
        let kept = graph.union_all(&around.kept)?;
        root = if blend > 0.0 {
            graph.smooth_union(root, kept, blend)?
        } else {
            graph.union(root, kept)?
        };
        if let Some(space) = around.space {
            let allowed = graph.union(space, kept)?;
            root = graph.intersection(root, allowed)?;
        }
    } else if let Some(space) = around.space {
        root = graph.intersection(root, space)?;
    }
    for &hole in &around.empty {
        root = graph.difference(root, hole)?;
    }
    Ok(root)
}

/// Empties the parts of solid voxels without an anchored one.
fn drop_loose(density: &mut Dense<f32>, anchored: &[usize]) -> (usize, usize) {
    let found = parts(density, |d| d > 0.5);
    let mut stays = vec![false; found.sizes.len() + 1];
    // Not solid: nothing to drop.
    stays[0] = true;
    for &e in anchored {
        stays[found.of[e] as usize] = true;
    }
    // Without any anchor the largest part is the body.
    if !stays[1..].contains(&true) {
        if let Some(n) = found.largest() {
            stays[n as usize] = true;
        }
    }
    for (d, n) in density.values_mut().iter_mut().zip(&found.of) {
        if !stays[*n as usize] {
            *d = 0.0;
        }
    }
    let gone = (0..found.sizes.len()).filter(|n| !stays[n + 1]);
    gone.fold((0, 0), |(n, v), p| (n + 1, v + found.sizes[p]))
}

/// The densities on a grid with a margin, continued from the space into the
/// voxels around it layer by layer as the mean of their known neighbours.
fn widened(density: &Dense<f32>, space: &[bool]) -> Dense<f32> {
    let old = density.frame();
    let frame = Frame {
        origin: old.origin - glam::DVec3::splat(MARGIN as f64 * old.cell),
        cell: old.cell,
        dims: old.dims.map(|n| n + 2 * MARGIN),
    };
    let mut values = vec![0f32; frame.len()];
    let mut known = vec![false; frame.len()];
    for (e, d) in density.values().iter().enumerate() {
        if space[e] {
            let at = frame.index(old.cube(e).map(|v| v + MARGIN));
            values[at] = *d;
            known[at] = true;
        }
    }
    let [nx, ny, nz] = frame.dims;
    for _ in 0..MARGIN {
        let mut made = Vec::new();
        for e in (0..known.len()).filter(|e| !known[*e]) {
            let at = frame.cube(e);
            let (mut sum, mut count) = (0.0, 0.0);
            for n in 0..27 {
                let near = [n % 3, n / 3 % 3, n / 9];
                let own = [0, 1, 2].map(|a| at[a] + near[a]);
                // One more than the place, so that none is negative.
                if own.contains(&0) || own[0] > nx || own[1] > ny || own[2] > nz {
                    continue;
                }
                let o = frame.index(own.map(|v| v - 1));
                if known[o] {
                    sum += values[o];
                    count += 1.0;
                }
            }
            if count > 0.0 {
                made.push((e, sum / count));
            }
        }
        for (e, v) in made {
            values[e] = v;
            known[e] = true;
        }
    }
    Dense::new(frame, values)
}

/// The level above which the smooth field has the volume of the densities.
fn level_of_volume(density: &Dense<f32>, smooth: &Dense<f32>, space: &[bool]) -> Option<f64> {
    let want: f64 = density.values().iter().map(|d| f64::from(*d)).sum();
    if !density.values().iter().any(|d| *d > 0.5) {
        return None;
    }
    let mut own: Vec<f32> = (0..space.len())
        .filter(|e| space[*e])
        .map(|e| smooth.get(density.frame().cube(e).map(|v| v + MARGIN)))
        .collect();
    own.sort_by(|a, b| b.total_cmp(a));
    let at = (want.round() as usize).clamp(1, own.len()) - 1;
    // Never so low that empty regions fill, nor so high that all goes.
    Some(f64::from(own[at]).clamp(0.2, 0.8))
}
