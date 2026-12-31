// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cell that repeats in all directions as if it were one even solid
//! (docs/design/even-cell.md): its nine constants along its axes, on voxels of
//! two finenesses so that one sees how far to trust them.

use crate::conducting::conducts;
use crate::fill::{filled, FillError};
use glam::DVec3;
use kangal_implicit::{BuildError, Tape};
use kangal_mixture::{Strewn, StrewnError};
use kangal_topology::elastic::{repeated, repeated_mix, ElasticError, Matrix6};
use kangal_voxel::Frame;
use std::fmt;

/// The constants along the axes of the cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Directions {
    /// Along x, y and z, MPa.
    pub young: [f64; 3],
    /// `yz, xz, xy`: how much it gets thinner along the second under a pull
    /// along the first, over how much longer it gets.
    pub poisson: [f64; 3],
    /// `yz, xz, xy`, MPa.
    pub shear: [f64; 3],
    /// How much pulls and shears go together, 0 to 1. Above 0 the axes of the
    /// cell are not those of the solid, and nine constants do not say all.
    pub coupled: f64,
}

/// What the gaps of a cell are filled with: the same Poisson's ratio, and so
/// much of the stiffness.
pub type Filler = f64;

/// What a cell is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuffs {
    pub solid: Matrix6,
    /// What is in the gaps; none: nothing.
    pub filler: Option<Matrix6>,
    /// How they pass heat, W/(m K), solid and filler; none: not asked for.
    pub conductivity: Option<[f64; 2]>,
}

impl Stuffs {
    /// A `solid`, and a filler with a part of its stiffness.
    pub fn of(solid: &Matrix6, filler: Filler) -> Stuffs {
        let part = solid.map(|row| row.map(|v| v * filler));
        Stuffs {
            solid: *solid,
            filler: (filler > 0.0).then_some(part),
            conductivity: None,
        }
    }
}

