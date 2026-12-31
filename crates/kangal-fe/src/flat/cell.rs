// SPDX-License-Identifier: AGPL-3.0-or-later
//! One triangle of a slice: what strain a motion of its nodes makes.

use super::{FlatCase, FlatError, Slice, P2, V4};
use kangal_field::flat::{Extent, FlatFault, Triangle, TrianglePoint};

/// The unknowns of a triangle: `x` and `y` of each node in turn.
pub(super) const OWN: usize = 12;

/// The parts of [`FlatCase`] every triangle needs.
pub(super) struct Cells<'a> {
    pub case: &'a FlatCase<'a>,
    pub extent: Extent,
    /// The nodes that lie on the axis.
    on_axis: Vec<bool>,
}

/// A place in a triangle.
pub(super) struct CellPoint {
    pub place: P2,
    pub n: [f64; 6],
    /// The strain of a unit of each unknown.
    pub rows: [V4; OWN],
    /// The strain across for a unit of each motion of the ends.
    pub ends: [f64; 3],
    /// The strain the body takes without stress.
    pub free: V4,
    pub volume: f64,
}

impl<'a> Cells<'a> {
    pub fn new(case: &'a FlatCase<'a>) -> Cells<'a> {
        let extent = case.slice.extent(case.bodies.len());
        let on_axis = match extent.is_round() {
            true => case.mesh.on_axis(),
            false => vec![false; case.mesh.nodes.len()],
        };
        Cells {
            case,
            extent,
            on_axis,
        }
    }

    pub fn on_axis(&self, node: usize) -> bool {
        self.on_axis[node]
    }

    pub fn body(&self, t: usize) -> usize {
        self.case.mesh.bodies[t] as usize
    }

    /// The integration points of triangle `t`.
    pub fn points(&self, t: usize) -> Result<Vec<CellPoint>, FlatError> {
        let bad = FlatError::Mesh(FlatFault::NotPositive { triangle: t });
        let points = self.case.mesh.triangle(t).points().ok_or(bad)?;
        let warm = self.free(t);
        let places = kangal_field::tet::TRIANGLE.iter().map(|(l, _)| *l);
        let all = points.into_iter().zip(places);
        Ok(all
            .map(|(p, l)| self.point(t, &p, l, &warm, false))
            .collect())
    }

    /// The six nodes of triangle `t` as places.
    pub fn at_nodes(&self, t: usize) -> Result<Vec<CellPoint>, FlatError> {
        let shape = self.case.mesh.triangle(t);
        let warm = self.free(t);
        let nodes = self.case.mesh.triangles[t].into_iter().enumerate();
        nodes
            .map(|(k, node)| {
                let l = Triangle::node(k);
                let bad = FlatError::Mesh(FlatFault::NotPositive { triangle: t });
                let p = shape.at(l).ok_or(bad)?;
                Ok(self.point(t, &p, l, &warm, self.on_axis[node as usize]))
            })
            .collect()
    }

    fn point(
        &self,
        t: usize,
        p: &TrianglePoint,
        l: [f64; 3],
        [warm, grown]: &[[f64; 3]; 2],
        on_axis: bool,
    ) -> CellPoint {
        let body = self.body(t);
        let mut rows = [[0.0; 4]; OWN];
        for (a, [gx, gy]) in p.gradient.into_iter().enumerate() {
            // On the axis the hoop strain is the one outwards.
            let hoop = match (self.extent.is_round(), on_axis) {
                (false, _) => 0.0,
                (true, true) => gx,
                (true, false) => p.n[a] / p.place[0],
            };
            rows[2 * a] = [gx, 0.0, hoop, gy];
            rows[2 * a + 1] = [0.0, gy, 0.0, gx];
        }
        let ends = match &self.case.slice {
            Slice::FlatEnds { ends, .. } => {
                let [x, y] = ends.about;
                [1.0, p.place[0] - x, p.place[1] - y]
            }
            _ => [0.0; 3],
        };
        let at = |corners: &[f64; 3]| -> f64 { l.iter().zip(corners).map(|(l, t)| l * t).sum() };
        let (rise, own) = (at(warm), at(grown));
        CellPoint {
            place: p.place,
            n: p.n,
            rows,
            ends,
            free: std::array::from_fn(|c| {
                let every_way = if c < 3 { own } else { 0.0 };
                self.case.bodies[body].expansion[c] * rise + every_way
            }),
            volume: p.area * self.extent.depth(body, p.place[0]),
        }
    }

    /// The rise of the temperature of triangle `t` and its own free strain, at
    /// its corners.
    fn free(&self, t: usize) -> [[f64; 3]; 2] {
        let case = self.case;
        let warm = case.warmth.as_ref().map(|w| {
            let own = case.mesh.triangles[t].map(|n| w.nodes[n as usize] - w.start);
            Self::even(own)
        });
        let grown = case.grown.as_ref().map(|all| Self::even(all[t]));
        [warm, grown].map(|v| v.unwrap_or_default())
    }

    /// The corners of the best even slope through the six values `own`. Strains
    /// change evenly over a triangle too; what a bent field has more would come
    /// out as a false stress.
    fn even(own: [f64; 6]) -> [f64; 3] {
        let mut out = [own[0], own[1], own[2]];
        for side in 0..3 {
            let (a, b, c) = (side, (side + 1) % 3, (side + 2) % 3);
            let bow = own[3 + side] - 0.5 * (own[a] + own[b]);
            // 4 La Lb is nearest to 3/5 (La + Lb) - 1/5 Lc.
            out[a] += 0.6 * bow;
            out[b] += 0.6 * bow;
            out[c] -= 0.2 * bow;
        }
        out
    }
}

/// `sum(rows · moves)`: the strain of the motions of the nodes.
pub(super) fn strain_of(point: &CellPoint, moves: &[f64; OWN], ends: &[f64; 3]) -> V4 {
    let mut out = [0.0; 4];
    for (row, u) in point.rows.iter().zip(moves) {
        for (e, r) in out.iter_mut().zip(row) {
            *e += r * u;
        }
    }
    out[2] += (0..3).map(|k| point.ends[k] * ends[k]).sum::<f64>();
    out
}
