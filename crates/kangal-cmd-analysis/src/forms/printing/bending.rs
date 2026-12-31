// SPDX-License-Identifier: AGPL-3.0-or-later
//! A printed body bent against its warping in rounds (docs/design/additive.md,
//! "Bent the other way"): the skin of the study's mesh is what is bent.

use super::process::{failed, Printed};
use super::Picked;
use glam::DVec3;
use kangal_additive::{bend_in_rounds, Bent, Floor, Grid, PrintError, Reading, Rounds};
use kangal_analysis::structure::skin_of;
use kangal_analysis::{AnalysisError, Meshed};
use kangal_kernel::geom::Tri;

/// The largest error left is no smaller than this part of a cube: below it one
/// only sees how the cubes happen to lie.
const LEAST: f64 = 0.1;

/// What the rounds gave a body.
pub(super) struct Bended {
    pub(super) bent: Bent,
    /// The limit that was used, mm, and whether a smaller one was asked for.
    pub(super) limit: f64,
    pub(super) raised: bool,
    /// How far each node of the mesh is moved from the wanted shape.
    pub(super) moved: Vec<DVec3>,
}

/// The skin of a body as points and triangles.
pub(super) struct Bending {
    points: Vec<DVec3>,
    triangles: Vec<[usize; 3]>,
    /// The points on faces that must fit.
    counts: Vec<bool>,
    /// The node of the mesh each point is, and how many nodes there are.
    nodes: Vec<usize>,
    all: usize,
    floor: Option<Floor>,
    cell: f64,
}

impl Bending {
    /// Of the body that was built in `grid`.
    pub(super) fn of(grid: &Grid, meshed: &Meshed, picked: &Picked) -> Bending {
        let skin = skin_of(&[meshed]);
        let faces = meshed.skin_faces();
        let mut place = vec![None; skin.nodes.len()];
        let mut own = Bending {
            points: Vec::new(),
            triangles: Vec::with_capacity(skin.triangles.len()),
            counts: Vec::new(),
            nodes: Vec::new(),
            all: skin.nodes.len(),
            floor: (!picked.kept.is_empty()).then(|| Floor {
                up: grid.axes[2],
                at: grid.plate,
            }),
            cell: grid.frame.cell,
        };
        for (i, t) in skin.triangles.iter().enumerate() {
            let face = faces.get(i).map(|f| *f as usize);
            let fits = picked.fits.is_empty() || face.is_some_and(|f| picked.fits.contains(&f));
            let corners = t.map(|n| {
                let n = n as usize;
                let at = *place[n].get_or_insert_with(|| {
                    own.points.push(skin.nodes[n]);
                    own.counts.push(false);
                    own.nodes.push(n);
                    own.points.len() - 1
                });
                own.counts[at] |= fits;
                at
            });
            own.triangles.push(corners);
        }
        own
    }

    fn skin(&self, points: &[DVec3]) -> Vec<Tri> {
        let one = |t: &[usize; 3]| {
            let p = t.map(|n| points[n]);
            Tri {
                p,
                normal: (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero(),
                face: 0,
            }
        };
        self.triangles.iter().map(one).collect()
    }

    /// `first` is the body as it is wanted, built already; `again` builds a
    /// bent one.
    pub(super) fn rounds(
        &self,
        name: &str,
        first: &Printed,
        asked: Rounds,
        again: &mut dyn FnMut(usize, &[Tri]) -> Result<Printed, AnalysisError>,
    ) -> Result<Bended, AnalysisError> {
        let least = LEAST * self.cell;
        let limit = asked.limit.max(least);
        let ask = Rounds { limit, ..asked };
        let ways = |of: &Printed, points: &[DVec3]| -> Vec<DVec3> {
            let own = Reading::new(&of.grid, &of.free.state);
            points.iter().map(|p| own.moved(*p)).collect()
        };
        // Why a round failed, in its own words.
        let mut why = None;
        let mut warps = |n: usize, points: &[DVec3]| {
            if n == 0 {
                return Ok(ways(first, points));
            }
            match again(n, &self.skin(points)) {
                Ok(printed) => Ok(ways(&printed, points)),
                Err(e) => {
                    why = Some(e);
                    Err(PrintError::Stopped)
                }
            }
        };
        let bent = bend_in_rounds(&self.points, &self.counts, self.floor, &ask, &mut warps);
        let bent = bent.map_err(|e| why.take().unwrap_or_else(|| failed(name, e)))?;
        let mut moved = vec![DVec3::ZERO; self.all];
        for (n, m) in self.nodes.iter().zip(&bent.moved) {
            moved[*n] = *m;
        }
        Ok(Bended {
            bent,
            limit,
            raised: asked.limit > 0.0 && asked.limit < least,
            moved,
        })
    }
}
