// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lattice from Result: a value of a solution on voxels, and how much a
//! pattern whose walls follow it fills.

use crate::implicit::{ImplicitBody, InfillPattern, Lattice, Tpms};
use crate::reading::Gauge;
use glam::DVec3;
use kangal_generate::{filled, EvenCell, Sizing, SizingError};
use kangal_implicit::{BuildError, Graph, NodeId, Tape};
use kangal_topology::elastic::stiffness::isotropic;
use kangal_voxel::{threads, Dense, Frame};

/// Voxels in the box around the body: a pattern has fewer cells than that.
const VOXELS: f64 = 150_000.0;
/// Voxels along a cell, and sizes in the range, for the share it fills.
const ACROSS: usize = 20;
const SIZES: usize = 6;

/// What fills the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pattern {
    Sheet(Tpms),
    Beams(Lattice),
    /// One that repeats.
    Walls(InfillPattern),
}

impl Pattern {
    /// In the order of [`super::sizes::PATTERNS`].
    pub(crate) fn all() -> impl Iterator<Item = Pattern> {
        let sheets = Tpms::ALL.into_iter().map(Pattern::Sheet);
        let walls = InfillPattern::ALL
            .into_iter()
            .filter(|p| !p.reads_outline());
        sheets
            .chain(Lattice::ALL.into_iter().map(Pattern::Beams))
            .chain(walls.map(Pattern::Walls))
    }

    /// The largest wall or strut radius that still leaves a pattern, as a
    /// part of the cell.
    pub(crate) fn most(self) -> f64 {
        match self {
            Pattern::Sheet(_) | Pattern::Walls(_) => 0.9,
            Pattern::Beams(_) => 0.45,
        }
    }

    /// The feature that fills `body`, with one size everywhere.
    pub(super) fn fill(
        self,
        body: crate::doc::FeatureId,
        cell: f64,
        size: f64,
        skin: f64,
    ) -> ImplicitBody {
        match self {
            Pattern::Sheet(t) => ImplicitBody::tpms_fill(t, Some(body), cell, size, skin),
            Pattern::Beams(l) => ImplicitBody::lattice_fill(l, Some(body), cell, size, 0.0, skin),
            Pattern::Walls(w) => {
                let mut fill = ImplicitBody::infill(w, Some(body), 0.0, size, skin);
                fill.set_param("Cell", cell);
                fill
            }
        }
    }

    /// The pattern with cells of side 1. A printer's walls have none: they
    /// are drawn layer by layer and tell only their share.
    pub(crate) fn unit(self, size: f64) -> Result<Tape, BuildError> {
        let mut g = Graph::new();
        let root: NodeId = match self {
            Pattern::Walls(_) => return Err(BuildError::BadValue("walls of a printer")),
            Pattern::Sheet(t) => g.tpms(t.kind(), 1.0, size)?,
            Pattern::Beams(l) => {
                let radius = g.constant(size)?;
                g.lattice(l.kind(), 1.0, radius, 0.0)?
            }
        };
        Tape::new(&g, root)
    }

    /// The part of space filled with walls or struts of `size` cells.
    fn share(self, size: f64) -> Option<f64> {
        if let Pattern::Walls(w) = self {
            return Some(w.share(size));
        }
        let frame = Frame {
            origin: DVec3::splat(-0.5),
            cell: 1.0 / ACROSS as f64,
            dims: [ACROSS; 3],
        };
        let part = filled(&self.unit(size).ok()?, frame, &|| false).ok()?;
        let sum: f64 = part.values().iter().map(|v| f64::from(*v)).sum();
        Some(sum / part.values().len() as f64)
    }

    /// The filled share for walls or struts from `sizes[0]` to `sizes[1]` parts
    /// of a cell.
    pub(super) fn shares(self, sizes: [f64; 2]) -> Option<Shares> {
        let of =
            |n: usize| self.share(sizes[0] + (sizes[1] - sizes[0]) * n as f64 / (SIZES - 1) as f64);
        let shares = (0..SIZES).map(of).collect::<Option<Vec<f64>>>()?;
        Some(Shares { sizes, shares })
    }
}

/// How stiff the pattern is along the edges of its cell at the least and the
/// largest size, as parts of its solid, and how much smaller voxels changed it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stiffness {
    pub(super) along: [f64; 2],
    pub(super) change: f64,
}

impl Pattern {
    /// Of a solid with this Poisson's ratio, on cells with `sizes`.
    pub(super) fn stiffness(self, sizes: [f64; 2], poisson: f64) -> Option<Stiffness> {
        /// Enough for a first look; Cell Constants goes further.
        const VOXELS: usize = 18;
        let solid = isotropic(1.0, poisson);
        let of = |size: f64| {
            let tape = self.unit(size).ok()?;
            let corner = DVec3::splat(-0.5);
            let own = EvenCell::of(&tape, corner, DVec3::ONE, VOXELS, (&solid, 0.0), &|| false);
            own.ok()
        };
        let (low, high) = (of(sizes[0])?, of(sizes[1])?);
        Some(Stiffness {
            along: [low.fine.along.young[0], high.fine.along.young[0]],
            change: low.change().max(high.change()),
        })
    }
}

/// The filled share over the size, straight between equal steps.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shares {
    sizes: [f64; 2],
    shares: Vec<f64>,
}

impl Shares {
    fn at(&self, size: f64) -> f64 {
        let wide = self.sizes[1] - self.sizes[0];
        if wide <= 0.0 {
            return self.shares[0];
        }
        let last = self.shares.len() - 1;
        let t = ((size - self.sizes[0]) / wide).clamp(0.0, 1.0) * last as f64;
        let n = (t as usize).min(last - 1);
        self.shares[n] + (t - n as f64) * (self.shares[n + 1] - self.shares[n])
    }
}

