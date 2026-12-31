// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the build gave, as the numbers, table and pictures of the study.

use super::asked::Asked;
use super::bending::Bended;
use super::process::Printed;
use crate::analysis::{
    good, FieldValues, FormCell, FormValues, ItemId, Line, Values, Weight, PRINTING, PRINT_BEND,
    PRINT_YIELDED,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{on_faces, Computed, Job, Parts};
use glam::DVec3;
use kangal_additive::heat::Warmth;
use kangal_additive::{von_mises, Grid, Reading, State};
use kangal_analysis::structure::skin_of;
use kangal_analysis::Meshed;
use std::sync::Arc;

/// A stress over the yield by more than this part is reported.
const OVER: f64 = 0.05;
/// A wall needs so many cubes across.
const ACROSS: f64 = 3.0;
/// Cubes that differ by more than this part are of another size.
const OTHER_CUBES: f64 = 0.1;
/// From this part of the powder on the blade is near, or hits.
const BLADE_NEAR: f64 = 0.5;
const BLADE_HITS: f64 = 1.0;
/// From this part of the strain it bears on a part is near to cracking.
const CRACK_NEAR: f64 = 0.7;

/// One body, built and cut off.
pub(super) struct Body {
    pub(super) name: String,
    /// kg/mm³.
    pub(super) density: f64,
    pub(super) yields: Option<f64>,
    /// Heat was asked for but the material does not say how it conducts.
    pub(super) no_heat: bool,
    pub(super) usual_cell: bool,
    /// The plastic strain it bears, when that is known.
    pub(super) bears: Option<f64>,
    /// What is to be said of its values.
    pub(super) notes: Vec<String>,
    pub(super) printed: Printed,
    /// The shape to print instead, when it was asked for.
    pub(super) bent: Option<Bended>,
    /// With the temperature that is too hot, K.
    pub(super) warm: Option<(Warmth, f64)>,
}

/// What the pictures after the last layer show.
const ON_PLATE: &str = "finished, on the plate";
const EASED: &str = "after the oven, on the plate";
const CUT: &str = "cut off the plate";
const EASED_LOOSE: &str = "after the oven, cut off";

impl Body {
    fn grid(&self) -> &Grid {
        &self.printed.grid
    }

    /// The states after the last layer: as many for each body.
    fn ends(&self) -> Vec<(&'static str, &State)> {
        let p = &self.printed;
        let mut out = vec![(ON_PLATE, &p.built.last)];
        out.extend(p.eased.iter().map(|b| (EASED, &b.last)));
        match &p.cut {
            Some(cut) => out.extend([(CUT, &cut.state), (EASED_LOOSE, &p.free.state)]),
            None => out.push((CUT, &p.free.state)),
        }
        out
    }

    /// Picture `n` of a study whose bodies have up to `kept` while they are
    /// built: a low one stands finished meanwhile.
    fn state(&self, n: usize, kept: usize) -> Option<&State> {
        let own = &self.printed.built.kept;
        if n < kept {
            return Some(own.get(n).unwrap_or(&self.printed.built.last));
        }
        self.ends().get(n - kept).map(|e| e.1)
    }

    fn height(&self, state: &State) -> f64 {
        state.layers as f64 * self.grid().frame.cell
    }

    /// How high a layer of the printer rises over the powder of the next one:
    /// 1 is where the blade meets it. For each layer of cubes, which holds
    /// many of the printer's and rises by all of them.
    fn rises(&self, asked: &Asked) -> Vec<f64> {
        let part = (asked.pace.layer / self.grid().frame.cell).min(1.0);
        let room = asked.pace.layer / asked.powder;
        let own = self.printed.built.rises.iter();
        own.map(|r| r.max(0.0) * part / room).collect()
    }

    /// The largest plastic strain in the part, and at which height, mm.
    fn most_yielded(&self) -> (f64, f64) {
        let own = self.printed.free.state.yielded.iter().enumerate();
        let own = own.filter(|(e, _)| self.grid().part[*e] >= 0.5);
        let most = own.max_by(|a, b| a.1.total_cmp(b.1));
        most.map_or((0.0, 0.0), |(e, v)| {
            let layer = e / self.grid().layer();
            (f64::from(*v), (layer as f64 + 0.5) * self.grid().frame.cell)
        })
    }

    /// Adds its nodes `at` to the picture of `state`.
    fn read(&self, state: &State, at: &[DVec3], out: &mut Step) {
        let own = Reading::new(self.grid(), state);
        for p in at {
            // What is not built yet stands where it will be.
            let there = own.is_there(*p);
            let stress = if there { own.stress(*p) } else { [0.0; 6] };
            let moved = if there { own.moved(*p) } else { DVec3::ZERO };
            out.displacement.push(moved);
            out.von_mises.push(von_mises(stress));
            out.stress.push(stress);
        }
    }

    fn warmth(&self, at: &[DVec3], room: f64) -> Vec<f64> {
        let Some((warm, _)) = &self.warm else {
            return vec![room; at.len()];
        };
        let own = Reading::new(self.grid(), &self.printed.built.last);
        at.iter().map(|p| own.value(*p, &warm.next)).collect()
    }

    fn yielded(&self, at: &[DVec3]) -> Vec<f64> {
        let state = &self.printed.free.state;
        let own = Reading::new(self.grid(), state);
        at.iter().map(|p| own.value(*p, &state.yielded)).collect()
    }
}

fn most(all: impl Iterator<Item = f64>) -> f64 {
    all.fold(0.0, kangal_field::larger)
}

struct Numbers<'a> {
    asked: &'a Asked,
    bodies: &'a [&'a Body],
    /// How many pictures show the build before its end.
    kept: usize,
    steps: &'a [Step],
}

