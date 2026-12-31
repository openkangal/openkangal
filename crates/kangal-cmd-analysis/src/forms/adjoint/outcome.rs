// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came out, as pictures, a table and words.

use super::again::{Again, Checked};
use super::asked::{Asked, Radius};
use super::skin::OnSkin;
use super::trials::{Effect, Trials};
use crate::analysis::{FieldValues, FormCell, FormValues, Values, Weight, ADJOINT};
use crate::analysis_fields::{Fields, Step};
use crate::engines::{BodyOf, Computed, Fed, Parts};
use crate::params::ParamKind;
use crate::units::{NumberFormat, Quantity};
use glam::DVec3;
use kangal_field::Sensitivity;

/// So many names of parameters stand in a sentence.
const NAMES: usize = 6;
/// Where less of the hump goes one way, percent, no way is shown.
const CLEAR: f64 = 30.0;

pub(super) struct Found<'a> {
    pub(super) asked: &'a Asked,
    /// The name of the study it is of.
    pub(super) of: &'a str,
    pub(super) change: &'a Sensitivity,
    /// What it is the change of, in the middle of a sentence.
    pub(super) what: String,
    /// What a second result does.
    pub(super) beside: Option<String>,
    pub(super) radius: Radius,
    /// The change for 1 mm outward at each node.
    pub(super) raised: Vec<f64>,
    /// How alike the surface answers there, percent.
    pub(super) alike: Vec<f64>,
    pub(super) skin: &'a OnSkin<'a>,
    pub(super) trials: Trials,
    pub(super) again: Again,
}

/// A number in a sentence.
pub(super) fn short(v: f64) -> String {
    NumberFormat::default().result(Quantity::Real, v)
}

/// The change for 1 more as people read it, and of what: of an angle degrees.
fn for_one(kind: ParamKind, of_one: f64) -> (&'static str, f64) {
    match kind {
        ParamKind::Length => ("mm", of_one),
        ParamKind::Angle => ("deg", of_one.to_radians()),
        ParamKind::Area => ("mm\u{b2}", of_one),
        ParamKind::Volume => ("mm\u{b3}", of_one),
        ParamKind::Mass => ("kg", of_one),
        ParamKind::Force => ("N", of_one),
        _ => ("", of_one),
    }
}

/// `a, b, c and 4 more`.
fn names(all: &[String]) -> String {
    let some = all.iter().take(NAMES).cloned().collect::<Vec<_>>();
    match all.len().saturating_sub(NAMES) {
        0 => some.join(", "),
        more => format!("{} and {more} more", some.join(", ")),
    }
}

