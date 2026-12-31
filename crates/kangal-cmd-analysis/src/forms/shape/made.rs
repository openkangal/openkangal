// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a shape must respect whatever is wanted of it, as the engine takes it:
//! how thin and how thick it may be, its symmetry and copies, and how it is
//! made. Optimise Heat Path asks for the same.

use crate::analysis::Settings;
use crate::forms::on_voxels;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_implicit::BrepDistance;
use kangal_kernel::brep::Solid;
use kangal_topology::{Direction, Process, Repeat, Run, Shape, Tools};
use kangal_voxel::Frame;

/// Voxels across the thinnest member when its size is not given.
const ACROSS: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Copies {
    None,
    Along { axis: usize, count: usize },
    About { axis: usize, count: usize },
}

#[derive(Clone, Debug)]
pub(in crate::forms) struct Made {
    /// How deep material stays under loads and supports, mm.
    pub(in crate::forms) depth: f64,
    /// mm; 0: found from the size of the body.
    voxel: f64,
    member: f64,
    /// mm; 0: any.
    widest: f64,
    same: [bool; 3],
    copies: Copies,
    /// Each copy about an axis is alike on both sides.
    folded: bool,
    process: usize,
    /// From where it is milled, by its place in the choice.
    tools: usize,
    along: Direction,
    pub(in crate::forms) rounds: usize,
    /// In voxels.
    pub(in crate::forms) smooth: f64,
}

impl Made {
    pub(in crate::forms) fn read(s: &Settings) -> Made {
        let along = s.count("along");
        let (axis, count) = (s.count("copies_axis"), s.count("copies_count"));
        Made {
            depth: s.get("depth"),
            voxel: s.get("voxel"),
            member: s.get("member"),
            widest: s.get("widest"),
            same: ["same_x", "same_y", "same_z"].map(|id| s.is_on(id)),
            copies: match s.count("copies") {
                1 => Copies::Along { axis, count },
                2 => Copies::About { axis, count },
                _ => Copies::None,
            },
            folded: s.is_on("folded"),
            process: s.count("process"),
            tools: s.count("tools"),
            along: Direction {
                axis: along / 2,
                up: along % 2 == 0,
            },
            rounds: s.count("rounds"),
            smooth: s.get("smooth"),
        }
    }

    /// The box the grid stands in and the copies and planes of symmetry are
    /// measured from.
    pub(in crate::forms) fn bounds(&self, body: &Solid, distance: &BrepDistance) -> (DVec3, DVec3) {
        let room = distance.solid_distance().bounds();
        match self.copies {
            // A little larger than the body, which does no harm without copies.
            Copies::None => room,
            // The larger box gave each copy more than its part of the body: the
            // copies were refused, or did not end where the body does.
            _ => crate::body::extents(body).unwrap_or(room),
        }
    }

    /// The side of a voxel for a body in the box `bounds`, mm. Copies along an
    /// axis get a whole number of voxels each.
    pub(in crate::forms) fn cell(&self, bounds: (DVec3, DVec3)) -> Result<f64, AnalysisError> {
        let cell = on_voxels::cell(self.voxel, bounds, f64::INFINITY)?;
        let Copies::Along { axis, count } = self.copies else {
            return Ok(cell);
        };
        let one = (bounds.1 - bounds.0)[axis] / count as f64;
        // As the grid counts them: a little over a whole number is rounding.
        let voxels = (one / cell - 1e-6).ceil().max(1.0);
        on_voxels::cell(one / voxels, bounds, f64::INFINITY)
    }

    pub(in crate::forms) fn shape(&self, frame: &Frame, bounds: (DVec3, DVec3)) -> Shape {
        let middle = 0.5 * (bounds.0 + bounds.1);
        let member = match self.member > 0.0 {
            true => self.member,
            false => ACROSS * frame.cell,
        };
        let mirrors = (0..3).filter(|a| self.same[*a]).map(|a| (a, middle[a]));
        let repeats = match self.copies {
            Copies::None => Vec::new(),
            Copies::Along { axis, count } => vec![Repeat::Along { axis, count }],
            Copies::About { axis, count } => vec![Repeat::About {
                axis,
                through: middle.to_array(),
                count,
                folded: self.folded,
            }],
        };
        let axis = self.along.axis;
        Shape {
            mirrors: mirrors.collect(),
            repeats,
            widest: (self.widest > 0.0).then_some(self.widest),
            process: match self.process {
                1 => Process::Printed(self.along),
                2 => Process::Drawn {
                    pull: self.along,
                    parting: None,
                },
                3 => Process::Drawn {
                    pull: self.along,
                    parting: Some(middle[axis]),
                },
                4 => Process::Extruded { axis },
                5 => Process::Cut(match self.tools {
                    1 => Tools::About { axis, count: 4 },
                    2 => Tools::About { axis, count: 8 },
                    3 => Tools::Sides,
                    _ => Tools::Ends { axis },
                }),
                _ => Process::Any,
            },
            ..Shape::new(member)
        }
    }

