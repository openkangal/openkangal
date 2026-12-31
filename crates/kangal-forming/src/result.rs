// SPDX-License-Identifier: AGPL-3.0-or-later
//! What comes out of a forming study.

use crate::course::Course;
use crate::cut::Between;
use crate::sheet::{Cell, Sheet};
use crate::{Plan, Role};
use kangal_sheet::major_minor;

/// The sheet at one depth of the punch; every list has one value per node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub depth: f64,
    /// The middle of the sheet.
    pub points: Vec<[f64; 3]>,
    pub thickness: Vec<f64>,
    /// The larger and the smaller logarithmic strain in the middle.
    pub major: Vec<f64>,
    pub minor: Vec<f64>,
    /// The even plastic strain, the largest through the thickness.
    pub plastic: Vec<f64>,
    /// The even stress of von Mises, the largest through the thickness, MPa.
    pub stress: Vec<f64>,
}

/// The sheet out of the tools.
#[derive(Clone, Debug, PartialEq)]
pub struct Released {
    pub shape: Shape,
    /// What is left after trimming.
    pub triangles: Vec<[u32; 3]>,
    /// The longest way of a point, mm.
    pub most: f64,
    /// Did it come to rest?
    pub rested: bool,
}

/// One press as it went.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Done {
    /// mm.
    pub stroke: f64,
    /// The largest force of the punch, N.
    pub force: f64,
    /// The largest kinetic energy over the work of the punch, after the first
    /// fifth of the stroke.
    pub kinetic: f64,
    /// The beads pushed the blank holder away.
    pub lifted: bool,
    /// How far the sheet sprang back before it, mm, and whether it came to rest.
    pub sprung: Option<(f64, bool)>,
}

/// How the blank lay before the first press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sunk {
    /// The longest way of a point, mm.
    pub most: f64,
    /// Its weight would bend it for good somewhere, which was not followed.
    pub yields: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Formed {
    /// From the flat blank to the end of the last stroke. Depths go on from press
    /// to press.
    pub shapes: Vec<Shape>,
    /// `[depth, force of the punch in N]`, on the piece that was given.
    pub force: Vec<[f64; 2]>,
    /// The largest of all presses.
    pub kinetic: f64,
    pub released: Option<Released>,
    /// The triangles of all shapes. Cuts divide some of the blank; what they cut
    /// off is with them.
    pub triangles: Vec<[u32; 3]>,
    /// For each of them the number of the first shape it is not part of any more.
    pub gone_at: Vec<usize>,
    /// Where each point lay in the blank.
    pub flat: Vec<[f64; 2]>,
    pub stages: Vec<Done>,
    pub sunk: Option<Sunk>,
    /// At the end of the last stroke: the punch over the die, along its way.
    pub(crate) closed: f64,
    pub(crate) stands: Vec<(Role, f64)>,
}

impl Formed {
    /// At the full stroke, in the tools.
    pub fn last(&self) -> &Shape {
        &self.shapes[self.shapes.len() - 1]
    }

    /// `[depth, force]` where the punch pushes hardest.
    pub fn hardest(&self) -> [f64; 2] {
        let more = |a: [f64; 2], b: &[f64; 2]| if b[1] > a[1] { *b } else { a };
        self.force.iter().fold([0.0; 2], more)
    }
}

/// Points of the force over the depth of a press.
const SAMPLES: usize = 200;

/// What is written down while a sheet is formed.
pub(crate) struct Log {
    pub done: Formed,
    /// Shapes kept of each press.
    shapes: usize,
    /// The depth at which the press began, and how many shapes and points of the
    /// force there were.
    before: f64,
    first: [usize; 2],
    sum: f64,
    steps: usize,
    /// What was cut off stays as it is here.
    frozen: Option<Shape>,
    sprung: Option<(f64, bool)>,
}

impl Log {
    pub fn new(sheet: &Sheet, plan: &Plan, course: &Course) -> Log {
        Log {
            done: Formed {
                shapes: vec![Shape::of(sheet, 0.0)],
                force: vec![[0.0; 2]],
                ..Formed::default()
            },
            shapes: plan.shapes.div_ceil(course.stages.len().max(1)),
            before: 0.0,
            first: [1; 2],
            sum: 0.0,
            steps: 0,
            frozen: None,
            sprung: None,
        }
    }

    pub fn kept(&self) -> usize {
        self.done.shapes.len()
    }

    fn depth(&self) -> f64 {
        self.done.last().depth
    }

    /// The sheet as it is; what was cut off as it was.
    pub fn shape(&self, sheet: &Sheet) -> Shape {
        self.shape_at(sheet, self.depth())
    }

    fn shape_at(&self, sheet: &Sheet, depth: f64) -> Shape {
        let mut out = Shape::of(sheet, depth);
        if let Some(frozen) = &self.frozen {
            let used = sheet.used();
            for n in (0..used.len()).filter(|n| !used[*n]) {
                out.take(n, frozen);
            }
        }
        out
    }

    pub fn keep(&mut self, sheet: &Sheet) {
        let own = self.shape(sheet);
        self.done.shapes.push(own);
    }

    pub fn let_go(&mut self, sheet: &Sheet, before: &[glam::DVec3], rested: bool) {
        let ways = sheet.at.iter().zip(before).map(|(a, b)| a.distance(*b));
        self.sprung = Some((ways.fold(0.0, kangal_field::larger), rested));
    }

    pub fn start(&mut self, stroke: f64) {
        self.before = self.depth();
        self.first = [self.done.shapes.len(), self.done.force.len()];
        (self.sum, self.steps) = (0.0, 0);
        self.done.stages.push(Done {
            stroke,
            sprung: self.sprung.take(),
            ..Done::default()
        });
    }

