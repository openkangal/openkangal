// SPDX-License-Identifier: AGPL-3.0-or-later
//! How hard the front of a crack in a solved mesh is pulled
//! (docs/design/cracks.md, "Along the front"): J and the three stress
//! intensities at places along it, each from several tubes around the front.
//! In theory all tubes give the same; how far they differ says how good the
//! mesh is there.

mod integral;
mod line;
mod tip;
mod yielding;

pub use line::{lines, Line, LinePoint};
pub use yielding::Yields;

use crate::error::CrackError;
use crate::meshed::{Contour, FrontPiece};
use glam::DVec3;
use integral::{sums, Tubes};
use kangal_field::Mesh;
use tip::Elastic;

/// The radius of the first tube in sizes of the elements at the front, and
/// how much wider each next one is. The first elements themselves are left to
/// the tubes' cores.
const FIRST: f64 = 1.5;
const WIDER: f64 = 0.5;
/// Tubes that are read when nothing else is said.
pub const RINGS: usize = 4;
/// Half the length of front that grows around a place, in the same.
const HALF: f64 = 1.5;
/// Steps along each edge of the front to measure what grows.
const STEPS: usize = 8;
/// Tubes further apart than this part of K are doubted.
pub const APART: f64 = 0.05;

/// A mesh with a crack, and how it moved under its loads.
pub struct Solved<'a> {
    /// One block of parabolic tetrahedra.
    pub mesh: &'a Mesh,
    pub displacement: &'a [DVec3],
    /// Young's modulus, MPa, and Poisson's ratio.
    pub young: f64,
    pub poisson: f64,
    /// The strain the whole body wants to take because it is warm.
    pub free: f64,
    /// The strain more at each node where the body is not equally warm; empty:
    /// it is.
    pub uneven: &'a [f64],
    /// The body yields; then `J` alone has a meaning, and K1 stands for it.
    pub yields: Option<&'a Yields>,
    /// The force on the volume at a point, N/mm³.
    pub pull: &'a dyn Fn(DVec3) -> DVec3,
    /// The pressure on both faces of the crack, MPa.
    pub pressure: f64,
}

/// The front at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrontPoint {
    pub place: DVec3,
    /// Out of the crack, in its plane.
    pub out: DVec3,
    /// Where it is along the outline.
    pub along: f64,
    /// mm from the start of the line.
    pub way: f64,
    /// K1, K2 and K3, MPa·√mm. K1 below zero presses the faces together.
    pub k: [f64; 3],
    /// The energy a small growth sets free, N/mm.
    pub j: f64,
    /// How far the tubes are apart, as a part of their mean K.
    pub spread: f64,
}

impl FrontPoint {
    /// The K1 that would set as much energy free: all three modes as one.
    /// A crack that is pressed together only slides.
    pub fn as_one(&self, poisson: f64) -> f64 {
        as_one(
            [kangal_field::largest([self.k[0]]), self.k[1], self.k[2]],
            poisson,
        )
    }

    /// The angle out of the plane, radians, at which it would go on: where
    /// the stress around the front pulls most (F. Erdogan and G. C. Sih
    /// 1963). Above zero towards the normal of the crack.
    pub fn turns(&self) -> f64 {
        turns(self.k[0], self.k[1])
    }

    /// The K that drives a small kink at the angle `turn`, with K3 as it is:
    /// all modes as one, as [`FrontPoint::as_one`].
    pub fn on_kink(&self, turn: f64, poisson: f64) -> f64 {
        let [k1, k2] = kinked(self.k[0].max(0.0), self.k[1], turn);
        as_one([k1.max(0.0), k2, self.k[2]], poisson)
    }
}

fn turns(k1: f64, k2: f64) -> f64 {
    let k1 = k1.max(0.0);
    if k2 == 0.0 {
        return 0.0;
    }
    // Stable for K2 much smaller than K1.
    2.0 * (-2.0 * k2 / (k1 + (k1 * k1 + 8.0 * k2 * k2).sqrt())).atan()
}

/// K1 and K2 of a small kink at the angle `turn` of a crack with `k1` and
/// `k2`, to the first order (B. Cotterell and J. R. Rice 1980).
fn kinked(k1: f64, k2: f64, turn: f64) -> [f64; 2] {
    let (s, c) = (0.5 * turn).sin_cos();
    [
        c.powi(3) * k1 - 3.0 * c * c * s * k2,
        c * c * s * k1 + c * (1.0 - 3.0 * s * s) * k2,
    ]
}

fn as_one([k1, k2, k3]: [f64; 3], poisson: f64) -> f64 {
    (k1 * k1 + k2 * k2 + k3 * k3 / (1.0 - poisson)).sqrt()
}

/// How a front is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// The size of the elements around it, mm.
    pub size: f64,
    /// Places at most.
    pub places: usize,
    /// Tubes around each place, 2 or more.
    pub rings: usize,
}

