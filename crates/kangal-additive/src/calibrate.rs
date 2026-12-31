// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much a layer shrinks on a printer, from strips that were printed
//! on legs, cut free from one end on and measured
//! (docs/design/additive.md, "One's own printer"): the strain is looked for
//! with which our own build bends the strip as far.

use crate::{build, Grid, Material, Plan, PrintError, Stays};
use glam::DVec3;
use kangal_voxel::Frame;
use std::fmt;

/// A strip on legs, its long side along an axis of the printer. Where it is cut
/// free it stands on a leg and a gap in turns, a leg first; the rest is solid
/// down to the plate. Lying flat on the plate a strip hardly bends: every layer
/// is held as firmly as the one before, and all are stretched alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    /// Along y of the printer; else along x.
    pub along_y: bool,
    /// mm.
    pub length: f64,
    pub width: f64,
    /// Above its legs.
    pub height: f64,
    /// How high the legs are; 0: it lies flat.
    pub legs: f64,
    /// How thick a leg is along the strip, and the gap to the next.
    pub leg: f64,
    pub gap: f64,
    /// So much of its length was cut free, from one end on.
    pub cut: f64,
    /// How far that end rose, mm.
    pub rose: f64,
}

/// What the strips say of the printer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calibrated {
    /// How much a layer shrinks along x and y of the printer.
    pub strain: [f64; 2],
    /// By how many per cent the strain changes when a rise is measured one per
    /// cent larger. Large once the strip yields: then the rise says little of
    /// the strain.
    pub sensitivity: f64,
    /// The side of the cubes it was found with, mm; each is one layer high.
    /// The strain belongs to them: with smaller ones the same strain bends a
    /// part further.
    pub cell: f64,
    /// How often a strip was built.
    pub builds: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StripError {
    /// A size makes no sense, by its name.
    Size(&'static str),
    /// So long for its height that it would take too many cubes.
    Slender,
    /// Both strips lie along the same axis.
    SameAxis,
    /// With no strain does the end rise so far; the largest rise there is.
    TooFar(f64),
    Print(PrintError),
}

impl From<PrintError> for StripError {
    fn from(e: PrintError) -> StripError {
        StripError::Print(e)
    }
}

impl fmt::Display for StripError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StripError::Size(what) => write!(f, "{what} makes no sense"),
            StripError::Slender => write!(
                f,
                "the strip is too long or too wide for its height: use a thicker or a shorter one"
            ),
            StripError::SameAxis => write!(f, "both strips lie along the same axis"),
            StripError::TooFar(most) => write!(
                f,
                "with this material the end rises by {most:.3} mm at most, whatever the strain: \
                 its yield strength is higher, or the strip was measured otherwise"
            ),
            StripError::Print(e) => fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for StripError {}

/// Cubes over the height of the strip above its legs at least, and in all of
/// it at most.
const HIGH: f64 = 3.0;
const MOST: f64 = 60_000.0;
/// The rise is met to within this part of it.
const MET: f64 = 2e-3;
/// No layer shrinks by more.
const LARGEST: f64 = 0.2;
/// A first look at how the strip bends, small enough to stay elastic.
const SMALL: f64 = 1e-5;
/// Two strips are fitted in turns, at most so often.
const TURNS: usize = 8;
const STEPS: usize = 40;

/// How much of the piece from `a` to `b` lies between `lo` and `hi`.
fn within([a, b]: [f64; 2], lo: f64, hi: f64) -> f64 {
    ((b.min(hi) - a.max(lo)) / (b - a)).clamp(0.0, 1.0)
}

impl Strip {
    fn check(&self) -> Result<(), StripError> {
        let good = |v: f64| v.is_finite() && v > 0.0;
        let leg = |v: f64| self.legs == 0.0 || good(v);
        for (is_good, what) in [
            (good(self.length), "the length of the strip"),
            (good(self.width), "the width of the strip"),
            (good(self.height), "the height of the strip"),
            (good(self.cut), "the length cut free"),
            (good(self.rose), "the measured rise"),
            (
                self.legs >= 0.0 && self.legs.is_finite(),
                "the height of the legs",
            ),
            (leg(self.leg), "the thickness of a leg"),
            (leg(self.gap), "the gap between two legs"),
        ] {
            if !is_good {
                return Err(StripError::Size(what));
            }
        }
        // Something has to stay on the plate, and a beam is longer than high.
        let cell = self.cell();
        if self.cut > self.length - 2.0 * cell || self.cut < 2.0 * self.height {
            return Err(StripError::Size(
                "the length cut free, which is twice the height at least and less than the strip,",
            ));
        }
        if self.rose > 0.5 * self.cut {
            return Err(StripError::Size("the measured rise"));
        }
        let all = self.length * self.width * (self.legs + self.height);
        match all / cell.powi(3) > MOST {
            true => Err(StripError::Slender),
            false => Ok(()),
        }
    }

    /// The side of the cubes: so many of them make the length cut free.
    fn cell(&self) -> f64 {
        let own = self.height / HIGH;
        let own = match self.legs > 0.0 {
            true => own.min(self.leg).min(self.gap),
            false => own,
        };
        self.cut / (self.cut / own).ceil().max(1.0)
    }

    /// How much of the piece `at` of its length stands on the plate: a leg and
    /// a gap in turns where it is cut free, all of it where it stays.
    fn stands(&self, at: [f64; 2]) -> f64 {
        let mut sum = within(at, self.cut, self.length);
        let mut from = 0.0;
        while from < self.cut.min(at[1]) {
            sum += within(at, from, (from + self.leg).min(self.cut));
            from += self.leg + self.gap;
        }
        sum.min(1.0)
    }

    /// The strip in cubes, and how many of them make its cut length.
    fn grid(&self) -> (Grid, usize) {
        let cell = self.cell();
        let count = |v: f64| ((v / cell - 1e-6).ceil() as usize).max(1);
        let high = self.legs + self.height;
        let (long, wide) = (count(self.length), count(self.width));
        let dims = match self.along_y {
            false => [long, wide, count(high)],
            true => [wide, long, count(high)],
        };
        let frame = Frame {
            origin: DVec3::ZERO,
            cell,
            dims,
        };
        let share = |p: DVec3| {
            let (l, w) = if self.along_y { (p.y, p.x) } else { (p.x, p.y) };
            let piece = |v: f64| [v - 0.5 * cell, v + 0.5 * cell];
            let above = within(piece(p.z), self.legs, high);
            let below = within(piece(p.z), 0.0, self.legs);
            let foot = if below > 0.0 {
                self.stands(piece(l))
            } else {
                0.0
            };
            let across = within(piece(w), 0.0, self.width);
            let along = within(piece(l), 0.0, self.length);
            (across * along * (above + below * foot)) as f32
        };
        (Grid::of(frame, share), (self.cut / cell).round() as usize)
    }

    /// How far the cut end rises when a layer shrinks by `strain` along x and
    /// y of the printer.
    pub fn rises(
        &self,
        material: Material,
        strain: [f64; 2],
        stopped: &dyn Fn() -> bool,
    ) -> Result<f64, StripError> {
        self.check()?;
        let (grid, free) = self.grid();
        let [nx, ny, high] = grid.frame.dims;
        let (long, wide) = if self.along_y { (ny, nx) } else { (nx, ny) };
        let plan = Plan {
            material,
            strain: [-strain[0], -strain[1], 0.0],
            keep: Vec::new(),
        };
        let built = build(&grid, &plan, &mut |_| {}, stopped)?;
        // A node by its place along the strip and across it.
        let node = |l: usize, w: usize, k: usize| {
            let (i, j) = if self.along_y { (w, l) } else { (l, w) };
            i + (nx + 1) * (j + (ny + 1) * k)
        };
        let held = (free..=long).flat_map(|l| (0..=wide).map(move |w| node(l, w, 0)));
        let cut = built.release(&grid, &Stays::At(held.collect()), stopped)?;
        let end = (0..=wide).map(|w| cut.sprung[node(0, w, high)].z);
        Ok(end.sum::<f64>() / (wide + 1) as f64)
    }
}

/// The strain between 0 and [`LARGEST`] with which `rises` gives `wanted`;
/// `first` is the first one tried, `at_low` the rise without any. `rises` grows with the strain until it no
/// longer does.
fn strain_for(
    rises: &mut dyn FnMut(f64) -> Result<f64, StripError>,
    wanted: f64,
    first: f64,
    mut at_low: f64,
) -> Result<f64, StripError> {
    let is_met = |r: f64| (r / wanted - 1.0).abs() <= MET;
    if at_low >= wanted {
        return Err(StripError::Size(
            "the rise of one strip beside that of the other",
        ));
    }
    let mut low = 0.0;
    let mut high = first.clamp(SMALL, LARGEST);
    let mut at_high = rises(high)?;
    while at_high < wanted && !is_met(at_high) {
        // Once all of it yields a larger strain bends it no further.
        if high >= LARGEST || at_high <= at_low * (1.0 + MET) {
            return Err(StripError::TooFar(at_high.max(at_low)));
        }
        (low, at_low) = (high, at_high);
        high = (high * 1.6).min(LARGEST);
        at_high = rises(high)?;
    }
    if is_met(at_high) {
        return Ok(high);
    }
    // Between both the straight line is followed; an end that stays twice
    // counts half, so that both come nearer (the Illinois rule).
    let (mut under, mut over) = (at_low - wanted, at_high - wanted);
    let mut stayed = 0i32;
    for _ in 0..STEPS {
        let at = low + (high - low) * under / (under - over);
        let got = rises(at)?;
        if is_met(got) {
            return Ok(at);
        }
        if got < wanted {
            (low, under) = (at, got - wanted);
            if stayed == 1 {
                over *= 0.5;
            }
            stayed = 1;
        } else {
            (high, over) = (at, got - wanted);
            if stayed == -1 {
                under *= 0.5;
            }
            stayed = -1;
        }
    }
    Ok(0.5 * (low + high))
}

/// The strain of the printer that `strips` were made on, of `material`: one
/// strip, with the same strain along both axes, or two, one along each.
pub fn calibrate(
    strips: &[Strip],
    material: Material,
    stopped: &dyn Fn() -> bool,
) -> Result<Calibrated, StripError> {
    let one = match strips {
        [_] => true,
        [a, b] if a.along_y != b.along_y => false,
        [_, _] => return Err(StripError::SameAxis),
        _ => return Err(StripError::Size("the number of strips")),
    };
    for s in strips {
        s.check()?;
    }
    let mut builds = 0;
    // As it would be if nothing yielded: nearly right, or too small.
    let elastic = Material {
        yields: None,
        ..material
    };
    let mut strain = [0.0; 2];
    for s in strips {
        let small = s.rises(elastic, [SMALL; 2], stopped)?;
        builds += 1;
        if !(small > 0.0) {
            return Err(StripError::TooFar(0.0));
        }
        strain[usize::from(s.along_y)] = SMALL * s.rose / small;
    }
    if one {
        let s = &strips[0];
        let first = strain[usize::from(s.along_y)];
        let mut rises = |v: f64| {
            builds += 1;
            s.rises(material, [v; 2], stopped)
        };
        let found = strain_for(&mut rises, s.rose, first, 0.0)?;
        strain = [found; 2];
    } else {
        for _ in 0..TURNS {
            let before = strain;
            for s in strips {
                let own = usize::from(s.along_y);
                let mut rises = |v: f64| {
                    builds += 1;
                    let mut both = strain;
                    both[own] = v;
                    s.rises(material, both, stopped)
                };
                // What the other axis does alone.
                let alone = rises(0.0)?;
                strain[own] = strain_for(&mut rises, s.rose, before[own], alone)?;
            }
            let mut moved = (0..2).map(|i| (strain[i] / before[i] - 1.0).abs());
            if moved.all(|m| m < 2.0 * MET) {
                break;
            }
        }
    }
    // A little more strain, on the strip that says the least.
    const MORE: f64 = 0.05;
    let mut sensitivity = 0f64;
    for s in strips {
        let more = strain.map(|v| v * (1.0 + MORE));
        let [now, then] = [strain, more].map(|v| s.rises(material, v, stopped));
        builds += 2;
        let grows = (then? / now? - 1.0) / MORE;
        let own = if grows > 0.0 {
            1.0 / grows
        } else {
            f64::INFINITY
        };
        sensitivity = sensitivity.max(own);
    }
    Ok(Calibrated {
        strain,
        sensitivity,
        cell: strips[0].cell(),
        builds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NICKEL: Material = Material {
        young: 207_000.0,
        poisson: 0.278,
        yields: Some(630.0),
    };

    fn never() -> bool {
        false
    }

    fn strip(along_y: bool) -> Strip {
        Strip {
            along_y,
            length: 40.0,
            width: 4.0,
            height: 3.0,
            legs: 3.0,
            leg: 1.0,
            gap: 1.0,
            cut: 30.0,
            rose: 1.0,
        }
    }

    /// `s` as it would be measured on a printer with `strain`.
    fn measured(s: Strip, material: Material, strain: [f64; 2]) -> Strip {
        let rose = s.rises(material, strain, &never).unwrap();
        Strip { rose, ..s }
    }

    #[test]
    fn a_strip_that_never_yields_answers_in_proportion() {
        let soft = Material {
            yields: None,
            ..NICKEL
        };
        let [one, two] = [0.001, 0.002].map(|v| strip(false).rises(soft, [v; 2], &never).unwrap());
        assert!(one > 0.0 && (two / one - 2.0).abs() < 1e-3, "{one} {two}");
        let s = measured(strip(false), soft, [0.003; 2]);
        let found = calibrate(&[s], soft, &never).unwrap();
        assert!((found.strain[0] / 0.003 - 1.0).abs() < 5e-3, "{found:?}");
        assert!((found.sensitivity - 1.0).abs() < 0.02, "{found:?}");
        assert_eq!(found.cell, 1.0);
        // Both ends of the axis are alike: a strip along y says the same.
        let other = strip(true).rises(soft, [0.001; 2], &never).unwrap();
        assert!((other / one - 1.0).abs() < 1e-3, "{other} for {one}");
    }

    /// The strain a strip was made with comes back, also when it yields.
    #[test]
    fn a_known_strain_comes_back() {
        let s = measured(strip(false), NICKEL, [0.0025; 2]);
        let found = calibrate(&[s], NICKEL, &never).unwrap();
        assert_eq!(found.strain[0], found.strain[1]);
        // As near as the rise is met and says anything.
        let near = 3.0 * MET * found.sensitivity.max(1.0);
        assert!((found.strain[0] / 0.0025 - 1.0).abs() < near, "{found:?}");
    }

    /// Flat on its plate every layer is held alike: only the ends bend.
    #[test]
    fn a_strip_needs_legs_to_bend() {
        let soft = Material {
            yields: None,
            ..NICKEL
        };
        let flat = Strip {
            legs: 0.0,
            ..strip(false)
        };
        let [on_legs, lying] =
            [strip(false), flat].map(|s| s.rises(soft, [0.002; 2], &never).unwrap());
        assert!(lying < 0.5 * on_legs, "{lying} for {on_legs}");
        // The legs stand where they are said to.
        let own = strip(false);
        assert_eq!(
            [0.5, 1.5, 2.5].map(|x| own.stands([x - 0.5, x + 0.5])),
            [1.0, 0.0, 1.0]
        );
        assert_eq!(own.stands([35.0, 36.0]), 1.0);
        let (grid, free) = own.grid();
        assert_eq!((grid.frame.dims, free), ([40, 4, 6], 30));
        let volume = 40.0 * 4.0 * 3.0 + (15.0 + 10.0) * 4.0 * 3.0;
        assert!((grid.volumes()[0] - volume).abs() < 1e-3);
    }

    #[test]
    fn two_strips_tell_both_axes() {
        let soft = Material {
            yields: None,
            ..NICKEL
        };
        let made = [0.004, 0.002];
        let both = [false, true].map(|y| measured(strip(y), soft, made));
        assert!(both[0].rose > both[1].rose);
        let found = calibrate(&both, soft, &never).unwrap();
        for (got, want) in found.strain.into_iter().zip(made) {
            assert!((got / want - 1.0).abs() < 0.01, "{found:?}");
        }
        let same = [both[0], both[0]];
        assert_eq!(calibrate(&same, soft, &never), Err(StripError::SameAxis));
    }

    #[test]
    fn what_no_strain_can_do_is_said() {
        let far = Strip {
            rose: 14.0,
            ..strip(false)
        };
        let e = calibrate(&[far], NICKEL, &never).unwrap_err();
        assert!(
            matches!(e, StripError::TooFar(most) if most > 0.0 && most < 14.0),
            "{e}"
        );
        let all = Strip {
            cut: 40.0,
            ..strip(false)
        };
        assert!(matches!(
            calibrate(&[all], NICKEL, &never),
            Err(StripError::Size(_))
        ));
        let foil = Strip {
            height: 0.1,
            legs: 0.0,
            ..strip(false)
        };
        assert_eq!(calibrate(&[foil], NICKEL, &never), Err(StripError::Slender));
    }
}
