// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies in the elements of a solid, whatever their shapes
//! (docs/design/composites.md, "Layers in a solid"). An element that lies in one
//! ply is that ply; one that holds several is one stuff in place of them, and the
//! stresses of each ply come back from its strain.

use super::{in_words, once, OnCell, Weakest};
use crate::AnalysisError;
use glam::{DMat3, DVec3};
use kangal_composite::failure::{between_layers, Criterion, Mode, Reserve};
use kangal_composite::{
    InPile, Kind, Laminate, LayerState, Pile, Place, PlyMaterial, Surroundings,
};
use kangal_fe::directions::turned_stiffness;
use kangal_field::solid::functions;
use kangal_field::{ElementType, Mesh};

type V6 = [f64; 6];
type M6 = [[f64; 6]; 6];

/// Places an element is asked at which ply is there.
const PLACES: u32 = 512;
/// A ply with less of an element than this is not in it: rounding.
const LEAST: f64 = 2.0 / PLACES as f64;
/// A middle of an element may lie this part of the height beyond the plies.
const BEYOND: f64 = 0.02;

/// The plies of a body, element by element, on one mesh.
#[derive(Clone, Debug)]
pub struct LaidSolid {
    cells: Vec<Held>,
    /// Above the surface the plies are laid on, for each node.
    heights: Vec<f64>,
    /// What the user should know of them, in words.
    pub notes: Vec<String>,
}

/// What an element holds.
#[derive(Clone, Debug)]
struct Held {
    /// All plies there, from the surface up.
    laminate: Laminate,
    /// The number of each of them in the layup.
    plies: Vec<usize>,
    /// Those that are in the element.
    inside: Vec<Within>,
    pile: Pile,
    /// 0 degrees, across it, up.
    axes: DMat3,
}

/// A ply that is in an element.
#[derive(Clone, Copy, Debug)]
struct Within {
    /// In the laminate.
    layer: usize,
    /// Its lower and upper side above the surface.
    sides: [f64; 2],
    /// The strain it takes without stress, along its own axes.
    free: [f64; 3],
}

/// `n` of places that fill a cube evenly: the digits of a number in base 2, 3 and 5
/// behind the point, the last one first (Halton 1960), and across the middle its
/// mirror image, so that a pile alike on both sides stays so. Folded into a
/// tetrahedron they stay within 0.5 % of a share, where steps by irrational numbers
/// are off by 2 %.
fn place(n: u32) -> [f64; 3] {
    [2, 3, 5].map(|base| {
        // The first number would lie in the middle, with its image.
        let (mut left, mut unit, mut out) = (n / 2 + 2, 1.0, 0.0);
        while left > 0 {
            unit /= f64::from(base);
            out += unit * f64::from(left % base);
            left /= base;
        }
        match n % 2 {
            0 => out,
            _ => 1.0 - out,
        }
    })
}

/// The weights of the corners at a place of a cube, so that even places fill the
/// element about evenly.
fn weights(ty: ElementType, p: [f64; 3]) -> Vec<f64> {
    let sorted = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v
    };
    match ty.linear() {
        ElementType::Tet4 => {
            let v = sorted(p.to_vec());
            vec![v[0], v[1] - v[0], v[2] - v[1], 1.0 - v[2]]
        }
        ElementType::Wedge6 => {
            let v = sorted(p[..2].to_vec());
            let on = [v[0], v[1] - v[0], 1.0 - v[1]];
            let up = p[2];
            let below = on.map(|w| w * (1.0 - up));
            below.into_iter().chain(on.map(|w| w * up)).collect()
        }
        ElementType::Pyramid5 => {
            // Thinner towards the tip.
            let up = 1.0 - p[2].cbrt();
            let [a, b] = [p[0], p[1]];
            let own = [(1.0 - a) * (1.0 - b), a * (1.0 - b), a * b, (1.0 - a) * b];
            own.map(|w| w * (1.0 - up))
                .into_iter()
                .chain([up])
                .collect()
        }
        brick => functions(brick, p.map(|v| 2.0 * v - 1.0)).n[..8].to_vec(),
    }
}