/// A value of a solution on voxels around a body.
#[derive(Clone, Debug)]
pub(super) struct Sampled {
    /// Not a number away from the body.
    pub(super) field: Dense<f32>,
    /// The middles that lie in the body.
    inside: Vec<bool>,
}

impl Sampled {
    /// Of body `i` with the mesh nodes `nodes`. `None` without its mesh.
    pub(super) fn of(gauge: &Gauge, i: usize, nodes: &[DVec3]) -> Option<Sampled> {
        let (reader, on) = gauge.of_body(i)?;
        let first = *nodes.first()?;
        let (lo, hi) = nodes
            .iter()
            .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let cell = ((hi - lo).element_product() / VOXELS).cbrt();
        // A layer beside the body, so that its surface lies between values.
        let frame = Frame::around(lo, hi, cell, 1).ok()?;
        const PIECE: usize = 512;
        let mut each = vec![(f32::NAN, false); frame.len()];
        threads::pieces(&mut each, PIECE, |piece, out| {
            for (n, v) in out.iter_mut().enumerate() {
                let p = frame.centre(frame.cube(piece * PIECE + n));
                let own = reader.at(p, 0.0);
                let inside = own.is_some();
                let Some(mix) = own.or_else(|| reader.at(p, cell)) else {
                    continue;
                };
                let value: f64 = mix.iter().map(|(n, w)| on[*n as usize] * w).sum();
                *v = (value as f32, inside);
            }
        });
        Some(Sampled {
            field: Dense::new(frame, each.iter().map(|v| v.0).collect()),
            inside: each.into_iter().map(|v| v.1).collect(),
        })
    }

    /// mm³, of the body.
    pub(super) fn volume(&self) -> f64 {
        let count = self.inside.iter().filter(|v| **v).count();
        count as f64 * self.field.frame().cell_volume()
    }

    /// The part of the body that is filled when its cells of side `cell` have
    /// the walls or struts `sizes`.
    pub(super) fn filled(&self, sizes: &Dense<f32>, cell: f64, shares: &Shares) -> f64 {
        let own = sizes.values().iter().zip(&self.inside);
        let own = own.filter(|(_, inside)| **inside);
        let (mut sum, mut count) = (0.0, 0.0);
        for (size, _) in own {
            sum += shares.at(f64::from(*size) / cell);
            count += 1.0;
        }
        if count > 0.0 {
            sum / count
        } else {
            0.0
        }
    }
}

/// What the user asked of the sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct AskedSizes {
    /// Where the value is low and where it is high, mm.
    pub(super) sizes: [f64; 2],
    /// The values that count as low and high; none: from the field.
    pub(super) range: Option<[f64; 2]>,
    /// mm.
    pub(super) smooth: f64,
}

impl AskedSizes {
    pub(super) fn sizing(&self, field: &Dense<f32>) -> Result<Sizing, SizingError> {
        let own = Sizing::over(field, self.sizes)?;
        Ok(Sizing {
            field: self.range.unwrap_or(own.field),
            smooth: self.smooth,
            ..own
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Thicker bars are stiffer, and a third of thin ones carries along an axis.
    #[test]
    fn a_thicker_bar_is_stiffer() {
        let bars = Pattern::Beams(Lattice::Cubic);
        let own = bars.stiffness([0.1, 0.2], 0.3).unwrap();
        let one = std::f64::consts::PI * 0.01;
        assert!(own.along[0] > one && own.along[0] < 1.6 * one, "{own:?}");
        assert!(own.along[1] > 3.0 * own.along[0] && own.along[1] < 1.0);
        assert_eq!(bars.stiffness([0.1, 0.3], 0.3), None, "too thick to build");
    }

    /// A sheet fills more the thicker it is: for a gyroid about 3.1 times its
    /// wall over the cell.
    #[test]
    fn a_thicker_wall_fills_more() {
        let gyroid = Pattern::Sheet(Tpms::Gyroid).shares([0.05, 0.25]).unwrap();
        assert!(gyroid.shares.windows(2).all(|s| s[0] < s[1]), "{gyroid:?}");
        let middle = gyroid.at(0.15);
        assert!((0.35..0.6).contains(&middle), "{middle}");
        assert_eq!(gyroid.at(0.0), gyroid.shares[0]);
        assert_eq!(gyroid.at(9.0), *gyroid.shares.last().unwrap());
        // Three bars of radius r through a cell: 3 pi r², less where they meet.
        let bars = Pattern::Beams(Lattice::Cubic).shares([0.1, 0.1]).unwrap();
        let share = bars.at(0.1);
        assert!(
            (share / (3.0 * std::f64::consts::PI * 0.01) - 0.9).abs() < 0.1,
            "{share}"
        );
    }

    #[test]
    fn low_and_high_come_from_the_field_or_the_user() {
        let frame = Frame {
            origin: DVec3::ZERO,
            cell: 1.0,
            dims: [100, 1, 1],
        };
        let field = Dense::of(frame, |p| p.x as f32).unwrap();
        let asked = AskedSizes {
            sizes: [2.0, 0.5],
            range: None,
            smooth: 0.0,
        };
        let own = asked.sizing(&field).unwrap();
        assert!(own.field[0] < 8.0 && own.field[1] > 92.0, "{:?}", own.field);
        let set = AskedSizes {
            range: Some([40.0, 60.0]),
            ..asked
        };
        let set = set.sizing(&field).unwrap();
        assert_eq!((set.of(10.0), set.of(50.0), set.of(90.0)), (2.0, 1.25, 0.5));
    }
}