    fn stage(&mut self) -> &mut Done {
        let last = self.done.stages.len() - 1;
        &mut self.done.stages[last]
    }

    /// The force of the punch in a step.
    pub fn pushes(&mut self, force: f64) {
        self.sum += force;
        self.steps += 1;
    }

    /// What of the force of the holder the beads leave.
    pub fn lifts(&mut self, left: f64) {
        if left < 0.0 {
            self.stage().lifted = true;
        }
    }

    pub fn moves(&mut self, share: f64) {
        let own = self.stage();
        own.kinetic = own.kinetic.max(share);
        self.done.kinetic = self.done.kinetic.max(share);
    }

    /// `depth` in this press, and the part of its stroke.
    pub fn on_the_way(&mut self, sheet: &Sheet, depth: f64, done: f64) {
        let [shapes, forces] = self.first;
        if done * SAMPLES as f64 >= (1 + self.done.force.len() - forces) as f64 {
            let force = self.sum / self.steps.max(1) as f64;
            self.done.force.push([self.before + depth, force]);
            let own = self.stage();
            own.force = own.force.max(force);
            (self.sum, self.steps) = (0.0, 0);
        }
        // The last one is taken after the last step.
        let taken = 1 + self.done.shapes.len() - shapes;
        if done < 1.0 && done * self.shapes as f64 >= taken as f64 {
            let own = self.shape_at(sheet, self.before + depth);
            self.done.shapes.push(own);
        }
    }

    pub fn end(&mut self, sheet: &Sheet, depth: f64, closed: f64, stands: Vec<(Role, f64)>) {
        let own = self.shape_at(sheet, self.before + depth);
        self.done.shapes.push(own);
        self.done.closed = closed;
        self.done.stands = stands;
    }

    /// The nodes of a cut into all shapes before it.
    pub fn refined(&mut self, made: &[Between]) {
        let frozen = self.frozen.iter_mut();
        for s in self.done.shapes.iter_mut().chain(frozen) {
            *s = s.refined(made);
        }
    }

    /// What is cut off now stays as it was in the last shape.
    pub fn freeze(&mut self) {
        self.frozen = Some(self.done.last().clone());
    }

    pub fn finish(mut self, sheet: &Sheet) -> Formed {
        let never = self.done.shapes.len() + 1;
        let gone = sheet.gone.iter().copied();
        let live = sheet.triangles().into_iter().map(|t| (t, never));
        (self.done.triangles, self.done.gone_at) = gone.chain(live).unzip();
        self.done.flat.clone_from(&sheet.flat);
        self.done
    }
}

/// Major and minor strain in the middle, largest plastic strain and stress.
fn values(sheet: &Sheet, cell: &Cell) -> [f64; 4] {
    let Some(now) = sheet.look(cell) else {
        return [0.0; 4];
    };
    let all: f64 = sheet.points.iter().map(|p| p[1]).sum();
    let mut middle = [0.0; 3];
    let mut stress = 0.0f64;
    for (layer, p) in now.layers.iter().zip(&sheet.points) {
        for (sum, v) in middle.iter_mut().zip(layer.strain) {
            *sum += v * p[1] / all;
        }
        let [x, y, s] = layer.stress;
        stress = stress.max((x * x - x * y + y * y + 3.0 * s * s).sqrt());
    }
    let [major, minor] = major_minor(middle);
    let plastic = cell
        .memory
        .iter()
        .map(|m| m.plastic)
        .fold(0.0, kangal_field::larger);
    [major, minor, plastic, stress]
}

impl Shape {
    /// The same with other nodes, each between two of its own.
    fn refined(&self, made: &[Between]) -> Shape {
        let of = |v: &[f64]| -> Vec<f64> {
            let own = |(a, b, t): &Between| {
                let [a, b] = [v[*a as usize], v[*b as usize]];
                a + t * (b - a)
            };
            made.iter().map(own).collect()
        };
        let place = |(a, b, t): &Between| {
            let [a, b] = [self.points[*a as usize], self.points[*b as usize]];
            std::array::from_fn(|k| a[k] + t * (b[k] - a[k]))
        };
        Shape {
            depth: self.depth,
            points: made.iter().map(place).collect(),
            thickness: of(&self.thickness),
            major: of(&self.major),
            minor: of(&self.minor),
            plastic: of(&self.plastic),
            stress: of(&self.stress),
        }
    }

    /// Takes the values of point `n` from `other`.
    pub(crate) fn take(&mut self, n: usize, other: &Shape) {
        self.points[n] = other.points[n];
        self.thickness[n] = other.thickness[n];
        self.major[n] = other.major[n];
        self.minor[n] = other.minor[n];
        self.plastic[n] = other.plastic[n];
        self.stress[n] = other.stress[n];
    }

    pub(crate) fn of(sheet: &Sheet, depth: f64) -> Shape {
        let mut sum = vec![[0.0; 5]; sheet.at.len()];
        for c in &sheet.cells {
            let v = values(sheet, c);
            for n in &c.patch.nodes[..3] {
                let own = &mut sum[*n as usize];
                for (s, v) in own.iter_mut().zip(v) {
                    *s += c.patch.area * v;
                }
                own[4] += c.patch.area;
            }
        }
        let mean = |k: usize| {
            let one = |s: &[f64; 5]| if s[4] > 0.0 { s[k] / s[4] } else { 0.0 };
            sum.iter().map(one).collect::<Vec<f64>>()
        };
        Shape {
            depth,
            points: sheet.at.iter().map(|p| p.to_array()).collect(),
            thickness: sheet.at_nodes(|c| sheet.thickness * c.thinned),
            major: mean(0),
            minor: mean(1),
            plastic: mean(2),
            stress: mean(3),
        }
    }
}
