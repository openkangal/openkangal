// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies as one cell of a pattern that repeats along X and Y without end, and
//! a plane wave from above: what is sent back, let through and taken.

use super::mesh::{in_a_wave, whole, Fine, WaveSpace};
use super::picture::{Drawing, WavePicture, WaveSkin};
use super::{wave_error, WaveCase};
use crate::{bounds, AnalysisError, Stage, Watch};
use kangal_volmesh::space::Room;
use kangal_waves::cell::{stuff, Cell, Comes, Field, Order, Passed, Pattern, Seen, Stuff};
use kangal_waves::{c64, wave_number, Medium, Wall, WallKind, WaveMesh, WaveOptions, LIGHT};

/// The least way from the bodies to an end, in the longest wave.
const LEAST_WAY: f64 = 0.1;
/// Elements over the longer side of the cell at least.
const OVER_CELL: f64 = 4.0;
/// Two sizes that differ by less than this part are one.
const SAME: f64 = 1e-6;

/// What is on the far side of the bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behind {
    Empty,
    /// What stands lowest goes on without end.
    GoesOn,
    /// A plane of the metal around everything, at the lowest place.
    Metal,
}

/// What changes from point to point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Over {
    /// Hz; `tilt` rad from Z.
    Frequency { from: f64, to: f64, tilt: f64 },
    /// rad from Z; `at` Hz.
    Tilt { from: f64, to: f64, at: f64 },
}

/// What is wanted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatternAsked {
    pub over: Over,
    pub points: usize,
    /// The way of the wave along the pattern, rad from X.
    pub turn: f64,
    pub field: Field,
    /// W/mm² across the way of the wave.
    pub density: f64,
    /// Of the cell along X and Y, mm; 0: as the bodies.
    pub sides: [f64; 2],
    /// Each row lies so far along X from the one before, mm.
    pub shift: f64,
    pub behind: Behind,
    /// rad.
    pub phase: f64,
    /// Also the values of an even material that does the same.
    pub stuff: bool,
}

/// One wave that leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaves {
    pub order: Order,
    /// Of the power that comes.
    pub share: f64,
    /// Over the field that comes, both along the pattern and at the top and
    /// the bottom of the bodies.
    pub strength: c64,
}

/// The answer at one point.
#[derive(Clone, Debug)]
pub struct PassedPoint {
    /// Hz.
    pub frequency: f64,
    /// rad from Z.
    pub tilt: f64,
    /// Those that carry power, first those sent back.
    pub leaves: Vec<Leaves>,
    /// Parts of the power that comes.
    pub back: f64,
    pub through: f64,
    /// What the field loses in the bodies: with the two above it is 1.
    pub taken: f64,
    pub stuff: Option<Stuff>,
    pub picture: WavePicture,
}

#[derive(Clone, Debug, Default)]
pub struct PatternResult {
    pub skin: WaveSkin,
    pub points: Vec<PassedPoint>,
    /// mm.
    pub sides: [f64; 2],
    pub thick: f64,
    pub elements: usize,
    pub unknowns: usize,
    pub notes: Vec<String>,
}

impl PatternAsked {
    fn check(&self, case: &WaveCase) -> Result<(), AnalysisError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let tilt = |v: f64| (0.0..std::f64::consts::FRAC_PI_2).contains(&v);
        let fits = match self.over {
            Over::Frequency { from, to, tilt: t } => {
                good(from) && good(to) && from <= to && tilt(t)
            }
            Over::Tilt { from, to, at } => good(at) && tilt(from) && tilt(to) && from <= to,
        };
        if !fits || self.points == 0 {
            return Err(AnalysisError::BadInput(
                "the range of frequencies or angles",
            ));
        }
        if !good(self.density) {
            return Err(AnalysisError::BadInput("the power of the wave"));
        }
        if !case.ports.is_empty() || case.around != Medium::EMPTY {
            let why = "a wave comes to a pattern through empty space, and there can be no ports";
            return Err(AnalysisError::Condition(why.into()));
        }
        let straight = matches!(self.over, Over::Frequency { tilt, .. } if tilt == 0.0);
        if self.stuff && !(straight && self.behind == Behind::Empty) {
            let why = "the values of an even material are found from a wave straight from above, \
                       over the frequency, with empty space behind";
            return Err(AnalysisError::Condition(why.into()));
        }
        Ok(())
    }

    /// Frequency and angle of each point.
    fn all(&self) -> Vec<[f64; 2]> {
        let (from, to) = match self.over {
            Over::Frequency { from, to, .. } | Over::Tilt { from, to, .. } => (from, to),
        };
        let count = if from == to { 1 } else { self.points };
        let step = (to - from) / (count.max(2) - 1) as f64;
        let at = |i: usize| {
            let v = from + step * i as f64;
            match self.over {
                Over::Frequency { tilt, .. } => [v, tilt],
                Over::Tilt { at, .. } => [at, v],
            }
        };
        (0..count).map(at).collect()
    }

    /// The lowest and the highest frequency.
    fn range(&self) -> [f64; 2] {
        match self.over {
            Over::Frequency { from, to, .. } if self.points > 1 => [from, to],
            Over::Frequency { from, .. } => [from; 2],
            Over::Tilt { at, .. } => [at; 2],
        }
    }
}