impl Reading {
    /// How far the widest tube reaches in sizes of the elements.
    pub fn reach(rings: usize) -> f64 {
        FIRST + WIDER * (rings.max(2) - 1) as f64
    }
}

/// What `line` of the front carries.
pub fn measure(
    solved: &Solved,
    contour: &Contour,
    front: &[FrontPiece],
    line: &Line,
    reading: Reading,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<FrontPoint>, CrackError> {
    let size = reading.size;
    let points = line.thinned(reading.places);
    if solved.uneven.len() != solved.mesh.nodes.len() && !solved.uneven.is_empty() {
        return Err(CrackError::Input("the warmth at the nodes"));
    }
    let elastic = Elastic {
        young: solved.young,
        poisson: solved.poisson,
    };
    let places: Vec<f64> = points.iter().map(|p| p.along).collect();
    let radii: Vec<f64> = (0..reading.rings.max(2))
        .map(|i| size * (FIRST + WIDER * i as f64))
        .collect();
    let tubes = Tubes {
        contour,
        places: &places,
        half: HALF * size,
        radii: &radii,
    };
    let sums = sums(solved, &elastic, &tubes, stopped)?;
    let stiff = 0.5 * elastic.plane_strain();
    let last = points.len() - 1;
    let out = points.iter().zip(sums).enumerate().map(|(i, (p, tubes))| {
        let long = grown(contour, front, p.along, HALF * size);
        let count = tubes.len() as f64;
        let mean = |i: usize| tubes.iter().map(|t| t[i]).sum::<f64>() / long / count;
        let j = mean(0);
        let mut k = [mean(1) * stiff, mean(2) * stiff, mean(3) * elastic.shear()];
        let of_energy = |j: f64| (2.0 * stiff * j.max(0.0)).sqrt();
        // Where the front comes out of a face the states of a known K, which
        // are those of the inside, do not fit; the energy does.
        let at_face = !line.closed && (i == 0 || i == last);
        // Yielding has no three modes.
        let by_energy = at_face || solved.yields.is_some();
        let each: Vec<f64> = tubes
            .iter()
            .map(|t| match by_energy {
                true => of_energy(t[0] / long),
                false => {
                    let by = [stiff, stiff, elastic.shear()];
                    as_one([1, 2, 3].map(|m| t[m] * by[m - 1] / long), solved.poisson)
                }
            })
            .collect();
        let all = as_one(k, solved.poisson);
        if solved.yields.is_some() {
            k = [of_energy(j), 0.0, 0.0];
        } else if at_face && all > 0.0 {
            k = k.map(|k| k * of_energy(j) / all);
        }
        let most = each.iter().copied().fold(0.0, kangal_field::larger);
        let least = each.iter().copied().fold(f64::INFINITY, f64::min);
        let middle = each.iter().sum::<f64>() / count;
        FrontPoint {
            place: p.place,
            out: contour.out(p.along),
            along: p.along,
            way: p.way,
            k,
            j,
            spread: if middle <= 0.0 {
                0.0
            } else {
                // What is no number stays none: `most` has it.
                (most - least) / middle
            },
        }
    });
    let out: Vec<FrontPoint> = out.collect();
    let known = |p: &FrontPoint| p.j.is_finite() && p.k.iter().all(|k| k.is_finite());
    match !out.is_empty() && out.iter().all(known) {
        true => Ok(out),
        false => Err(CrackError::Mesh(
            "the front of the crack could not be followed through the mesh: take smaller elements \
             there"
                .into(),
        )),
    }
}

/// The length of front inside the part that grows around a place, each piece
/// by its share.
fn grown(contour: &Contour, front: &[FrontPiece], along: f64, half: f64) -> f64 {
    let mut sum = 0.0;
    for piece in front {
        let long = piece.ends[0].distance(piece.ends[1]);
        let way = contour.way(piece.along[0], piece.along[1]);
        let start = contour.way(along, piece.along[0]);
        for i in 0..STEPS {
            let away = start + way * (i as f64 + 0.5) / STEPS as f64;
            sum += (1.0 - away.abs() / half).max(0.0) * long / STEPS as f64;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The angle a crack turns by leaves no K2, and drives it harder than
    /// its K1 did.
    #[test]
    fn a_kink_that_follows_the_largest_pull_only_opens() {
        for (k1, k2, degrees, drives) in [
            (1.0, 1.0, -53.130102, 1.788854),
            (0.0, 1.0, -70.528779, 1.154701),
            (1.0, 0.2, -21.088795, 1.056312),
        ] {
            let turn = turns(k1, k2);
            assert!((turn.to_degrees() - degrees).abs() < 1e-5, "{turn}");
            let [opens, slides] = kinked(k1, k2, turn);
            assert!((opens - drives).abs() < 1e-6, "{opens}");
            assert!(slides.abs() < 1e-12, "{slides}");
        }
    }

    #[test]
    fn four_tubes_reach_three_sizes() {
        assert_eq!(Reading::reach(RINGS), 3.0);
        assert_eq!(Reading::reach(0), 2.0);
    }
}