/// One fineness of a cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellStiffness {
    /// Voxels along its shortest side.
    pub voxels: usize,
    /// The part of the cell that is solid, without the filler.
    pub share: f64,
    /// In the order `xx, yy, zz, yz, zx, xy`, MPa.
    pub stiffness: Matrix6,
    pub along: Directions,
    /// Along its sides, W/(m K).
    pub conductivity: Option<[f64; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvenCell {
    pub coarse: CellStiffness,
    pub fine: CellStiffness,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CellError {
    Voxels,
    /// No size of its walls or struts fills so much of it.
    Share,
    /// The sides are in no proportion voxels can follow.
    Sides,
    /// It holds nothing in some direction.
    Loose,
    Build(BuildError),
    Fill(FillError),
    Elastic(ElasticError),
    Strewn(StrewnError),
}

impl fmt::Display for CellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CellError::Voxels => write!(f, "a cell needs 8 to {MOST_VOXELS} voxels along its side"),
            CellError::Share => write!(f, "no walls or struts of this cell fill so much of it"),
            CellError::Sides => write!(
                f,
                "the sides of the cell are too unlike for cubes of one size: make them multiples of \
                 a common length"
            ),
            CellError::Loose => write!(
                f,
                "the cell does not hold together in every direction when it is repeated"
            ),
            CellError::Build(e) => fmt::Display::fmt(e, f),
            CellError::Fill(e) => fmt::Display::fmt(e, f),
            CellError::Elastic(e) => fmt::Display::fmt(e, f),
            CellError::Strewn(e) => fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for CellError {}

/// Voxels along the shortest side, and all of them.
const MOST_VOXELS: usize = 96;
const MOST_CUBES: usize = 2_000_000;
/// A side may be so much longer or shorter than its cubes.
const OFF: f64 = 0.01;
/// The coarser look has this part of the voxels.
const COARSER: f64 = 2.0 / 3.0;
/// Less stiff than this part of the solid is loose.
const LOOSE: f64 = 1e-5;

/// The inverse; none when it has none.
fn inverse(m: &Matrix6) -> Option<Matrix6> {
    let mut a = *m;
    let mut out = [[0.0; 6]; 6];
    for (i, row) in out.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for c in 0..6 {
        let pivot =
            (c..6).max_by(|a_row, b_row| a[*a_row][c].abs().total_cmp(&a[*b_row][c].abs()))?;
        a.swap(c, pivot);
        out.swap(c, pivot);
        let own = a[c][c];
        if !(own.abs() > 0.0) {
            return None;
        }
        (a[c], out[c]) = (a[c].map(|v| v / own), out[c].map(|v| v / own));
        let (of_a, of_out) = (a[c], out[c]);
        for r in (0..6).filter(|r| *r != c) {
            let times = a[r][c];
            let less = |row: &mut [f64; 6], own: &[f64; 6]| {
                row.iter_mut().zip(own).for_each(|(v, o)| *v -= times * o);
            };
            less(&mut a[r], &of_a);
            less(&mut out[r], &of_out);
        }
    }
    let sound = out.iter().flatten().all(|v| v.is_finite());
    sound.then_some(out)
}

impl Directions {
    /// Those of a `stiffness` in the order `xx, yy, zz, yz, zx, xy`; none: it
    /// holds nothing in some direction.
    pub fn of(stiffness: &Matrix6) -> Option<Directions> {
        if !(0..6).all(|i| stiffness[i][i] > 0.0) {
            return None;
        }
        let s = inverse(stiffness)?;
        if !(0..6).all(|i| s[i][i] > 0.0) {
            return None;
        }
        let along = |i: usize, j: usize| -s[j][i] / s[i][i];
        let beside = |i: usize, j: usize| (s[i][j] / (s[i][i] * s[j][j]).sqrt()).abs();
        let mut coupled = 0.0f64;
        for i in 0..6 {
            for j in (i + 1).max(3)..6 {
                coupled = larger(coupled, beside(i, j));
            }
        }
        Some(Directions {
            young: [0, 1, 2].map(|i| 1.0 / s[i][i]),
            poisson: [along(1, 2), along(0, 2), along(0, 1)],
            shear: [3, 4, 5].map(|i| 1.0 / s[i][i]),
            coupled,
        })
    }

    fn all(&self) -> impl Iterator<Item = f64> + '_ {
        self.young.iter().chain(&self.shear).copied()
    }
}

/// The larger of two; what is no number stays.
fn larger(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b {
        a
    } else {
        b
    }
}

/// The cubes of a cell with these sides, `voxels` along the shortest or some
/// more, so that they fit the others.
fn cubes(sides: DVec3, voxels: usize) -> Result<Frame, CellError> {
    let short = sides.min_element();
    let sound = short > 0.0 && sides.is_finite();
    if !sound || !(8..=MOST_VOXELS).contains(&voxels) {
        return Err(CellError::Voxels);
    }
    let fits = |n: &usize| {
        let cell = short / *n as f64;
        let count = (sides / cell).to_array();
        count.iter().all(|c| (c / c.round() - 1.0).abs() <= OFF)
    };
    let n = (voxels..=2 * voxels).find(fits).ok_or(CellError::Sides)?;
    let cell = short / n as f64;
    let dims = (sides / cell).to_array().map(|c| c.round() as usize);
    if dims.iter().product::<usize>() > MOST_CUBES {
        return Err(CellError::Sides);
    }
    Ok(Frame {
        origin: DVec3::ZERO,
        cell,
        dims,
    })
}

/// The cubes of the cell between `corner` and `corner + sides`, and the part
/// of each that `tape` fills.
pub(crate) fn cut(
    tape: &Tape,
    corner: DVec3,
    sides: DVec3,
    voxels: usize,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<(Frame, Vec<f32>), CellError> {
    let mut frame = cubes(sides, voxels)?;
    // Half of what the cubes are longer or shorter to each side.
    let whole = DVec3::from_array(frame.dims.map(|d| d as f64)) * frame.cell;
    frame.origin = corner + 0.5 * (sides - whole);
    let part = filled(tape, frame, stopped).map_err(CellError::Fill)?;
    Ok((frame, part.values().to_vec()))
}

/// The constants of a cell of `dims` cubes whose solid part is `own`.
fn even_of(
    dims: [usize; 3],
    own: Vec<f32>,
    stuffs: &Stuffs,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<CellStiffness, CellError> {
    let share = own.iter().map(|v| f64::from(*v)).sum::<f64>() / own.len() as f64;
    let conductivity = match stuffs.conductivity {
        Some([solid, filler]) => {
            let mixed = |v: &f32| f64::from(*v) * solid + f64::from(1.0 - v) * filler;
            let all: Vec<f64> = own.iter().map(mixed).collect();
            Some(conducts(dims, &all, stopped).map_err(CellError::Elastic)?)
        }
        None => None,
    };
    let solid = &stuffs.solid;
    let even = match &stuffs.filler {
        Some(filler) => {
            let rest = own.iter().map(|v| 1.0 - v).collect();
            repeated_mix(dims, &[own, rest], &[*solid, *filler], stopped)
        }
        None => repeated(dims, &own, solid, stopped),
    };
    let even = even.map_err(CellError::Elastic)?;
    if (0..6).any(|i| even.stiffness[i][i] < LOOSE * solid[i][i]) {
        return Err(CellError::Loose);
    }
    Ok(CellStiffness {
        voxels: dims.into_iter().min().unwrap_or(0),
        share,
        stiffness: even.stiffness,
        along: Directions::of(&even.stiffness).ok_or(CellError::Loose)?,
        conductivity,
    })
}

fn mean<'a>(all: impl Iterator<Item = &'a CellStiffness> + Clone) -> Option<CellStiffness> {
    let first = all.clone().next()?;
    let part = 1.0 / all.clone().count() as f64;
    let mut out = CellStiffness {
        share: 0.0,
        stiffness: [[0.0; 6]; 6],
        conductivity: first.conductivity.map(|_| [0.0; 3]),
        ..*first
    };
    for one in all {
        out.share += part * one.share;
        for (row, other) in out.stiffness.iter_mut().zip(&one.stiffness) {
            row.iter_mut().zip(other).for_each(|(v, o)| *v += part * o);
        }
        if let Some((k, other)) = out.conductivity.as_mut().zip(one.conductivity) {
            k.iter_mut().zip(other).for_each(|(v, o)| *v += part * o);
        }
    }
    out.along = Directions::of(&out.stiffness)?;
    Some(out)
}

fn fewer(voxels: usize) -> usize {
    ((voxels as f64 * COARSER) as usize).max(8)
}

impl EvenCell {
    /// The cell between `corner` and `corner + sides` that `tape` fills, on
    /// `voxels` along its shortest side and once more on two thirds of them.
    /// `solid`: the stiffness of what fills it, and what part of that the gaps
    /// have.
    pub fn of(
        tape: &Tape,
        corner: DVec3,
        sides: DVec3,
        voxels: usize,
        solid: (&Matrix6, Filler),
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<EvenCell, CellError> {
        let stuffs = Stuffs::of(solid.0, solid.1);
        EvenCell::mixed(tape, corner, sides, voxels, &stuffs, stopped)
    }

    /// The same with a filler of its own kind, and how it passes heat.
    pub fn mixed(
        tape: &Tape,
        corner: DVec3,
        sides: DVec3,
        voxels: usize,
        stuffs: &Stuffs,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<EvenCell, CellError> {
        let look = |voxels: usize| {
            let (frame, own) = cut(tape, corner, sides, voxels, stopped)?;
            even_of(frame.dims, own, stuffs, stopped)
        };
        Ok(EvenCell {
            coarse: look(fewer(voxels))?,
            fine: look(voxels)?,
        })
    }

    /// A cell of side 1 with pieces laid by chance in it.
    pub fn strewn(
        pieces: &Strewn,
        voxels: usize,
        stuffs: &Stuffs,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<EvenCell, CellError> {
        if !(8..=MOST_VOXELS).contains(&voxels) {
            return Err(CellError::Voxels);
        }
        let look = |n: usize| even_of([n; 3], pieces.shares(n), stuffs, stopped);
        Ok(EvenCell {
            coarse: look(fewer(voxels))?,
            fine: look(voxels)?,
        })
    }

    /// The mean of several, such as pieces laid by chance once more, and the
    /// largest part by which a modulus of one is off it.
    pub fn mean_of(all: &[EvenCell]) -> Option<(EvenCell, f64)> {
        let own = EvenCell {
            coarse: mean(all.iter().map(|c| &c.coarse))?,
            fine: mean(all.iter().map(|c| &c.fine))?,
        };
        let off = all.iter().flat_map(|c| {
            let both = c.fine.along.all().zip(own.fine.along.all());
            both.map(|(one, mean)| (one / mean - 1.0).abs())
        });
        let off = off.fold(0.0, larger);
        Some((own, off))
    }

    /// The largest change of a modulus from the coarser voxels to the finer
    /// ones, as a part of it.
    pub fn change(&self) -> f64 {
        let both = self.coarse.along.all().zip(self.fine.along.all());
        let off = both.map(|(c, f)| (c / f - 1.0).abs());
        off.fold(0.0, larger)
    }

    /// Its bulk stiffness as a part of the largest a mixture without
    /// directions can have (Hashin and Shtrikman 1963).
    pub fn of_most(&self, material: &Matrix6, filler: Filler) -> f64 {
        let bulk = |c: &Matrix6| {
            let own = c[0][0] + c[1][1] + c[2][2];
            (own + 2.0 * (c[0][1] + c[1][2] + c[2][0])) / 9.0
        };
        let (k, g, f) = (bulk(material), material[3][3], self.fine.share);
        if f >= 1.0 || filler >= 1.0 {
            return bulk(&self.fine.stiffness) / k;
        }
        let less = (filler - 1.0) * k;
        let most = k + (1.0 - f) / (1.0 / less + 3.0 * f / (3.0 * k + 4.0 * g));
        bulk(&self.fine.stiffness) / most
    }
}

/// The size of walls or struts with which the pattern `cell` (of side 1 around
/// the origin) fills `share` of itself; sizes are looked for up to `most`.
pub fn size_for(
    cell: impl Fn(f64) -> Result<Tape, BuildError>,
    share: f64,
    most: f64,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<f64, CellError> {
    const ACROSS: usize = 32;
    let frame = Frame {
        origin: DVec3::splat(-0.5),
        cell: 1.0 / ACROSS as f64,
        dims: [ACROSS; 3],
    };
    let fills = |size: f64| -> Result<f64, CellError> {
        let tape = cell(size).map_err(CellError::Build)?;
        let part = filled(&tape, frame, stopped).map_err(CellError::Fill)?;
        let sum: f64 = part.values().iter().map(|v| f64::from(*v)).sum();
        Ok(sum / part.values().len() as f64)
    };
    let (mut low, mut high) = (0.0, most);
    if !(share > 0.0) || fills(most)? < share {
        return Err(CellError::Share);
    }
    for _ in 0..14 {
        let middle = 0.5 * (low + high);
        match fills(middle)? < share {
            true => low = middle,
            false => high = middle,
        }
    }
    let size = 0.5 * (low + high);
    // Thinner than the voxels can see.
    let is_met = (fills(size)? - share).abs() <= 0.05 * share;
    is_met.then_some(size).ok_or(CellError::Share)
}

/// Layers across z, `share` of them of the solid `material` and the rest with
/// the part `filler` of its stiffness, in closed form (Backus 1962; Jones,
/// "Mechanics of Composite Materials").
pub fn layered(material: &Matrix6, share: f64, filler: Filler) -> Matrix6 {
    let mean = |f: &dyn Fn(f64) -> f64| match share < 1.0 {
        true => share * f(1.0) + (1.0 - share) * f(filler),
        false => f(1.0),
    };
    let (m, l, g) = (material[0][0], material[0][1], material[3][3]);
    // A gap has no stiffness across, nor has the whole then.
    let over = |v: f64| if v.is_finite() { 1.0 / v } else { 0.0 };
    let across = over(mean(&|s| 1.0 / (s * m)));
    let slide = over(mean(&|s| 1.0 / (s * g)));
    let ratio = l / m;
    let plain = mean(&|s| s * (m - l * ratio)) + ratio * ratio * across;
    let beside = mean(&|s| s * (l - l * ratio)) + ratio * ratio * across;
    let mut out = [[0.0; 6]; 6];
    (out[0][0], out[1][1], out[2][2]) = (plain, plain, across);
    (out[0][1], out[1][0]) = (beside, beside);
    for (i, j) in [(0, 2), (2, 0), (1, 2), (2, 1)] {
        out[i][j] = ratio * across;
    }
    (out[3][3], out[4][4], out[5][5]) = (slide, slide, mean(&|s| s * g));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_implicit::{Graph, LatticeKind};
    use kangal_topology::elastic::stiffness::isotropic;

    fn never() -> bool {
        false
    }

    fn box_between(lo: DVec3, hi: DVec3) -> Tape {
        let mut g = Graph::new();
        let root = g.cuboid_between(lo, hi).unwrap();
        Tape::new(&g, root).unwrap()
    }

    #[test]
    fn a_full_cell_has_the_constants_of_its_solid() {
        let own = Directions::of(&isotropic(200.0, 0.3)).unwrap();
        for i in 0..3 {
            assert!((own.young[i] - 200.0).abs() < 1e-9);
            assert!((own.poisson[i] - 0.3).abs() < 1e-12);
            assert!((own.shear[i] - 200.0 / 2.6).abs() < 1e-9);
        }
        assert!(own.coupled < 1e-12);
    }

    /// A layer that fills a quarter of a flat cell, with a soft filler: voxels
    /// against the closed form.
    #[test]
    fn a_layered_cell_has_its_closed_form() {
        let d = isotropic(100.0, 0.25);
        let tape = box_between(DVec3::new(-9.0, -9.0, 0.0), DVec3::new(9.0, 9.0, 2.0));
        let sides = DVec3::new(8.0, 8.0, 8.0);
        let own = EvenCell::of(&tape, DVec3::ZERO, sides, 12, (&d, 0.1), &never).unwrap();
        let known = layered(&d, 0.25, 0.1);
        assert!((own.fine.share - 0.25).abs() < 1e-3);
        let both = own
            .fine
            .stiffness
            .iter()
            .flatten()
            .zip(known.iter().flatten());
        for (found, wanted) in both {
            let off = (found - wanted).abs();
            assert!(off < 1e-3 * known[0][0], "{found} for {wanted}");
        }
        assert!(own.change() < 1e-3);
        assert_eq!(own.fine.conductivity, None);
        // By the rule of mixtures along the layers, nearly.
        let along = Directions::of(&known).unwrap();
        assert!(
            (along.young[0] / 32.5 - 1.0).abs() < 0.01,
            "{}",
            along.young[0]
        );
        assert!(along.young[2] < along.young[0]);
    }

    /// Balls by chance lie between the bounds of Hashin and Shtrikman 1963,
    /// near the lower one: they are the stiffer part.
    #[test]
    fn balls_by_chance_keep_the_bounds() {
        let stuffs = Stuffs {
            solid: isotropic(72_000.0, 0.22),
            filler: Some(isotropic(3000.0, 0.35)),
            conductivity: Some([1.0, 0.25]),
        };
        let every = [1.0 / 3.0; 3];
        let balls = Strewn::new(12, 0.2, 1.0, every, 5, &never).unwrap();
        let own = EvenCell::strewn(&balls, 24, &stuffs, &never).unwrap();
        let c = &own.fine.stiffness;
        let bulk = (0..3).map(|i| c[i][..3].iter().sum::<f64>()).sum::<f64>() / 9.0;
        assert!(bulk > 0.98 * 4377.965 && bulk < 5200.0, "{bulk}");
        let k = own.fine.conductivity.unwrap();
        assert!(k.iter().all(|k| *k > 0.32 && *k < 0.37), "{k:?}");
        let (same, off) = EvenCell::mean_of(&[own, own]).unwrap();
        assert!(off < 1e-9 && (same.fine.share - own.fine.share).abs() < 1e-12);
    }

    #[test]
    fn what_does_not_hold_together_is_refused() {
        let d = isotropic(100.0, 0.25);
        assert_eq!(Directions::of(&layered(&d, 0.5, 0.0)), None);
        let tape = box_between(DVec3::splat(1.0), DVec3::splat(3.0));
        let alone = EvenCell::of(&tape, DVec3::ZERO, DVec3::splat(4.0), 8, (&d, 0.0), &never);
        assert!(alone.is_err());
        let odd = DVec3::new(1.0, 1.013, 40.0);
        assert!(cubes(DVec3::new(1.0, 1.0, 1e4), 8).is_err());
        assert!(cubes(odd, 8).is_err());
        assert_eq!(
            cubes(DVec3::new(2.0, 3.0, 5.0), 9).unwrap().dims,
            [10, 15, 25]
        );
    }

    /// Struts along the edges, thin: a third of them carries along each axis
    /// (Gibson and Ashby, "Cellular Solids": E = share / 3 for a stretched
    /// cubic grid), and nothing is stiffer than can be.
    #[test]
    fn a_cubic_grid_of_struts() {
        let cell = |r: f64| {
            let mut g = Graph::new();
            let radius = g.constant(r)?;
            let root = g.lattice(LatticeKind::Cubic, 1.0, radius, 0.0)?;
            Tape::new(&g, root)
        };
        let size = size_for(cell, 0.1, 0.249, &never).unwrap();
        // Three struts less their crossing.
        let theory = 3.0 * std::f64::consts::PI * size * size;
        assert!(theory > 0.1 && theory < 0.13, "{size}: {theory}");
        let d = isotropic(1000.0, 0.3);
        let tape = cell(size).unwrap();
        let corner = DVec3::splat(-0.5);
        let own = EvenCell::of(&tape, corner, DVec3::ONE, 32, (&d, 0.0), &never).unwrap();
        let e = own.fine.along.young[0] / 1000.0;
        println!("{e} for {}, change {}", 0.1 / 3.0, own.change());
        assert!(e > 0.1 / 3.0 && e < 1.4 * 0.1 / 3.0, "{e}");
        let most = own.of_most(&d, 0.0);
        assert!(most > 0.0 && most < 1.0001, "{most}");
        assert_eq!(size_for(cell, 0.99, 0.249, &never), Err(CellError::Share));
    }
}