/// The cell around the bodies of `case`, which stand in its middle, for waves
/// of `long` mm at most.
fn laid(case: &WaveCase, asked: &PatternAsked, long: f64) -> Result<Cell, AnalysisError> {
    let [low, high] = whole(case)?;
    let size = high - low;
    let mut sides = asked.sides;
    for (k, side) in sides.iter_mut().enumerate() {
        if *side <= 0.0 {
            *side = size[k];
        } else if *side < size[k] * (1.0 - SAME) {
            let why = format!(
                "the cell is {:.4} mm along {}, and the bodies in it {:.4} mm: they would reach \
                 into the next one",
                side,
                ["X", "Y"][k],
                size[k]
            );
            return Err(AnalysisError::Condition(why));
        } else if *side < size[k] * (1.0 + SAME) {
            // The same but for rounding.
            *side = size[k];
        }
    }
    let way = (0.5 * sides[0].max(sides[1])).max(LEAST_WAY * long);
    let middle = 0.5 * (low + high);
    // Where the lowest body goes on, waves die out from its top on.
    let lowest = (case.bodies.iter()).filter_map(|b| {
        let own = bounds(b.solid);
        (own[0].z < low.z + SAME * size.z).then_some(own[1].z - own[0].z)
    });
    let (bottom, below) = match asked.behind {
        Behind::Empty => (low.z - way, way),
        Behind::GoesOn => (low.z, lowest.fold(way, f64::min)),
        Behind::Metal => (low.z, way),
    };
    Ok(Cell {
        low: [0, 1].map(|k| middle[k] - 0.5 * sides[k]),
        sides,
        shift: asked.shift.rem_euclid(sides[0]),
        ends: [bottom, high.z + way],
        open: [asked.behind != Behind::Metal, true],
        clear: [below, way],
    })
}

fn room(cell: &Cell) -> Room {
    let [x, y] = cell.low;
    let far = [x + cell.sides[0], y + cell.sides[1], cell.ends[1]];
    let (low, high) = (glam::DVec3::new(x, y, cell.ends[0]), glam::DVec3::from(far));
    Room {
        centre: 0.5 * (low + high),
        radius: 0.5 * (high - low).length(),
        walls: [
            Some(low.x),
            Some(high.x),
            Some(low.y),
            Some(high.y),
            Some(low.z),
            Some(high.z),
        ],
    }
}

/// The faces of elements that lie in the lowest plane.
fn floor(mesh: &WaveMesh, at: f64, little: f64) -> Vec<[u32; 3]> {
    let on = |v: u32| (mesh.nodes[v as usize][2] - at).abs() < little;
    let faces = mesh.tets.iter().flat_map(|t| {
        let own = kangal_field::TET_FACES.iter();
        own.map(move |f| f.map(|i| t[i]))
    });
    faces.filter(|f| f.iter().all(|v| on(*v))).collect()
}