impl Found<'_> {
    /// Does it help when the result grows by this?
    fn helps(&self, change: f64) -> bool {
        (change > 0.0) == self.asked.larger
    }

    /// The unit of the result, over `per`.
    fn unit(&self, per: &str) -> String {
        match (self.change.unit, per) {
            (unit, "") => unit.to_owned(),
            ("", per) => format!("1/{per}"),
            (unit, per) => format!("{unit}/{per}"),
        }
    }

    /// How much the result may be off when `e` is off by its tolerance.
    fn within(&self, e: &Effect) -> Option<(f64, f64)> {
        let off = self.asked.tolerance.off(e.kind, e.now)?;
        Some((off, (off * e.of_one).abs()))
    }

    fn checked_row(&self, c: &Checked) -> Vec<FormCell> {
        let text = |t: &str| FormCell::Text(t.to_owned());
        let size = |v: f64| text(&NumberFormat::default().result(c.kind.quantity(), v));
        let (per, told) = for_one(c.kind, c.told);
        // Beyond the whole of it nobody asks.
        let holds = match c.holds > 100.0 * c.step {
            true => text("far"),
            false => size(c.holds),
        };
        vec![
            text(&c.name),
            size(c.step),
            told.into(),
            for_one(c.kind, c.seen).1.into(),
            text(&self.unit(per)),
            holds,
            text(c.verdict()),
        ]
    }

    /// What was computed again.
    fn computed_again(&self, mut out: FormValues) -> FormValues {
        let again = &self.again;
        let text = |t: &str| FormCell::Text(t.to_owned());
        if !again.checked.is_empty() {
            let rows = again.checked.iter().map(|c| self.checked_row(c));
            out = out.table("checked", rows.collect());
            let agree = again.checked.iter().filter(|c| c.verdict() == "agrees");
            let (agree, all) = (agree.count(), again.checked.len());
            let weight = match agree == all {
                true => Weight::Good,
                false => Weight::Warning,
            };
            out = out.say(
                weight,
                format!(
                    "Computed again a little larger and smaller, {agree} of {all} parameters do \
                     what the numbers say, within 10 %."
                ),
            );
        }
        if !again.others.is_empty() {
            let format = NumberFormat::default();
            let rows = again.others.iter().map(|o| {
                let make_it = match self.helps(o.of_percent) {
                    true => "larger",
                    false => "smaller",
                };
                vec![
                    text(&o.name),
                    text(&format.result(o.kind.quantity(), o.now)),
                    o.of_percent.into(),
                    text(self.change.unit),
                    text(make_it),
                ]
            });
            out = out.table("others", rows.collect());
        }
        for (name, why) in &again.failed {
            let text = format!("{name} could not be computed again: {why}.");
            out = out.say(Weight::Note, text);
        }
        out
    }

    fn row(&self, e: &Effect) -> Vec<FormCell> {
        let format = NumberFormat::default();
        let (per, of_one) = for_one(e.kind, e.of_one);
        let text = |t: &str| FormCell::Text(t.to_owned());
        let of_percent = match e.now == 0.0 {
            true => text("-"),
            false => (0.01 * e.now.abs() * e.of_one).into(),
        };
        let make_it = match e.of_one {
            0.0 => "-",
            v if self.helps(v) => "larger",
            _ => "smaller",
        };
        vec![
            text(&e.name),
            text(&format.result(e.kind.quantity(), e.now)),
            of_one.into(),
            text(&self.unit(per)),
            of_percent,
            e.of_way().into(),
            text(make_it),
            text(&e.doubts.join("; ")),
            match self.within(e) {
                Some((off, _)) => text(&format!("±{}", format.result(e.kind.quantity(), off))),
                None => text("-"),
            },
            self.within(e).map_or_else(|| text("-"), |w| w.1.into()),
        ]
    }

    /// The node where it changes most.
    fn strongest(&self) -> Option<(usize, f64)> {
        let all = self.raised.iter().copied().enumerate();
        let all = all.filter(|v| v.1 != 0.0);
        // What is no number is the first to look at.
        let more = |a: f64, b: f64| b.abs() > a.abs() || (b.is_nan() && !a.is_nan());
        all.reduce(|a, b| if more(a.1, b.1) { b } else { a })
    }

    fn on_surface(&self, values: FormValues, bodies: &[BodyOf]) -> FormValues {
        let what = &self.what;
        let Some((n, v)) = self.strongest() else {
            let text = format!("Nowhere does the {what} change with the surface.");
            return values.say(Weight::Note, text);
        };
        let at = self.skin.skin.nodes[n];
        let on = bodies.get(self.skin.body_of_node(n));
        let way = if self.helps(v) { "out" } else { "in" };
        let text = format!(
            "The {what} is {} {}. It answers most at ({:.1}, {:.1}, {:.1}) mm{}: raising the \
             surface there by 1 mm, as a hump that ends {:.3} mm away, changes it by {} {}. \
             Go {way} there.",
            short(self.change.value),
            self.change.unit,
            at.x,
            at.y,
            at.z,
            on.map_or(String::new(), |b| format!(" on {}", b.name)),
            self.radius.taken,
            short(v),
            self.change.unit,
        );
        let said = values.number("strongest", v).say(Weight::Good, text);
        let grown = "The radius asked for spans too few pieces of the surface; a larger one was \
                     taken.";
        match self.radius.grown {
            true => said.say(Weight::Note, grown),
            false => said,
        }
    }

    fn of_parameters(&self, mut values: FormValues) -> FormValues {
        let t = &self.trials;
        let what = &self.what;
        if t.closed {
            let text = "The design is not open here, so no parameter could be tried.";
            return values.say(Weight::Note, text);
        }
        let first = t.effects.iter().find(|e| e.of_one != 0.0);
        if let Some(e) = first {
            let way = if self.helps(e.of_one) {
                "larger"
            } else {
                "smaller"
            };
            let text = format!(
                "Of the parameters {} does most: make it {way}. Where it moves the surface by \
                 1 mm the {what} changes by {} {}.",
                e.name,
                short(e.of_way().abs()),
                self.change.unit
            );
            values = values.say(Weight::Good, text);
        }
        let mut note = |text: String| {
            let before = std::mem::take(&mut values);
            values = before.say(Weight::Note, text);
        };
        if !t.still.is_empty() {
            note(format!(
                "Without effect on it, for they do not move this surface: {}.",
                names(&t.still)
            ));
        }
        for (name, why) in &t.failed {
            note(format!("{name} could not be tried: {why}."));
        }
        if t.left > 0 {
            note(format!(
                "{} more parameters were not looked at: raise their number to see them.",
                t.left
            ));
        }
        values
    }

    fn values(&self, bodies: &[BodyOf]) -> FormValues {
        let values = FormValues::of(&ADJOINT)
            .number("result", self.change.value)
            .number("radius", self.radius.taken);
        let mut out = self.on_surface(values, bodies);
        if let Some(text) = &self.beside {
            out = out.say(Weight::Good, text.clone());
        }
        out = self.of_parameters(out);
        if !self.trials.effects.is_empty() {
            let rows = self.trials.effects.iter().map(|e| self.row(e));
            out = out.table("parameters", rows.collect());
            out = self.spread(out);
        }
        out = self.computed_again(out);
        for held in &self.change.frozen {
            out = out.say(Weight::Note, format!("Held as it is: {held}"));
        }
        let small = "All of this holds for small steps: change the design a little and compute \
                     it again.";
        out.say(Weight::Note, small)
    }

    /// How far the result goes when every dimension is as far off as it may be.
    fn spread(&self, out: FormValues) -> FormValues {
        let all: Vec<f64> = (self.trials.effects.iter())
            .filter_map(|e| Some(self.within(e)?.1))
            .collect();
        if all.is_empty() {
            return out;
        }
        let usual = all.iter().map(|v| v * v).sum::<f64>().sqrt();
        out.say(
            Weight::Note,
            format!(
                "With the general tolerances of ISO 2768-1 on every dimension above the {} stays \
                 within ±{} {} as a rule, and within ±{} {} at the worst.",
                self.what,
                short(usual),
                self.change.unit,
                short(all.iter().sum()),
                self.change.unit
            ),
        )
    }

    fn step(&self) -> Step {
        let [change, percent, way, alike] = [0, 1, 2, 3].map(|i| ADJOINT.fields[i]);
        let largest = self.strongest().map_or(0.0, |v| v.1.abs());
        let part = |v: f64| {
            if largest > 0.0 {
                100.0 * v / largest
            } else {
                0.0
            }
        };
        let toward = |(n, v): (usize, &f64)| -> DVec3 {
            if self.alike[n] < CLEAR {
                return DVec3::ZERO;
            }
            let sign = if self.helps(*v) { 1.0 } else { -1.0 };
            sign * part(v.abs()) * self.skin.outward(n)
        };
        let mut forms = vec![
            FieldValues::plain(change, self.raised.clone()),
            FieldValues::directed(way, self.raised.iter().enumerate().map(toward).collect()),
        ];
        // Of a result of 0 there are no percents, nor where 0 is only a mark
        // on a scale.
        if self.change.value != 0.0 && self.change.unit != "°C" {
            let of = |v: &f64| 100.0 * v / self.change.value.abs();
            let all = self.raised.iter().map(of).collect();
            forms.push(FieldValues::plain(percent, all));
        }
        forms.push(FieldValues::plain(alike, self.alike.clone()));
        Step {
            forms,
            ..Step::default()
        }
    }

    pub(super) fn computed(&self, fed: &Fed, bodies: &[BodyOf]) -> Computed {
        let mut notes = vec![format!(
            "Of {}. The numbers by place are in {}, the parameters by movement in the same unit.",
            self.of,
            self.unit("mm")
        )];
        notes.extend(self.change.remarks.iter().cloned());
        Computed {
            values: Values::Form(self.values(bodies)),
            elements: fed.solution.elements,
            meshes: Vec::new(),
            parts: Parts {
                bodies: fed.solution.bodies.clone(),
                joints: Vec::new(),
                notes,
            },
            fields: Fields {
                skin: fed.fields.skin.clone(),
                steps: vec![self.step()],
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;
    use crate::analysis_fields::Skin;
    use crate::engines::adjoint::Sought;

    fn effect(kind: ParamKind, of_one: f64) -> Effect {
        Effect {
            way: 0.5,
            ..super::super::trials::effect_for_tests(kind, of_one)
        }
    }

    fn found<'a>(asked: &'a Asked, change: &'a Sensitivity, skin: &'a OnSkin<'a>) -> Found<'a> {
        Found {
            asked,
            of: "Static.1",
            change,
            what: "pressure loss".into(),
            beside: Some("Held: the swirl.".into()),
            radius: Radius {
                taken: 3.0,
                grown: false,
            },
            raised: vec![1.0, -4.0, 0.0],
            alike: vec![100.0, 80.0, 0.0],
            again: Again::default(),
            skin,
            trials: Trials {
                effects: vec![effect(ParamKind::Length, -2.0)],
                left: 2,
                ..Trials::default()
            },
        }
    }

    #[test]
    fn numbers_words_and_arrows_agree() {
        let flat = Skin {
            nodes: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
            triangles: vec![[0, 1, 2]],
            ..Skin::default()
        };
        let skin = OnSkin::new(&flat, &[], &[]).unwrap();
        let change = Sensitivity {
            value: 8.0,
            unit: "Pa",
            frozen: vec!["the swirls.".into()],
            ..Sensitivity::default()
        };
        let study = Filled::usual(&ADJOINT);
        assert_eq!(study.settings.chosen("aim"), "smaller");
        let asked = Asked {
            sought: Sought::PressureLoss,
            larger: false,
            ..Asked::usual()
        };
        let found = found(&asked, &change, &skin);
        let v = found.values(&[]);
        assert!(v.fits(&ADJOINT));
        assert_eq!(v.numbers["strongest"], [-4.0]);
        let row = &v.tables["parameters"][0];
        assert_eq!(row[2], FormCell::Number(-2.0));
        assert_eq!(row[3], FormCell::Text("Pa/mm".into()));
        // 1 % of 20 mm, and half a mm of way for each mm.
        assert_eq!(row[4], FormCell::Number(-0.4));
        assert_eq!(row[5], FormCell::Number(-4.0));
        assert_eq!(row[6], FormCell::Text("larger".into()));
        // ISO 2768-1 medium: 0.2 mm at 20 mm.
        assert_eq!(row[9], FormCell::Number(0.4));
        assert!(v.said.iter().any(|s| s.text.contains("the swirls.")));
        assert!(v.said.iter().any(|s| s.text == "Held: the swirl."));
        // Where it falls with more material the arrow goes out, else in.
        let step = found.step();
        let way = &step.forms[1].along;
        assert_eq!(way[0], -25.0 * DVec3::Z);
        assert_eq!(way[1], 100.0 * DVec3::Z);
        assert_eq!(step.forms[2].sizes[1], -50.0);
    }

    #[test]
    fn an_angle_is_read_in_degrees() {
        let flat = Skin::default();
        let skin = OnSkin::new(&flat, &[], &[]).unwrap();
        let change = Sensitivity::default();
        let asked = Asked::usual();
        let row = found(&asked, &change, &skin).row(&effect(ParamKind::Angle, 180.0));
        let FormCell::Number(of_one) = row[2] else {
            panic!("{row:?}");
        };
        assert!((of_one - std::f64::consts::PI).abs() < 1e-12);
        assert_eq!(row[3], FormCell::Text("1/deg".into()));
    }
}