/// The part of an element with these `heights` of its corners between each of
/// `sides` and the next. What lies beyond the first or the last one counts there.
fn shares(ty: ElementType, heights: &[f64], sides: &[f64]) -> Vec<f64> {
    let layers = sides.len() - 1;
    let mut out = vec![0.0; layers];
    for n in 0..PLACES {
        let own = weights(ty, place(n));
        let z: f64 = own.iter().zip(heights).map(|(w, h)| w * h).sum();
        let k = sides[1..layers].partition_point(|s| *s <= z);
        out[k] += 1.0 / f64::from(PLACES);
    }
    out
}

/// A strain (`xx yy zz yz xz xy`, engineering shear) as a tensor and back.
fn tensor(e: &V6) -> DMat3 {
    let [x, y, z, yz, xz, xy] = *e;
    let [yz, xz, xy] = [0.5 * yz, 0.5 * xz, 0.5 * xy];
    DMat3::from_cols(
        DVec3::new(x, xy, xz),
        DVec3::new(xy, y, yz),
        DVec3::new(xz, yz, z),
    )
}

fn listed(m: &DMat3) -> V6 {
    let [x, y, z] = [m.x_axis, m.y_axis, m.z_axis];
    [x.x, y.y, z.z, 2.0 * y.z, 2.0 * x.z, 2.0 * x.y]
}

/// The axes of a layer in those of the element.
fn turn(radians: f64) -> [[f64; 3]; 3] {
    let (s, c) = radians.sin_cos();
    [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]]
}

impl Held {
    fn new(
        ty: ElementType,
        heights: &[f64],
        on: OnCell,
        materials: &[PlyMaterial],
        around: &Surroundings,
    ) -> Result<Held, AnalysisError> {
        if on.plies.len() != on.stack.layers.len() || on.plies.is_empty() {
            return Err(AnalysisError::BadInput("the numbers of the plies"));
        }
        let laminate = Laminate::new(&on.stack, materials).map_err(in_words)?;
        let half = 0.5 * laminate.thickness();
        let mut sides = vec![0.0];
        sides.extend(laminate.layers().iter().map(|l| l.z[1] + half));
        let middle = heights.iter().sum::<f64>() / heights.len() as f64;
        let room = BEYOND * 2.0 * half;
        if middle < -room || middle > 2.0 * half + room {
            return Err(AnalysisError::Condition(format!(
                "the body reaches beyond its plies: they are {:.3} mm high where a place of it \
                 lies {middle:.3} mm above their surface",
                2.0 * half
            )));
        }
        let shares = shares(ty, heights, &sides);
        let (mut inside, mut pile) = (Vec::new(), Vec::new());
        for (n, share) in shares.into_iter().enumerate().filter(|s| s.1 > LEAST) {
            let layer = &laminate.layers()[n];
            let own = layer.material.solid().ok_or_else(|| {
                AnalysisError::Condition(format!(
                    "{}: its elastic constants are those of no solid",
                    layer.material.name
                ))
            })?;
            let axes = turn(layer.radians());
            let free = layer.free_strain(around);
            // Through the layer it grows as across its fibres.
            let parts = axes.map(DVec3::from).into_iter();
            let grown = parts.zip([free[0], free[1], free[1]]);
            let grown = grown.fold(DMat3::ZERO, |sum, (a, by)| {
                sum + DMat3::from_cols(a * a.x, a * a.y, a * a.z) * by
            });
            inside.push(Within {
                layer: n,
                sides: [sides[n], sides[n + 1]],
                free,
            });
            pile.push(InPile {
                share,
                stiffness: turned_stiffness(&own, axes),
                free: listed(&grown),
            });
        }
        let pile = Pile::new(&pile).ok_or(AnalysisError::BadInput("the plies in an element"))?;
        let up = on.up.normalize_or_zero();
        let first = on.zero.reject_from_normalized(up).normalize_or_zero();
        Ok(Held {
            laminate,
            plies: on.plies,
            inside,
            pile,
            axes: DMat3::from_cols(first, up.cross(first), up),
        })
    }

    fn stiffness(&self) -> M6 {
        let own = [self.axes.x_axis, self.axes.y_axis, self.axes.z_axis];
        turned_stiffness(&self.pile.stiffness, own.map(|a| a.to_array()))
    }

