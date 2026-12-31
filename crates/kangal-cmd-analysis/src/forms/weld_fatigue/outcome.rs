// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the lives along the toes mean: the verdict with the weakest place,
//! the numbers, the table of the welds and the picture beside them.

use super::place::Welded;
use super::{warm, Reading};
use crate::analysis::weld_fatigue::{WELD_LIFE, WELD_RANGE, WELD_USED};
use crate::analysis::{
    FieldValues, FormCell, FormValues, Settings, Values, Weight, LONGEST, WELD_FATIGUE,
};
use crate::analysis_fields::{Fields, Step};
use crate::engines::{Computed, Fed, Job, Outcome, Parts};
use glam::DVec3;
use kangal_analysis::fatigue::weld::{Judged, Toe};
use std::collections::BTreeSet;

/// A place of a toe with its structural stress under each case.
pub(super) struct Node {
    pub(super) toe: Toe,
    pub(super) judged: Judged,
    pub(super) stress: Vec<[f64; 6]>,
    /// Where it is; `None`: its forces were typed.
    pub(super) at: Option<DVec3>,
}

/// A toe from end to end.
pub(super) struct Line {
    name: String,
    /// mm.
    length: f64,
    pub(super) nodes: Vec<Node>,
    /// The root of a seam, not a toe.
    root: bool,
}

/// The place where a weld cracks first.
pub(super) struct Judging {
    line: usize,
    judged: Judged,
    at: Option<DVec3>,
    /// The least of all places, and the line it stands in.
    pub(super) reserve: (f64, usize),
}

impl Judging {
    pub(super) fn of(line: usize, node: &Node) -> Judging {
        Judging {
            line,
            judged: node.judged,
            at: node.at,
            reserve: (f64::INFINITY, line),
        }
    }

    pub(super) fn used(&self) -> f64 {
        self.judged.used()
    }
}

pub(super) struct Found<'a> {
    job: &'a Job<'a>,
    fed: &'a Fed<'a>,
    study: &'a Settings,
    pub(super) lines: Vec<Line>,
    /// How the classes were said.
    pub(super) classes: BTreeSet<&'static str>,
    /// A plate over 25 mm is in it.
    pub(super) weaker: bool,
    /// Shear along a toe is judged by the class proposed for it.
    pub(super) shear_as_proposed: bool,
    /// Nodes of toes where the plate is too short to read beside them.
    pub(super) beside_the_plate: usize,
    coarse: Vec<String>,
    /// Seams whose bending their mesh gives only roughly.
    pub(super) rough: Vec<String>,
    /// The forces of a root were typed; one has a seam on one side only.
    pub(super) typed_forces: bool,
    pub(super) one_sided: bool,
    /// Welds whose class of shear was not given.
    pub(super) without_shear: Vec<String>,
    /// At all nodes: the share used and the stress range beside the toes.
    used: Vec<f64>,
    range: Vec<f64>,
}

/// Shares above this are shown as this.
const MOST_USED: f64 = 1e6;
/// Elements this much larger than they should be are said.
const TOLERATED: f64 = 1.2;
/// Of the life used, a share by shear above this is said.
const MATTERS: f64 = 0.1;

impl Line {
    pub(super) fn new(name: String, nodes: Vec<Node>, toe: &[Toe]) -> Line {
        Line {
            name,
            length: toe.last().map_or(0.0, |t| t.at),
            nodes,
            root: false,
        }
    }

    pub(super) fn of_root(name: String, nodes: Vec<Node>, length: f64) -> Line {
        Line {
            name,
            length,
            nodes,
            root: true,
        }
    }

