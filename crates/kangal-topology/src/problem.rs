// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is to be optimised.

use crate::drive::Drive;
use crate::elastic::{ElasticError, Force, Matrix6, Model};
use std::fmt;

/// What a voxel may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Material or none, as the optimisation decides.
    Free,
    /// Always material: around bolts, under faces that mate.
    Kept,
    /// Never material: clearances, holes, outside the design space.
    Empty,
}

/// One load case.
#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    pub force: Force,
    /// How much it counts against the others.
    pub weight: f64,
    /// What the material itself adds, in proportion to its density.
    pub own: Vec<Drive>,
}

impl Load {
    pub fn new(force: Force) -> Load {
        Load {
            force,
            weight: 1.0,
            own: Vec::new(),
        }
    }
}

/// How several load cases become one number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Over {
    /// Their weighted sum: good on the whole.
    #[default]
    All,
    /// The worst one, weighted: none is left weak.
    Worst,
}

/// What the result must not exceed.
#[derive(Clone, Debug, PartialEq)]
pub enum Limit {
    /// The compliance of a load case (force times displacement), N mm.
    Compliance { load: usize, at_most: f64 },
    /// The mean displacement of some nodes along a direction in a load
    /// case, mm, either way.
    Displacement {
        load: usize,
        /// Forces that add up to 1 on the nodes, along the direction.
        reading: Force,
        at_most: f64,
    },
    /// The stress of von Mises in a load case, MPa.
    Stress { load: usize, at_most: f64 },
}

impl Limit {
    pub fn load(&self) -> usize {
        match self {
            Limit::Compliance { load, .. }
            | Limit::Displacement { load, .. }
            | Limit::Stress { load, .. } => *load,
        }
    }

    pub fn at_most(&self) -> f64 {
        match self {
            Limit::Compliance { at_most, .. }
            | Limit::Displacement { at_most, .. }
            | Limit::Stress { at_most, .. } => *at_most,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    /// As stiff as can be with this part of the space filled (free and kept
    /// voxels together are the space). When the material loads itself, or its
    /// walls must not be thick, the volume is the most: less can be better.
    Stiffest { volume: f64, over: Over },
    /// As light as can be within the limits.
    Lightest { limits: Vec<Limit> },
    /// With natural frequencies as high as can be, with at most this part of
    /// the space filled. It has no load cases.
    Highest {
        volume: f64,
        /// The mass of full material, t/mm³.
        per_volume: f64,
        /// Masses the part carries at nodes, t. Without them and without
        /// kept voxels it would vanish.
        carried: Vec<(usize, f64)>,
    },
}

impl Goal {
    /// The part of the space that may be filled.
    pub fn volume(&self) -> Option<f64> {
        match self {
            Goal::Stiffest { volume, .. } | Goal::Highest { volume, .. } => Some(*volume),
            Goal::Lightest { .. } => None,
        }
    }
}

/// A direction along an axis of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Direction {
    /// 0, 1, 2: x, y, z.
    pub axis: usize,
    /// Towards larger values.
    pub up: bool,
}

/// From where tools reach the part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tools {
    /// Both ends of an axis.
    Ends { axis: usize },
    /// So many directions evenly about an axis: a part that is turned in its
    /// clamp.
    About { axis: usize, count: usize },
    /// All six sides.
    Sides,
}

/// How the part is made.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Process {
    #[default]
    Any,
    /// Printed in layers that grow along the direction, without supports:
    /// nothing hangs over by more than 45 degrees. The first layer of the
    /// space lies on the plate.
    Printed(Direction),
    /// Cast or moulded: the tool leaves along the direction and finds no
    /// undercut. With `parting`, a place along the axis in mm, a second
    /// tool leaves the other way from there.
    Drawn {
        pull: Direction,
        parting: Option<f64>,
    },
    /// The same section all along an axis.
    Extruded { axis: usize },
    /// Cut from the full space by tools that go straight in: every empty place
    /// is open to at least one of them.
    Cut(Tools),
}

/// Copies within a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Repeat {
    /// So many times one after the other along an axis. The grid must
    /// have so many times a whole number of voxels along it: it stands close
    /// about the body, whose own voxels may end earlier where it runs to a point.
    Along { axis: usize, count: usize },
    /// So many times about a line along an axis through a point; `folded`:
    /// each copy is a mirror image in itself. Copies are equal but for what
    /// the voxels round off.
    About {
        axis: usize,
        through: [f64; 3],
        count: usize,
        folded: bool,
    },
}

/// What the shape must respect.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// The least thickness of a member and of a gap, mm.
    pub member: f64,
    /// Clear edges between material and none. Without it members fade out
    /// over the filter's width; quicker, for a first look.
    pub crisp: bool,
    /// Planes of symmetry: the axis across and the place along it, mm.
    pub mirrors: Vec<(usize, f64)>,
    pub repeats: Vec<Repeat>,
    pub process: Process,
    /// The greatest thickness of a member, mm: no larger ball fits into it.
    pub widest: Option<f64>,
}