    fn free(&self) -> V6 {
        listed(&(self.axes * tensor(&self.pile.free) * self.axes.transpose()))
    }

    /// The states of its plies, one for each corner, ply after ply.
    fn states(&self, strains: &[V6], heights: &[f64]) -> Vec<(LayerState, f64)> {
        let own: Vec<V6> = (strains.iter())
            .map(|e| listed(&(self.axes.transpose() * tensor(e) * self.axes)))
            .collect();
        let within = |e: &V6| [e[0], e[1], e[5]];
        // How the strain in the layers changes with the height, as well as the
        // corners tell.
        let count = own.len() as f64;
        let mean = heights.iter().sum::<f64>() / count;
        let spread: f64 = heights.iter().map(|z| (z - mean).powi(2)).sum();
        let slope: [f64; 3] = std::array::from_fn(|k| {
            let sum = own.iter().zip(heights);
            let sum: f64 = sum.map(|(e, z)| within(e)[k] * (z - mean)).sum();
            if spread > 0.0 {
                sum / spread
            } else {
                0.0
            }
        });
        let mut out = Vec::with_capacity(self.inside.len() * own.len());
        for (k, ply) in self.inside.iter().enumerate() {
            let [low, high] = ply.sides;
            let turn = turn(self.laminate.layers()[ply.layer].radians());
            let turn = turn.map(DVec3::from);
            for (e, z) in own.iter().zip(heights) {
                let by = match self.inside.len() {
                    // The element is that ply, a little beside its sides too.
                    1 => 0.0,
                    _ => z.clamp(low, high) - z,
                };
                let here = within(e);
                let here = std::array::from_fn(|k| here[k] + by * slope[k]);
                let s = self.pile.in_layer(k, here, self.pile.through(e));
                let full = DMat3::from_cols(
                    DVec3::new(s[0], s[5], s[4]),
                    DVec3::new(s[5], s[1], s[3]),
                    DVec3::new(s[4], s[3], s[2]),
                );
                let stress = |a: usize, b: usize| turn[a].dot(full * turn[b]);
                let flat = tensor(&[here[0], here[1], 0.0, 0.0, 0.0, here[2]]);
                let strain = |a: usize, b: usize| turn[a].dot(flat * turn[b]);
                let state = self.laminate.state_from_shell(
                    ply.layer,
                    Place::Middle,
                    [
                        strain(0, 0) - ply.free[0],
                        strain(1, 1) - ply.free[1],
                        2.0 * strain(0, 1) - ply.free[2],
                    ],
                    [stress(0, 0), stress(1, 1), stress(0, 1)],
                    [stress(0, 2), stress(1, 2)],
                );
                out.push((state, stress(2, 2)));
            }
        }
        out
    }

    fn weakest(
        &self,
        strains: &[V6],
        heights: &[f64],
        criterion: Criterion,
    ) -> Result<Option<Weakest>, AnalysisError> {
        let states = self.states(strains, heights);
        // A ply without strengths is computed and not judged.
        let judged = |s: &LayerState| {
            let own = &self.laminate.layers()[s.layer].material;
            own.strength.is_some() || own.kind == Kind::Core
        };
        let grown = states.iter().map(|s| s.0).filter(judged);
        let grown: Vec<LayerState> = grown.collect();
        let none: Vec<LayerState> = (grown.iter())
            .map(|s| LayerState {
                strain: [0.0; 3],
                stress: [0.0; 3],
                shear: [0.0; 2],
                ..*s
            })
            .collect();
        let verdict = (self.laminate)
            .reserves_of(&none, &grown, criterion)
            .map_err(in_words)?;
        let mut all: Vec<Weakest> = (verdict.layers.iter())
            .map(|l| Weakest {
                ply: Some(self.plies[l.layer]),
                reserve: l.reserve,
            })
            .collect();
        for (state, pull) in &states {
            if let Some(reserve) = self.apart(state, *pull)? {
                all.push(Weakest {
                    ply: Some(self.plies[state.layer]),
                    reserve,
                });
            }
        }
        let by = |a: &Weakest, b: &Weakest| a.reserve.factor.total_cmp(&b.reserve.factor);
        Ok(all.into_iter().min_by(by))
    }