    pub(super) fn worst(&self) -> &Node {
        let rank = |n: &Node| (n.judged.used(), n.judged.range);
        let most = self.nodes.iter().max_by(|a, b| {
            let (a, b) = (rank(a), rank(b));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        most.expect("a line has places")
    }
}

/// Repeats as they are read.
fn plain(v: f64) -> String {
    match v {
        v if v >= LONGEST => "endless".into(),
        v if v >= 1e5 => format!("{v:.2e}"),
        v => format!("{v:.0}"),
    }
}

impl<'a> Found<'a> {
    pub(super) fn new(job: &'a Job<'a>, fed: &'a Fed<'a>, study: &'a Settings) -> Found<'a> {
        let count = fed.fields.skin.nodes.len();
        Found {
            job,
            fed,
            study,
            lines: Vec::new(),
            classes: BTreeSet::new(),
            weaker: false,
            shear_as_proposed: false,
            beside_the_plate: 0,
            coarse: Vec::new(),
            rough: Vec::new(),
            typed_forces: false,
            one_sided: false,
            without_shear: Vec::new(),
            used: vec![0.0; count],
            range: vec![0.0; count],
        }
    }

    /// Remembers a line whose elements are too large for the way the stress
    /// is read.
    pub(super) fn note_mesh(&mut self, name: &str, reading: &Reading, toe: &[Toe]) {
        // An element side has a node in its middle when they are parabolic.
        let nodes = if self.fed.fields.skin.parabolic { 2 } else { 1 };
        let sides = toe.windows(nodes + 1).step_by(nodes);
        let longest = sides
            .map(|w| w[nodes].at - w[0].at)
            .fold(0.0, kangal_field::larger);
        if longest > TOLERATED * reading.largest() {
            self.coarse.push(format!(
                "{name} has elements of {longest:.1} mm and should have none over {:.1} mm",
                reading.largest()
            ));
        }
    }

    /// Shows the newest line on the plate beside it.
    pub(super) fn paint(&mut self, place: &Welded, reading: &Reading) {
        let Some(line) = self.lines.last() else {
            return;
        };
        let nodes = place.plate.nodes;
        let on: BTreeSet<u32> = place.plate.triangles.iter().flatten().copied().collect();
        for i in on {
            let p = nodes[i as usize];
            let far = |n: &Node| nodes[n.toe.node as usize].distance_squared(p);
            let near = line.nodes.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
            let Some(near) = near.filter(|n| far(n).sqrt() <= reading.wide()) else {
                continue;
            };
            let at = place.nodes.start + i as usize;
            self.used[at] = self.used[at].max(near.judged.used().min(MOST_USED));
            self.range[at] = self.range[at].max(near.judged.range);
        }
    }

    fn life(&self, used: f64) -> f64 {
        (self.study.get("wanted") / used).min(LONGEST)
    }

    fn values(&self, worst: &Judging) -> FormValues {
        let judged = worst.judged;
        let row = |l: &Line| {
            let j = l.worst().judged;
            vec![
                FormCell::from(l.name.clone()),
                FormCell::from(l.length),
                FormCell::from(j.range),
                FormCell::from(self.life(j.used())),
                FormCell::from(j.used().min(MOST_USED)),
                FormCell::from(j.by_shear.min(MOST_USED)),
            ]
        };
        let line = |l: &Line| {
            let points = l.nodes.iter().map(|n| [n.toe.at, n.judged.range]);
            (l.name.clone(), points.collect())
        };
        let out = FormValues::of(&WELD_FATIGUE)
            .number("used", worst.used().min(MOST_USED))
            .number("life", self.life(worst.used()))
            .number("reserve", worst.reserve.0)
            .number("range", judged.range)
            .number("by_shear", judged.by_shear.min(MOST_USED))
            .table("welds", self.lines.iter().map(row).collect())
            .chart("along", self.lines.iter().map(line).collect());
        self.verdict(out, worst)
    }

    fn verdict(&self, out: FormValues, worst: &Judging) -> FormValues {
        let wanted = plain(self.study.get("wanted"));
        let own = &self.lines[worst.line];
        let used = worst.used();
        let (reserve, line) = worst.reserve;
        let place = match worst.at {
            Some(at) => format!("{} at ({:.1}, {:.1}, {:.1}) mm", own.name, at.x, at.y, at.z),
            None => own.name.clone(),
        };
        let (one, all) = match (own.root, self.lines.iter().any(|l| l.root)) {
            (true, _) => ("root", "roots"),
            (false, true) => ("toe", "toes and roots"),
            (false, false) => ("toe", "toes"),
        };
        let all = match own.root && self.lines.iter().any(|l| !l.root) {
            true => "toes and roots",
            false => all,
        };
        let life = plain(self.life(used));
        let out = if used > 1.0 {
            out.say(
                Weight::Critical,
                format!("The {one} cracks after {life} repeats, before the {wanted} wanted. Weakest place: {place}."),
            )
        } else if used > 0.0 {
            out.say(
                Weight::Good,
                format!("The {all} stand the {wanted} repeats wanted; the first one cracks after {life}. Weakest place: {place}."),
            )
        } else {
            let first = match reserve.is_finite() {
                true => format!(" With larger loads this place cracks first: {place}."),
                false => String::new(),
            };
            let text = format!("No cycle damages the {all}.{first}");
            out.say_good("the stress range", worst.judged.range, text)
        };
        let out = if reserve.is_finite() {
            let by = match line == worst.line {
                true => String::new(),
                false => format!(" {} allows the least.", self.lines[line].name),
            };
            let text =
                format!("The loads may be {reserve:.2} times as large for the repeats wanted.{by}");
            out.say(Weight::Note, text)
        } else {
            out
        };
        let out = if worst.judged.by_shear > MATTERS * used && used > 0.0 {
            out.say(
                Weight::Note,
                "Shear along the weld uses a good part of the life there.",
            )
        } else {
            out
        };
        self.doubts(out)
    }

    fn doubts(&self, mut out: FormValues) -> FormValues {
        let mut say = |weight, text: String| out = std::mem::take(&mut out).say(weight, text);
        for text in &self.coarse {
            let more = "make the mesh finer there, or read the stress for coarse elements";
            say(Weight::Warning, format!("{text}: {more}."));
        }
        if self.beside_the_plate > 0 {
            say(
                Weight::Warning,
                format!(
                    "At {} nodes of the toes the plate is too short to read the stress beside them; they are left out.",
                    self.beside_the_plate
                ),
            );
        }
        let roots = self.lines.iter().filter(|l| l.root).count();
        if roots == 0 {
            say(
                Weight::Warning,
                "Only the toe is judged. A crack can also start at the root of a weld that is not welded through: add a Weld Root for it.".into(),
            );
        } else if roots == self.lines.len() {
            say(
                Weight::Warning,
                "Only the root is judged. A crack can also start at the toe: add a Weld Toe on the plate beside it.".into(),
            );
        }
        for text in &self.rough {
            say(Weight::Warning, format!("{text}."));
        }
        if roots > 0 {
            say(
                Weight::Note,
                "At a root the force of each mm of the seam over its throat counts: its size across the seam and the bending about it against the class, and the shear along it by its own. It lies inside, so the picture does not show it.".into(),
            );
        }
        if self.classes.contains("root") {
            say(
                Weight::Note,
                "Class 36 for the root is that of steel seams that are not welded through, by the stress of their throat (EN 1993-1-9, table 8.5, detail 3).".into(),
            );
        }
        if self.typed_forces && self.one_sided {
            say(
                Weight::Warning,
                "A seam on one side is bent by the force beside it, which typed forces do not hold: the root is worse than told here unless something keeps the plate from turning.".into(),
            );
        }
        if !self.without_shear.is_empty() {
            say(
                Weight::Warning,
                format!(
                    "The class for shear along {} is 0: that shear is left out of the damage. Type its class to have it judged.",
                    self.without_shear.join(", ")
                ),
            );
        }
        if self.classes.contains("fillet") || self.classes.contains("full") {
            say(
                Weight::Note,
                "Classes 90 and 100 are for steel plates up to 25 mm, read this way (IIW, after TNO 2025 R12616, tables 2.1 and 2.2). They hold a misalignment that raises the stress by 1.05; type a class of your own for other metals.".into(),
            );
        }
        if self.weaker {
            say(
                Weight::Note,
                "Plates over 25 mm are weaker by (25 / thickness) to the exponent typed: 0.3 beside plates welded on, 0.2 for butt welds across the stress (IIW 2008, table 3.5-1; EN 1993-1-9, table 8.3, for butt welds).".into(),
            );
        }
        if self.shear_as_proposed {
            say(
                Weight::Note,
                "The class 80 for shear along the weld is that of fillet welds in steel (EN 1993-1-9, table 8.5; IIW 2008, table 3.2-2). Aluminium stands 28.".into(),
            );
        }
        // The strength does not follow the temperature, so it is said where it counts.
        if let Some(text) = warm::said(self.job) {
            say(Weight::Note, text);
        }
        let rule = match self.study.chosen("rules") {
            "institute" => "the International Institute of Welding",
            _ => "EN 1993-1-9",
        };
        say(
            Weight::Note,
            format!(
                "Rule: the stress range across the weld, at a toe carried on to it from beside, against the S-N curve of the class after {rule} with a safety of {}; damage by shear along the weld is added. The mean stress does not count.",
                self.study.get("safety")
            ),
        );
        out
    }

    pub(super) fn computed(self, worst: &Judging) -> Outcome {
        let values = Values::Form(self.values(worst));
        let life = self.used.iter().map(|u| self.life(*u)).collect();
        let from = self.job.a.study(self.fed.input.from);
        let note = format!(
            "from the stresses of {}",
            from.map_or("", |s| s.name.as_str())
        );
        let forms = vec![
            FieldValues::plain(&WELD_USED, self.used),
            FieldValues::plain(&WELD_LIFE, life),
            FieldValues::plain(&WELD_RANGE, self.range),
        ];
        Ok(Computed {
            values,
            elements: self.fed.solution.elements,
            meshes: Vec::new(),
            parts: Parts {
                bodies: self.fed.solution.bodies.clone(),
                joints: Vec::new(),
                notes: vec![note],
            },
            fields: Fields {
                skin: self.fed.fields.skin.clone(),
                steps: vec![Step {
                    forms,
                    ..Step::default()
                }],
            },
        })
    }
}
