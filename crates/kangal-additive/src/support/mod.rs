// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports as a body of their own (docs/design/additive.md, "Supports"):
//! thin crossing walls, trees or a lattice below what hangs. They touch the
//! part only with thin necks, so that they break or cut off, and keep a gap
//! to it everywhere else.

mod forms;
mod rules;
mod tree;
mod zone;

use crate::{Grid, PrintError};
use glam::DVec3;
use kangal_kernel::geom::Tri;
use kangal_voxel::distance::signed_distance;
use kangal_voxel::parts::parts;
use kangal_voxel::{Dense, Frame, Smoothness, Sparse, SparseError};
use zone::Zone;

/// More cubes are not sampled.
const MOST: usize = 24_000_000;
/// Cubes across the thinnest place.
const ACROSS: f64 = 2.5;
/// The band of the distances kept, in cubes.
const BAND: f64 = 4.0;

pub use rules::{whole_layers, Cover, Left, Mark, Rules};

/// What they are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Thin walls that cross.
    Walls,
    /// Branches that join on their way down.
    Trees,
    /// Struts that lean by 45°.
    Lattice,
}

/// How supports are to be; lengths in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub form: Form,
    /// What is flatter than this from the horizontal is held.
    pub angle: f64,
    /// From wall to wall, branch to branch or strut to strut.
    pub pitch: f64,
    /// Of a wall, a strut or a branch before it joins others.
    pub thick: f64,
    /// Across a neck where it touches the part.
    pub neck: f64,
    /// Along a neck.
    pub neck_height: f64,
    /// Between the supports and the part beside them.
    pub gap: f64,
}

/// Finished supports.
#[derive(Clone, Debug)]
pub struct Supports {
    /// Signed distances in the coordinates of the part.
    pub body: Sparse,
    /// mm³
    pub volume: f64,
    /// Where they touch the part, mm².
    pub contact: f64,
    /// Branches of trees that stand more than 30 times as high as they are
    /// thick; whether they hold is not computed.
    pub slender: usize,
}

impl From<SparseError> for PrintError {
    fn from(e: SparseError) -> PrintError {
        match e {
            SparseError::Frame(e) => PrintError::Frame(e),
            SparseError::Stopped => PrintError::Stopped,
            SparseError::Band | SparseError::TooFine { .. } => {
                PrintError::Value("the size of the necks")
            }
        }
    }
}

impl Shape {
    fn check(&self) -> Result<(), PrintError> {
        let sound = |v: f64| v.is_finite() && v > 0.0;
        if !(sound(self.thick) && sound(self.neck) && sound(self.neck_height)) {
            return Err(PrintError::Value("the thickness of the supports"));
        }
        if !(self.pitch > self.thick && self.neck <= self.thick) {
            return Err(PrintError::Value("the distance between the supports"));
        }
        if !(self.gap >= 0.0 && self.angle > 0.0 && self.angle < 1.6) {
            return Err(PrintError::Value("the gap or the angle of the supports"));
        }
        Ok(())
    }

    /// The side of the cubes they are sampled in: fine enough that the gaps of
    /// `rules` do not close.
    fn cell(&self, rules: &Rules) -> f64 {
        let gaps = [rules.above, rules.below].into_iter().filter(|g| *g > 0.0);
        gaps.fold(self.neck.min(self.thick) / ACROSS, |c, g| c.min(0.5 * g))
    }
}

/// Supports for the part with the closed skin `tris` built along `up`;
/// `None`: nothing hangs.
pub fn supports(
    tris: &[Tri],
    up: DVec3,
    shape: &Shape,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Supports>, PrintError> {
    supports_by(tris, up, shape, &Rules::default(), stopped).map(|made| made.0)
}

/// [`supports`] where `rules` ask for them; beside them what hangs and could
/// not be held.
pub fn supports_by(
    tris: &[Tri],
    up: DVec3,
    shape: &Shape,
    rules: &Rules,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<(Option<Supports>, Left), PrintError> {
    shape.check()?;
    if ![rules.above, rules.below]
        .iter()
        .all(|g| g.is_finite() && *g >= 0.0)
    {
        return Err(PrintError::Value("the gap above or below the supports"));
    }
    let cell = shape.cell(rules);
    // The part itself need not be as fine as the necks.
    let mut grid = Grid::new(tris, up, 0.0)?;
    let fine = cell.max(0.35 * grid.frame.cell);
    if fine < grid.frame.cell {
        grid = Grid::new(tris, up, fine)?;
    }
    let left = rules::hold(&mut grid, tris, shape.angle, rules);
    let Some(zone) = Zone::new(&grid) else {
        return Ok((None, left));
    };
    let (lo, hi) = zone.bounds();
    let frame = Frame::around(lo, hi, cell, 3)?;
    if frame.len() > MOST {
        return Err(PrintError::TooFine {
            cubes: frame.len(),
            most: MOST,
        });
    }
    let form = forms::Field::new(shape, rules, &zone, frame)?;
    if stopped() {
        return Err(PrintError::Stopped);
    }
    // Above 0 inside, as the search for the distances wants it.
    let mut field = Dense::of(frame, |p| match stopped() {
        true => -1.0,
        false => -form.at(p) as f32,
    })?;
    if stopped() {
        return Err(PrintError::Stopped);
    }
    drop_loose(&mut field, &zone, shape, rules);
    let inside = field.values().iter().filter(|v| **v > 0.0).count();
    if inside == 0 {
        return Ok((None, left));
    }
    let touching = field.values().iter().enumerate().filter(|(e, v)| {
        let room = zone.room(frame.centre(frame.cube(*e)));
        **v > 0.0 && room.is_some_and(|r| (0.0..cell).contains(&r.above))
    });
    let contact = touching.count() as f64 * cell * cell;
    let distance = signed_distance(&field, 0.0, Smoothness::Linear).ok_or(PrintError::Empty)?;
    let made = Supports {
        body: Sparse::of_dense(&distance, BAND * cell)?,
        volume: inside as f64 * frame.cell_volume(),
        contact,
        slender: form.slender,
    };
    Ok((Some(made), left))
}

/// Pieces that stand neither on the plate nor on the part would fall.
fn drop_loose(field: &mut Dense<f32>, zone: &Zone, shape: &Shape, rules: &Rules) {
    let pieces = parts(field, |v| v > 0.0);
    let frame = *field.frame();
    let near = 1.5 * frame.cell;
    let mut stands = vec![false; pieces.sizes.len()];
    for (e, n) in pieces.of.iter().enumerate().filter(|(_, n)| **n > 0) {
        if !stands[*n as usize - 1] {
            let room = zone.room(frame.centre(frame.cube(e)));
            stands[*n as usize - 1] = room.is_some_and(|r| {
                let gap = if r.on_plate { 0.0 } else { rules.below };
                r.below < near + gap
            });
        }
    }
    let least = (shape.thick / frame.cell).powi(3);
    for (v, n) in field.values_mut().iter_mut().zip(&pieces.of) {
        if *n > 0 {
            let n = *n as usize - 1;
            if !stands[n] || (pieces.sizes[n] as f64) < least {
                *v = -(frame.cell as f32);
            }
        }
    }
}