impl Numbers<'_> {
    fn has_heat(&self) -> bool {
        self.bodies.iter().any(|b| b.warm.is_some())
    }

    fn rows(&self) -> Vec<Vec<FormCell>> {
        let ends: Vec<&str> = (self.bodies.first())
            .map(|b| b.ends().into_iter().map(|e| e.0).collect())
            .unwrap_or_default();
        let row = |(n, s): (usize, &Step)| {
            let end = n.checked_sub(self.kept).and_then(|n| ends.get(n));
            let name = end.copied().unwrap_or("while it is built");
            vec![
                FormCell::from(name.to_owned()),
                FormCell::from(s.at),
                FormCell::from(most(s.displacement.iter().map(|d| d.length()))),
                FormCell::from(most(s.von_mises.iter().copied())),
            ]
        };
        self.steps.iter().enumerate().map(row).collect()
    }

    /// The warmest place of each layer over the height.
    fn lines(&self) -> Vec<Line> {
        let line = |b: &&Body| {
            let (warm, _) = b.warm.as_ref()?;
            let cell = b.grid().frame.cell;
            let points = (0..).zip(&warm.layers);
            let points = points.map(|(k, t)| [(f64::from(k) + 1.0) * cell, *t]);
            Some((b.name.clone(), points.collect()))
        };
        self.bodies.iter().filter_map(line).collect()
    }

    /// How high each layer rises over the powder.
    fn rises(&self) -> Vec<Line> {
        let line = |b: &&Body| {
            let cell = b.grid().frame.cell;
            let points = (0..).zip(b.rises(self.asked));
            let points = points.map(|(k, r)| [(f64::from(k) + 1.0) * cell, r]);
            (b.name.clone(), points.collect())
        };
        self.bodies.iter().map(line).collect()
    }

    /// What was left after every build of the rounds.
    fn courses(&self) -> Vec<Line> {
        let mut out = Vec::new();
        for b in self.bodies {
            let Some(own) = &b.bent else {
                continue;
            };
            let line = |of: &dyn Fn(&kangal_additive::Left) -> f64| -> Vec<[f64; 2]> {
                let all = (0..).zip(&own.bent.course);
                all.map(|(n, l)| [f64::from(n), of(l)]).collect()
            };
            out.push((format!("{}, largest", b.name), line(&|l| l.most)));
            out.push((format!("{}, mean", b.name), line(&|l| l.mean)));
        }
        out
    }

    fn values(&self) -> FormValues {
        let last = self.steps.len() - 1;
        let stress = |n: usize| most(self.steps[n].von_mises.iter().copied());
        let warp = most(self.steps[last].displacement.iter().map(|d| d.length()));
        let seconds: f64 = (self.bodies.iter())
            .map(|b| self.asked.pace.whole(b.grid()))
            .sum();
        let volumes = self.bodies.iter().map(|b| b.grid().volumes());
        let support: f64 = volumes.clone().map(|v| v[1]).sum();
        let mass: f64 = (self.bodies.iter().zip(volumes))
            .map(|(b, [part, support])| b.density * (part + support))
            .sum();
        let mut out = FormValues::of(&PRINTING)
            .number("warp", warp)
            .number("residual", stress(last))
            .number("on_plate", stress(self.kept))
            .number("time", seconds)
            .number("mass", mass)
            .number("support", support)
            .number(
                "rise",
                most(self.bodies.iter().flat_map(|b| b.rises(self.asked))),
            )
            .chart("rises", self.rises())
            .table("build", self.rows())
            .first_shown(last);
        if self.bodies.iter().any(|b| b.yields.is_some()) {
            let all = self.bodies.iter().map(|b| b.most_yielded().0);
            out = out.number("yielded", most(all));
        }
        let cost = seconds / 3600.0 * self.asked.rate + mass * self.asked.price;
        // Without a price nothing is known of it.
        if cost > 0.0 {
            out = out.number("cost", cost);
        }
        if self.has_heat() {
            let hottest = self.bodies.iter().filter_map(|b| b.warm.as_ref());
            let hottest = most(hottest.flat_map(|(w, _)| w.layers.iter().copied()));
            out = out.number("hottest", hottest).chart("warmth", self.lines());
        }
        let bent = self.bodies.iter().filter_map(|b| b.bent.as_ref());
        if bent.clone().next().is_some() {
            let left = most(bent.map(|b| b.bent.course[b.bent.best].most));
            out = out.number("left", left).chart("rounds", self.courses());
        }
        for (weight, text) in self.bodies.iter().flat_map(|b| self.said(b)) {
            out = out.say(weight, text);
        }
        let (weight, text) = (Weight::Note, TESTED);
        out.say(weight, text)
    }

    fn said(&self, b: &Body) -> Vec<(Weight, String)> {
        let mut out = Vec::new();
        let name = &b.name;
        if let Some((warm, limit)) = &b.warm {
            let cell = b.grid().frame.cell;
            let hot = (0..).zip(&warm.layers).find(|(_, t)| **t > *limit);
            out.push(match hot {
                Some((k, _)) => (
                    Weight::Warning,
                    format!(
                        "{name}: from a height of {:.1} mm on it is still hotter than the limit \
                         when the next layer comes. Wait longer between the layers, or give the \
                         heat a wider way down.",
                        f64::from(k) * cell
                    ),
                ),
                None => good(
                    "the power of the build",
                    self.asked.warm.as_ref().map_or(0.0, |w| w.power),
                    format!("{name}: every layer cools below the limit before the next one."),
                ),
            });
        }
        if b.no_heat {
            let text = format!(
                "{name}: its material has no thermal conductivity or heat capacity, so where it \
                 gets hot was not computed."
            );
            out.push((Weight::Warning, text));
        }
        if self.asked.yields && b.yields.is_none() {
            let text = format!(
                "{name}: its material has no yield strength; the stresses are those of a \
                 material that never yields."
            );
            out.push((Weight::Warning, text));
        }
        let over = b.printed.built.over.max(b.printed.free.over);
        if over > OVER {
            let text = format!(
                "{name}: in some places the stress stayed {:.0} % over the yield strength.",
                100.0 * over
            );
            out.push((Weight::Note, text));
        }
        out.extend(said_of_rise(name, cell_of(b), &b.rises(self.asked)));
        out.extend(said_of_strain_borne(name, b));
        let notes = b.notes.iter();
        out.extend(notes.map(|n| (Weight::Warning, format!("{name}: in the oven {n}."))));
        if self.asked.oven.is_some() {
            let text = format!(
                "{name}: in the oven all of the part has one temperature, and its stresses go by \
                 the creep rate of its material. A power law like that is on the hopeful side \
                 for short times and far below half the melting point."
            );
            out.push((Weight::Note, text));
        }
        out.extend(b.bent.iter().map(|own| said_of_rounds(name, own)));
        let cell = b.grid().frame.cell;
        let from = if b.usual_cell {
            "found for it"
        } else {
            "typed"
        };
        out.push((
            Weight::Note,
            format!(
                "{name}: computed in cubes of {cell:.3} mm ({from}). A wall thinner than {:.2} mm \
                 has fewer than {ACROSS} of them across and is too stiff in bending.",
                ACROSS * cell
            ),
        ));
        let found = self.asked.found_cell;
        out.extend(found.and_then(|found| said_of_strain(name, cell, found)));
        out
    }
}