    pub(in crate::forms) fn run(&self, usual: Run) -> Run {
        Run {
            rounds: self.rounds,
            ..usual
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, SHAPE};
    use kangal_generate::Space;
    use kangal_kernel::geom::Frame as Place;
    use kangal_kernel::primitive::make_box;
    use kangal_topology::Cell;
    use std::sync::Arc;

    fn made(set: &[(&str, f64)]) -> Made {
        let usual = Filled::usual(&SHAPE);
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        Made::read(&all.settings)
    }

    const BOX: (DVec3, DVec3) = (DVec3::ZERO, DVec3::new(100.0, 40.0, 10.0));

    #[test]
    fn the_settings_become_a_shape() {
        let frame = Frame::around(BOX.0, BOX.1, 2.0, 0).unwrap();
        let cast = made(&[("process", 3.0), ("along", 3.0), ("same_x", 1.0)]);
        let shape = cast.shape(&frame, BOX);
        assert_eq!(shape.member, 6.0);
        assert_eq!(shape.mirrors, [(0, 50.0)]);
        assert_eq!((shape.widest, shape.repeats.len()), (None, 0));
        let pull = Direction { axis: 1, up: false };
        let parting = Some(20.0);
        assert_eq!(shape.process, Process::Drawn { pull, parting });
        let milled = made(&[
            ("process", 5.0),
            ("tools", 1.0),
            ("copies", 2.0),
            ("copies_axis", 2.0),
            ("widest", 12.0),
        ]);
        let shape = milled.shape(&frame, BOX);
        let tools = Tools::About { axis: 2, count: 4 };
        assert_eq!(shape.process, Process::Cut(tools));
        assert_eq!(shape.widest, Some(12.0));
        let about = Repeat::About {
            axis: 2,
            through: [50.0, 20.0, 5.0],
            count: 4,
            folded: false,
        };
        assert_eq!(shape.repeats, [about]);
    }

    /// Three copies of 100 mm with voxels of 3 mm: each gets 12 of 2.78 mm.
    #[test]
    fn copies_have_whole_voxels() {
        let three = made(&[("voxel", 3.0), ("copies", 1.0), ("copies_count", 3.0)]);
        let cell = three.cell(BOX).unwrap();
        assert!((cell - 100.0 / 36.0).abs() < 1e-12, "{cell}");
        let frame = Frame::around(BOX.0, BOX.1, cell, 0).unwrap();
        assert_eq!(frame.dims[0], 36);
    }

    /// A bar of 60 x 20 x 10 mm in three pieces: each is 20 mm long, 10 voxels
    /// of 2 mm, and the bar fills the grid to its ends. Without copies the grid
    /// is the one about the box of the distance.
    #[test]
    fn copies_are_measured_on_the_body_itself() {
        let bar = make_box(&Place::WORLD, 60.0, 20.0, 10.0).unwrap();
        let distance = Arc::new(BrepDistance::new("in0", &bar).unwrap());
        let going = || false;
        let three = made(&[("voxel", 2.0), ("copies", 1.0), ("copies_count", 3.0)]);
        let bounds = three.bounds(&bar, &distance);
        let cell = three.cell(bounds).unwrap();
        assert!((cell - 2.0).abs() < 1e-9, "{cell}");
        let space = Space::within(distance.clone(), bounds, cell, 0, &going).unwrap();
        assert_eq!(space.model.frame.dims, [30, 10, 5]);
        assert!(space.cells.iter().all(|c| *c == Cell::Free));

        let alone = made(&[("voxel", 2.0)]);
        let bounds = alone.bounds(&bar, &distance);
        assert_eq!(bounds, distance.solid_distance().bounds());
        let grid = |s: Space| (s.model.frame, s.cells);
        let own = Space::within(distance.clone(), bounds, 2.0, 0, &going).unwrap();
        let before = Space::new(distance, 2.0, &going).unwrap();
        assert!(grid(own) == grid(before));
    }
}