    /// Shear through a ply together with the pull through it, by the squares of
    /// their parts. Against the pull a ply is taken as strong as across its fibres.
    /// Nothing where a strength is not known.
    fn apart(&self, state: &LayerState, pull: f64) -> Result<Option<Reserve>, AnalysisError> {
        let layer = &self.laminate.layers()[state.layer];
        let known = layer.material.strength.filter(|s| s.between.is_some());
        let Some(strength) = known else {
            return Ok(None);
        };
        let shear = layer.judged_through(state.shear);
        let mut own = between_layers(&layer.material, shear).map_err(in_words)?;
        let pull = pull.max(0.0) / strength.pull2;
        if pull > own.value {
            own.mode = Mode::LayersApart;
        }
        own.value = own.value.hypot(pull);
        Ok(Some(once(own)))
    }
}

impl LaidSolid {
    /// `cells`: what lies over the middle of each element. `heights`: of the nodes
    /// above the surface of the layup. `around`: what the plies went through since
    /// they hardened.
    pub fn new(
        mesh: &Mesh,
        cells: Vec<OnCell>,
        heights: Vec<f64>,
        materials: &[PlyMaterial],
        around: &Surroundings,
    ) -> Result<LaidSolid, AnalysisError> {
        if cells.len() != mesh.element_count() || heights.len() != mesh.nodes.len() {
            return Err(AnalysisError::BadInput("the plies of the elements"));
        }
        let mut out = Vec::with_capacity(cells.len());
        for ((_, ty, conn), on) in mesh.elements().zip(cells) {
            let own = corners(ty, conn, &heights);
            out.push(Held::new(ty, &own, on, materials, around)?);
        }
        Ok(LaidSolid {
            cells: out,
            heights,
            notes: Vec::new(),
        })
    }

    /// Stress for a unit strain of each element, in the axes of the part.
    pub fn stiffness(&self) -> Vec<M6> {
        self.cells.iter().map(Held::stiffness).collect()
    }

    /// The strain each element takes without stress.
    pub fn free(&self) -> Vec<V6> {
        self.cells.iter().map(Held::free).collect()
    }

    /// The part of the elements that hold plies of more than one direction or
    /// material.
    pub fn mixed(&self) -> f64 {
        let differs = |c: &&Held| {
            let of = |n: usize| &c.laminate.layers()[n];
            c.inside.windows(2).any(|w| {
                let (a, b) = (of(w[0].layer), of(w[1].layer));
                (a.angle - b.angle).rem_euclid(180.0).min(90.0) > 1e-6
                    || a.material.name != b.material.name
            })
        };
        let count = self.cells.iter().filter(differs).count();
        count as f64 / self.cells.len().max(1) as f64
    }

    /// The weakest place of each element under the displacements `u`, three per
    /// node; `None` where nothing pulls or no strength is known.
    pub fn reserves(
        &self,
        mesh: &Mesh,
        u: &[f64],
        criterion: Criterion,
    ) -> Result<Vec<Option<Weakest>>, AnalysisError> {
        if self.cells.len() != mesh.element_count() || u.len() != 3 * mesh.nodes.len() {
            return Err(AnalysisError::BadInput("the plies of the elements"));
        }
        let mut out = Vec::with_capacity(self.cells.len());
        for ((_, ty, conn), cell) in mesh.elements().zip(&self.cells) {
            let strains = kangal_fe::node_strains(ty, &mesh.nodes, conn, &cell.stiffness(), u);
            let strains = strains.ok_or(AnalysisError::BadInput("the shape of an element"))?;
            let heights = corners(ty, conn, &self.heights);
            out.push(cell.weakest(&strains[..heights.len()], &heights, criterion)?);
        }
        Ok(out)
    }
}

/// The values at the corners of an element.
fn corners(ty: ElementType, conn: &[u32], values: &[f64]) -> Vec<f64> {
    let own = conn[..ty.corner_count()].iter();
    own.map(|n| values[*n as usize]).collect()
}

#[cfg(test)]
#[path = "solid_tests.rs"]
mod tests;