/// A strain found with cubes of `found` mm is used with others of `cell` mm.
fn said_of_strain(name: &str, cell: f64, found: f64) -> Option<(Weight, String)> {
    let is_other = (cell / found - 1.0).abs() > OTHER_CUBES;
    let way = if cell < found { "more" } else { "less" };
    is_other.then(|| {
        (
            Weight::Warning,
            format!(
                "{name}: the strain of a layer was found with cubes of {found:.3} mm, and this is \
                 computed with {cell:.3} mm. It warps {way} than it should: cubes of half the size \
                 make about 5 % of difference. Take the same size, or find the strain with a strip \
                 whose height above the legs and whose legs and gaps give such cubes."
            ),
        )
    })
}

fn cell_of(b: &Body) -> f64 {
    b.grid().frame.cell
}

/// Where the blade may meet the part.
fn said_of_rise(name: &str, cell: f64, rises: &[f64]) -> Option<(Weight, String)> {
    let most = most(rises.iter().copied());
    let limit = [BLADE_HITS, BLADE_NEAR].into_iter().find(|l| most > *l)?;
    let first = rises.iter().position(|r| *r > limit)?;
    let height = (first + 1) as f64 * cell;
    let (weight, what) = match limit == BLADE_HITS {
        true => (Weight::Critical, "the blade hits the part"),
        false => (Weight::Warning, "the blade comes near the part"),
    };
    let text = format!(
        "{name}: from a height of {height:.1} mm on {what}: a layer rises by up to {most:.2} times \
         the powder of the next one. Hold up what hangs there, or stand the part another way."
    );
    Some((weight, text))
}