impl Shape {
    pub fn new(member: f64) -> Shape {
        Shape {
            member,
            crisp: true,
            mirrors: Vec::new(),
            repeats: Vec::new(),
            process: Process::Any,
            widest: None,
        }
    }
}

/// How the optimisation is run; the defaults suit nearly every part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    /// The most rounds, each a solution of all load cases.
    pub rounds: usize,
    /// How much half density is punished: its stiffness is `density^penalty`.
    pub penalty: f64,
    /// The stiffness of an empty voxel, as a part of the material's.
    pub soft: f64,
    /// Settled when no density changes by more in a round.
    pub change: f64,
    /// The unbalanced load a solution in between may leave.
    pub residual: f64,
}

impl Default for Run {
    fn default() -> Run {
        Run {
            rounds: 120,
            penalty: 3.0,
            soft: 1e-6,
            change: 0.01,
            residual: 1e-4,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub model: Model,
    pub material: Matrix6,
    /// One for each voxel.
    pub cells: Vec<Cell>,
    pub loads: Vec<Load>,
    pub goal: Goal,
    pub shape: Shape,
    pub run: Run,
}

/// Vibrations keep dozens of numbers for every node.
const MOST_SWINGING: usize = 600_000;

/// Why nothing can be optimised.
#[derive(Clone, Debug, PartialEq)]
pub enum TopologyError {
    /// A number out of range; which.
    Value(&'static str),
    /// Not one entry for each voxel.
    Cells,
    /// No voxel is free.
    NoFree,
    NoLoad,
    /// The kept voxels alone are more than the volume asked for; their part
    /// of the space.
    KeptTooMuch(f64),
    /// The copies do not fit the voxels, or what else the shape respects.
    Repeats,
    /// The greatest thickness must be at least this, mm.
    Widest(f64),
    /// Only its own mass loads the part and nothing must stay.
    NothingCarried,
    /// More voxels than vibrations are computed for.
    TooLarge(usize),
    /// The limit with this number is not met by the full space either; the
    /// best it reaches.
    OutOfReach {
        limit: usize,
        best: f64,
    },
    Elastic(ElasticError),
}

impl fmt::Display for TopologyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TopologyError::Value(what) => write!(f, "{what} is out of range"),
            TopologyError::Cells => write!(f, "the design space does not fit its grid"),
            TopologyError::NoFree => write!(f, "nothing in the design space is free to change"),
            TopologyError::NoLoad => write!(f, "there is no load"),
            TopologyError::KeptTooMuch(part) => write!(
                f,
                "the regions to keep already fill {:.0} % of the space; ask for more volume",
                100.0 * part
            ),
            TopologyError::Repeats => write!(
                f,
                "the copies do not fit: along an axis each needs a whole number of voxels and \
                 nothing may be built, drawn or cut along it; about an axis the planes of \
                 symmetry and the way it is made must go along with them"
            ),
            TopologyError::Widest(least) => write!(
                f,
                "the greatest thickness must be at least {least:.3} mm: twice the thinnest member \
                 and five voxels"
            ),
            TopologyError::NothingCarried => write!(
                f,
                "the part has nothing to carry but itself, so none at all would be best: load it, \
                 or say what must stay"
            ),
            TopologyError::TooLarge(most) => write!(
                f,
                "natural frequencies are found for at most {most} voxels: use larger ones"
            ),
            TopologyError::OutOfReach { limit, best } => write!(
                f,
                "limit {} cannot be met: the full space reaches {best:.4e}",
                limit + 1
            ),
            TopologyError::Elastic(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for TopologyError {}

impl From<ElasticError> for TopologyError {
    fn from(e: ElasticError) -> TopologyError {
        TopologyError::Elastic(e)
    }
}

impl Problem {
    pub(crate) fn check(&self) -> Result<(), TopologyError> {
        let frame = &self.model.frame;
        if self.cells.len() != frame.len() {
            return Err(TopologyError::Cells);
        }
        if !self.cells.contains(&Cell::Free) {
            return Err(TopologyError::NoFree);
        }
        let swings = matches!(self.goal, Goal::Highest { .. });
        if self.loads.is_empty() != swings {
            return Err(TopologyError::NoLoad);
        }
        let good = |v: f64| v.is_finite() && v > 0.0;
        let run = &self.run;
        let checks = [
            (
                self.loads.iter().all(|l| good(l.weight)),
                "the weight of a load",
            ),
            (
                self.loads.iter().all(|l| l.own.iter().all(Drive::is_sound)),
                "what the mass of the material does",
            ),
            (good(self.shape.member), "the member size"),
            (
                self.shape
                    .mirrors
                    .iter()
                    .all(|m| m.0 < 3 && m.1.is_finite()),
                "a plane of symmetry",
            ),
            (self.process_is_sound(), "the direction of the process"),
            (run.rounds > 0, "the number of rounds"),
            ((1.0..=10.0).contains(&run.penalty), "the penalty"),
            (
                (1e-12..=0.1).contains(&run.soft),
                "the stiffness of empty voxels",
            ),
            (good(run.change), "the accepted change"),
            (
                good(run.residual) && run.residual < 0.1,
                "the accepted residual",
            ),
        ];
        if let Some((_, what)) = checks.iter().find(|(sound, _)| !sound) {
            return Err(TopologyError::Value(what));
        }
        self.check_repeats()?;
        self.check_widest()?;
        self.check_goal()
    }

    /// Copies must be there after all that comes behind them.
    fn check_repeats(&self) -> Result<(), TopologyError> {
        let process = self.shape.process;
        for r in &self.shape.repeats {
            let fits = match *r {
                Repeat::Along { axis, count } => {
                    // A layer that rests on others is not alike in all copies.
                    let built = match process {
                        Process::Printed(d) | Process::Drawn { pull: d, .. } => d.axis == axis,
                        Process::Cut(_) => true,
                        _ => false,
                    };
                    if axis > 2 || !(2..=1000).contains(&count) {
                        return Err(TopologyError::Value("the copies along an axis"));
                    }
                    !built && self.model.frame.dims[axis] % count == 0
                }
                Repeat::About {
                    axis,
                    through,
                    count,
                    ..
                } => {
                    let along = match process {
                        Process::Any => true,
                        Process::Printed(d) | Process::Drawn { pull: d, .. } => d.axis == axis,
                        Process::Extruded { axis: a } | Process::Cut(Tools::Ends { axis: a }) => {
                            a == axis
                        }
                        Process::Cut(Tools::About { axis: a, count: n }) => {
                            a == axis && n % count == 0
                        }
                        Process::Cut(Tools::Sides) => count == 2 || count == 4,
                    };
                    let across = self.shape.mirrors.iter().all(|m| m.0 == axis);
                    if axis > 2
                        || !(2..=360).contains(&count)
                        || !through.iter().all(|v| v.is_finite())
                    {
                        return Err(TopologyError::Value("the copies about an axis"));
                    }
                    along && across && self.shape.repeats.len() == 1
                }
            };
            if !fits {
                return Err(TopologyError::Repeats);
            }
        }
        Ok(())
    }

    fn check_widest(&self) -> Result<(), TopologyError> {
        let Some(most) = self.shape.widest else {
            return Ok(());
        };
        // The ring that looks for thick places must be some voxels wide.
        let least = (2.0 * self.shape.member).max(5.0 * self.model.frame.cell);
        if most.is_finite() && most >= least {
            Ok(())
        } else {
            Err(TopologyError::Widest(least))
        }
    }

    fn process_is_sound(&self) -> bool {
        match self.shape.process {
            Process::Any => true,
            Process::Printed(d) => d.axis < 3,
            Process::Drawn { pull, parting } => pull.axis < 3 && parting.is_none_or(f64::is_finite),
            Process::Extruded { axis } | Process::Cut(Tools::Ends { axis }) => axis < 3,
            Process::Cut(Tools::About { axis, count }) => axis < 3 && (1..=36).contains(&count),
            Process::Cut(Tools::Sides) => true,
        }
    }

    fn check_goal(&self) -> Result<(), TopologyError> {
        let has_kept = self.cells.contains(&Cell::Kept);
        if self.loads.iter().any(|l| l.force.on.is_empty()) && !has_kept {
            return Err(TopologyError::NothingCarried);
        }
        match &self.goal {
            Goal::Highest {
                per_volume,
                carried,
                ..
            } => {
                let nodes = self.model.node_count();
                let sound = |(n, m): &(usize, f64)| *n < nodes && m.is_finite() && *m >= 0.0;
                if !(per_volume.is_finite() && *per_volume > 0.0 && carried.iter().all(sound)) {
                    return Err(TopologyError::Value("a mass"));
                }
                if self.cells.len() > MOST_SWINGING {
                    return Err(TopologyError::TooLarge(MOST_SWINGING));
                }
                if !has_kept && !carried.iter().any(|(_, m)| *m > 0.0) {
                    return Err(TopologyError::NothingCarried);
                }
            }
            Goal::Stiffest { .. } | Goal::Lightest { .. } => {}
        }
        match &self.goal {
            Goal::Stiffest { volume, .. } | Goal::Highest { volume, .. } => {
                if !(*volume > 0.0 && *volume < 1.0) {
                    return Err(TopologyError::Value("the volume"));
                }
                let count = |c: Cell| self.cells.iter().filter(|x| **x == c).count() as f64;
                let part = count(Cell::Kept) / (count(Cell::Kept) + count(Cell::Free));
                if part >= *volume {
                    return Err(TopologyError::KeptTooMuch(part));
                }
            }
            Goal::Lightest { limits } => {
                let sound = |l: &Limit| {
                    l.at_most().is_finite() && l.at_most() > 0.0 && l.load() < self.loads.len()
                };
                if limits.is_empty() || !limits.iter().all(sound) {
                    return Err(TopologyError::Value("a limit"));
                }
            }
        }
        Ok(())
    }
}