/// What `passed` says of the wave `from`.
fn leaves(passed: &Passed, from: usize, clear: [f64; 2]) -> Vec<Leaves> {
    let all = passed.orders.iter().enumerate();
    let mut out: Vec<Leaves> = all
        // In a material with a loss all waves fade, and still take power.
        .filter(|(_, o)| o.goes() || o.admittance.re > 1e-9 * o.admittance.norm())
        .map(|(to, order)| Leaves {
            order: *order,
            share: passed.share(to, from),
            strength: passed.at_faces(to, from, clear),
        })
        .collect();
    out.sort_by_key(|l| {
        (
            1 - l.order.end,
            l.order.number,
            l.order.field == Field::Within,
        )
    });
    out
}

/// What a pattern of `case` does to a plane wave from above.
pub fn compute_wave_pattern(
    case: &WaveCase,
    asked: &PatternAsked,
    watch: &mut Watch,
) -> Result<PatternResult, AnalysisError> {
    asked.check(case)?;
    let [lowest, highest] = asked.range();
    let [short, long] = [LIGHT / highest, LIGHT / lowest];
    let cell = laid(case, asked, long)?;
    let [low, high] = whole(case)?;
    if !(watch.stage)(Stage::Mesh) {
        return Err(AnalysisError::Stopped);
    }
    // Small enough for the wave, and for what changes over the cell.
    let over_cell = cell.sides[0].max(cell.sides[1]) / OVER_CELL;
    let element = over_cell.min(cell.clear[1]);
    let fine = Fine {
        length: Some(short.min(element * in_a_wave(case.second_order))),
        ..Fine::default()
    };
    let space = WaveSpace::open(case, &room(&cell), fine, watch)?;
    let mut model = space.model(case);
    model.rest = WallKind::Mirror;
    if asked.behind == Behind::Metal {
        let little = SAME * (cell.ends[1] - cell.ends[0]);
        let plane = Wall {
            faces: floor(&space.mesh, cell.ends[0], little),
            kind: WallKind::Metal(case.outside),
        };
        // What is said of single faces goes before it.
        model.walls.insert(0, plane);
    }
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let stopped = watch.stopped;
    let options = WaveOptions {
        second_order: case.second_order,
        stopped: &stopped,
        ..WaveOptions::default()
    };
    let pattern = Pattern::new(&model, cell, options).map_err(wave_error)?;
    let drawing = Drawing::new(&space, case);
    // From the ends to the bodies.
    let clear = [low.z - cell.ends[0], cell.ends[1] - high.z];
    let mut points = Vec::new();
    let mut seen = Vec::new();
    for [frequency, tilt] in asked.all() {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        let k = wave_number(frequency);
        let comes = Comes {
            end: 1,
            tilt,
            turn: asked.turn,
        };
        let passed = pattern.at(k, &comes).map_err(wave_error)?;
        let main = |end| passed.main(end, asked.field);
        let from = main(1).ok_or(AnalysisError::BadInput("the wave that comes"))?;
        let power = asked.density * cell.sides[0] * cell.sides[1] * tilt.cos();
        let strength = c64::new(passed.strength(from, power), 0.0);
        let x = pattern.field(&passed, &[(from, strength)]);
        let losses = pattern.waves().losses(&x, k);
        let leaves = leaves(&passed, from, clear);
        let of = |end: usize| -> f64 {
            let own = leaves.iter().filter(|l| l.order.end == end);
            own.map(|l| l.share).sum()
        };
        if let Some(to) = main(0).filter(|_| asked.stuff) {
            seen.push(Seen {
                wave_number: k,
                back: passed.at_faces(from, from, clear),
                through: passed.at_faces(to, from, clear),
            });
        }
        points.push(PassedPoint {
            frequency,
            tilt,
            back: of(1),
            through: of(0),
            leaves,
            taken: losses.total() / power,
            stuff: None,
            picture: drawing.picture(pattern.waves(), &x, k, asked.phase, &losses),
        });
    }
    let thick = high.z - low.z;
    for (p, s) in points.iter_mut().zip(stuff(&seen, thick)) {
        p.stuff = s;
    }
    let mut notes = space.notes.clone();
    notes.extend(space.note_if_coarse(case, wave_number(highest)));
    Ok(PatternResult {
        elements: pattern.waves().elements(),
        unknowns: pattern.unknowns(),
        skin: drawing.skin(),
        points,
        sides: cell.sides,
        thick,
        notes,
    })
}