/// Whether it may crack.
fn said_of_strain_borne(name: &str, b: &Body) -> Option<(Weight, String)> {
    b.yields?;
    let (most, height) = b.most_yielded();
    let Some(bears) = b.bears else {
        let text = format!(
            "{name}: it yields by up to {:.2} %. Whether it cracks is not known: neither the \
             study nor its material says what strain it bears.",
            100.0 * most
        );
        return Some((Weight::Note, text));
    };
    let share = most / bears;
    if share < CRACK_NEAR {
        return None;
    }
    let (weight, what) = match share >= 1.0 {
        true => (Weight::Critical, "it cracks"),
        false => (Weight::Warning, "it is near to cracking"),
    };
    let text = format!(
        "{name}: {what} at a height of {height:.1} mm: it yields by {:.2} % there and bears \
         {:.2} %. That is the mean over a cube; at a sharp corner it is more.",
        100.0 * most,
        100.0 * bears
    );
    Some((weight, text))
}

/// Whether the bent shape comes out right.
fn said_of_rounds(name: &str, own: &Bended) -> (Weight, String) {
    let course = &own.bent.course;
    let (first, best) = (course[0].most, course[own.bent.best].most);
    let raised = match own.raised {
        true => {
            " A smaller limit was asked for, but the cubes do not show less than a tenth of one."
        }
        false => "",
    };
    match (own.bent.reached, own.bent.best) {
        (true, 0) => (
            Weight::Good,
            format!(
                "{name}: it warps by {first:.3} mm where it must fit, within the limit of {:.3} mm: \
                 it need not be bent.{raised}",
                own.limit
            ),
        ),
        (true, n) => (
            Weight::Good,
            format!(
                "{name}: bent against its warping in {n} rounds it is off by {best:.3} mm instead \
                 of {first:.3} mm. Bend Against Warping puts that shape into the part.{raised}"
            ),
        ),
        (false, n) => (
            Weight::Warning,
            format!(
                "{name}: the rounds did not reach the limit of {:.3} mm. The best shape, of round \
                 {n}, is off by {best:.3} mm; the wanted one by {first:.3} mm. Allow more rounds, a \
                 smaller factor or smaller cubes.{raised}",
                own.limit
            ),
        ),
    }
}

const TESTED: &str = "How much a layer shrinks belongs to the machine, the material and the way \
     the beam goes: Test Strip finds it from a strip that was printed, cut free and \
     measured.";

/// The pictures and numbers of all bodies; `None` is a drawn support, which
/// only holds the others.
pub(super) fn computed(
    job: &Job,
    asked: &Asked,
    all: &[Option<Body>],
    meshed: &[&Meshed],
    ids: &[ItemId],
) -> Computed {
    let drawn = skin_of(meshed);
    let bodies: Vec<&Body> = all.iter().flatten().collect();
    let kept = bodies.iter().map(|b| b.printed.built.kept.len());
    let kept = kept.max().unwrap_or(0);
    let ends = bodies.first().map_or(0, |b| b.ends().len());
    // A value at every node: of each body by itself, `none` on the others.
    let whole = |of: &dyn Fn(&Body, &[DVec3]) -> Vec<f64>, none: f64| -> Vec<f64> {
        let each = all.iter().zip(&drawn.bodies).map(|(b, range)| {
            let at = &drawn.nodes[range.nodes.clone()];
            b.as_ref()
                .map_or_else(|| vec![none; at.len()], |b| of(b, at))
        });
        each.flatten().collect()
    };
    let mut steps: Vec<Step> = Vec::new();
    for n in 0..kept + ends {
        let mut step = Step::default();
        for (b, range) in all.iter().zip(&drawn.bodies) {
            let at = &drawn.nodes[range.nodes.clone()];
            match b.as_ref().and_then(|b| Some((b, b.state(n, kept)?))) {
                Some((b, state)) => {
                    step.at = step.at.max(b.height(state));
                    b.read(state, at, &mut step);
                }
                None => {
                    step.displacement.extend(at.iter().map(|_| DVec3::ZERO));
                    step.von_mises.extend(at.iter().map(|_| 0.0));
                    step.stress.extend(at.iter().map(|_| [0.0; 6]));
                }
            }
        }
        steps.push(step);
    }
    let mut forms = Vec::new();
    if bodies.iter().any(|b| b.warm.is_some()) {
        let own = whole(&|b, at| b.warmth(at, asked.room), asked.room);
        forms.push(FieldValues::plain(PRINTING.fields[0], own));
    }
    if bodies.iter().any(|b| b.bent.is_some()) {
        let mut own = Vec::new();
        for (b, range) in all.iter().zip(&drawn.bodies) {
            match b.as_ref().and_then(|b| b.bent.as_ref()) {
                Some(bent) => own.extend(&bent.moved),
                None => own.extend(range.nodes.clone().map(|_| DVec3::ZERO)),
            }
        }
        forms.push(FieldValues::directed(&PRINT_BEND, own));
    }
    if bodies.iter().any(|b| b.yields.is_some()) {
        let own = whole(&|b, at| b.yielded(at), 0.0);
        forms.push(FieldValues::plain(&PRINT_YIELDED, own));
    }
    for s in &mut steps {
        s.forms.extend(forms.iter().cloned());
    }
    let numbers = Numbers {
        asked,
        bodies: &bodies,
        kept,
        steps: &steps,
    };
    let values = Values::Form(numbers.values());
    let skin = Skin {
        nodes: drawn.nodes,
        triangles: drawn.triangles,
        parabolic: job.parabolic(),
        faces: Vec::new(),
    };
    let fields = Fields {
        skin: Arc::new(skin),
        steps,
    };
    Computed {
        values,
        elements: meshed.iter().map(|m| m.elements()).sum(),
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(ids, &drawn.bodies),
            joints: Vec::new(),
            notes: Vec::new(),
        },
        fields: on_faces(fields, meshed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_that_rises_over_the_powder_is_told() {
        assert_eq!(said_of_rise("Arm", 0.5, &[0.1, 0.4]), None);
        let (weight, text) = said_of_rise("Arm", 0.5, &[0.1, 0.6, 0.8]).unwrap();
        assert!(
            weight == Weight::Warning && text.contains("1.0 mm"),
            "{text}"
        );
        let (weight, text) = said_of_rise("Arm", 0.5, &[0.1, 0.6, 1.2]).unwrap();
        assert!(
            weight == Weight::Critical && text.contains("1.5 mm"),
            "{text}"
        );
        assert!(text.contains("1.20 times"), "{text}");
    }

    #[test]
    fn a_strain_of_other_cubes_is_told() {
        assert_eq!(said_of_strain("Bar", 1.0, 1.0), None);
        assert_eq!(said_of_strain("Bar", 1.05, 1.0), None);
        let (weight, text) = said_of_strain("Bar", 0.5, 1.0).unwrap();
        assert!(
            weight == Weight::Warning && text.contains("warps more"),
            "{text}"
        );
        assert!(said_of_strain("Bar", 2.0, 1.0)
            .unwrap()
            .1
            .contains("warps less"));
    }
}
