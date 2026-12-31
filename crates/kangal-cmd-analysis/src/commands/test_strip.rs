// SPDX-License-Identifier: AGPL-3.0-or-later
//! Test Strip (docs/design/additive.md, "One's own printer"): from a printed
//! strip that was cut free and measured the strain of a layer is found, and
//! goes into a Printing study.

use super::analysis_cases::{Cases, KEY as CASES};
use super::analysis_setup::write;
use crate::analysis::{Study, StudyKind, PRINTING};
use crate::analysis_bodies::{is_structure, material_of_body, taking};
use crate::analysis_state::material;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::material::Material;
use crate::progress;
use kangal_additive::{calibrate, Calibrated, PrintError, Strip, StripError};

const AXIS: &str = "f_ana_strip_axis";
const LONG: &str = "f_ana_strip_length";
const WIDE: &str = "f_ana_strip_width";
const HIGH: &str = "f_ana_strip_height";
const LEGS: &str = "f_ana_strip_legs";
const LEG: &str = "f_ana_strip_leg";
const GAP: &str = "f_ana_strip_gap";
const CUT: &str = "f_ana_strip_cut";
const ROSE: &str = "f_ana_strip_rose";
const TWO: &str = "f_ana_strip_two";
const OTHER: &str = "f_ana_strip_other";
/// The button; a long operation (`progress::is_long_button`).
const FIND: &str = "f_ana_strip_find";
const FOUND: &str = "f_ana_strip_found";
const NOTE: &str = "f_ana_strip_note";

const AXES: &[&str] = &["ana_strip_x", "ana_strip_y"];
/// Above this a rise says little of the strain.
const VAGUE: f64 = 4.0;

pub struct TestStrip {
    cases: Cases,
    strip: Strip,
    /// How far the end of a second one rose, along the other axis.
    other: Option<f64>,
    /// What was found, or why nothing was.
    found: Option<Result<Calibrated, String>>,
}

impl Default for TestStrip {
    fn default() -> TestStrip {
        TestStrip {
            cases: Cases::default(),
            strip: Strip {
                along_y: false,
                length: 60.0,
                width: 6.0,
                height: 3.0,
                legs: 5.0,
                leg: 1.0,
                gap: 1.0,
                cut: 45.0,
                rose: 1.0,
            },
            other: None,
            found: None,
        }
    }
}

fn is_printed(s: &Study) -> bool {
    s.kind.form().is_some_and(|f| f.of.id == PRINTING.id)
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

impl TestStrip {
    fn strips(&self) -> Vec<Strip> {
        let second = self.other.map(|rose| Strip {
            along_y: !self.strip.along_y,
            rose,
            ..self.strip
        });
        std::iter::once(self.strip).chain(second).collect()
    }

    /// What the first body of the study is made of, as the study takes it.
    fn material(&self, cx: &Cx) -> Result<kangal_additive::Material, &'static str> {
        const NONE: &str = "err_ana_strip_material";
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let study = self.cases.chosen().and_then(|id| a.study(id));
        let study = study.ok_or("err_ana_no_printing_case")?;
        let source = cx.analysis.source.as_ref().ok_or(NONE)?;
        let own = match is_structure(a) {
            true => {
                let on = taking(a, source);
                let first = on.first();
                first.and_then(|t| material_of_body(a, study, source, t.entry))
            }
            false => material(a, study, source),
        };
        let own = own.filter(|m| m.young_modulus > 0.0).ok_or(NONE)?;
        let m: &Material = &own;
        let yields = study
            .kind
            .form()
            .is_some_and(|f| f.settings.is_on("yields"));
        Ok(kangal_additive::Material {
            young: m.young_modulus,
            poisson: m.poisson_ratio,
            yields: (yields && m.yield_strength > 0.0).then_some(m.yield_strength),
        })
    }

    fn find(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let m = self.material(cx)?;
        progress::computing(&cx.doc.state.name, tr(cx.options.language, FIND));
        self.found = match calibrate(&self.strips(), m, &progress::cancelled) {
            Err(StripError::Print(PrintError::Stopped)) => None,
            other => Some(other.map_err(|e| e.to_string())),
        };
        Ok(())
    }

    fn found_text(&self) -> String {
        match &self.found {
            Some(Ok(c)) => format!("{:.5} along x, {:.5} along y", c.strain[0], c.strain[1]),
            Some(Err(why)) => why.clone(),
            None => String::new(),
        }
    }

    /// How far the strain can be trusted.
    fn note_text(&self) -> String {
        let Some(Ok(c)) = &self.found else {
            return String::new();
        };
        let mut out = match c.sensitivity {
            s if !s.is_finite() => "All of the strip yields: a larger strain would bend it no \
                                    further, so its rise says nothing sure of the strain."
                .to_owned(),
            s if s > VAGUE => format!(
                "Much of the strip yields: a rise measured 1 % larger would give a strain {s:.0} % \
                 larger. The yield strength must be right."
            ),
            s => format!("A rise measured 1 % larger would give a strain {s:.1} % larger."),
        };
        out.push_str(
            " The strain belongs to the yield strength of the material: strips cannot tell the \
             two apart.",
        );
        out.push_str(&format!(
            " It also belongs to the cubes of {:.3} mm it was found with: give the printing study \
             cubes of that size.",
            c.cell
        ));
        if self.strip.legs == 0.0 {
            out.push_str(
                " Flat on its plate a strip hardly bends, so a small error of the measure counts \
                 much: print it on legs.",
            );
        }
        if self.other.is_none() {
            out.push_str(" With one strip both axes are taken alike.");
        }
        out
    }

    /// The chosen study with what was found.
    fn changed(&self, study: &Study) -> Option<StudyKind> {
        let Some(Ok(c)) = &self.found else {
            return None;
        };
        let own = study.kind.form()?;
        // Strips printed with all tracks along x tell the two of the tracks.
        let own = match own.settings.chosen("given") == "tracks" {
            true => own
                .with("along_track", c.strain[0])?
                .with("across_track", c.strain[1])?,
            false => own
                .with("given", 0.0)?
                .with("along_x", c.strain[0])?
                .with("along_y", c.strain[1])?,
        };
        Some(StudyKind::Form(own.with("found_cell", c.cell)?))
    }
}

impl Command for TestStrip {
    fn id(&self) -> &'static str {
        "ana_test_strip"
    }

    fn prompt(&self) -> &'static str {
        match &self.found {
            Some(Ok(_)) => "prompt_ana_test_strip_found",
            _ => "prompt_ana_test_strip",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.analysis().ok_or("err_ana_only")?;
        self.cases = Cases::of(cx, is_printed);
        self.cases.chosen().ok_or("err_ana_no_printing_case")?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        let axis = FieldValue::Choice {
            options: AXES,
            selected: usize::from(self.strip.along_y),
        };
        out.push(row(AXIS, axis));
        out.push(row(LONG, FieldValue::Length(self.strip.length)));
        out.push(row(WIDE, FieldValue::Length(self.strip.width)));
        out.push(row(HIGH, FieldValue::Length(self.strip.height)));
        out.push(row(LEGS, FieldValue::Length(self.strip.legs)));
        if self.strip.legs > 0.0 {
            out.push(row(LEG, FieldValue::Length(self.strip.leg)));
            out.push(row(GAP, FieldValue::Length(self.strip.gap)));
        }
        out.push(row(CUT, FieldValue::Length(self.strip.cut)));
        out.push(row(ROSE, FieldValue::Length(self.strip.rose)));
        out.push(row(TWO, FieldValue::Bool(self.other.is_some())));
        if let Some(rose) = self.other {
            out.push(row(OTHER, FieldValue::Length(rose)));
        }
        out.push(row(FIND, FieldValue::Button { enabled: true }));
        if self.found.is_some() {
            out.push(row(FOUND, FieldValue::Text));
        }
        if matches!(self.found, Some(Ok(_))) {
            out.push(row(NOTE, FieldValue::Text));
        }
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.cases.rows()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == CASES {
            self.cases.select(row);
            // Another study may have another material.
            self.found = None;
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let s = &mut self.strip;
        match (key, value) {
            (AXIS, FieldValue::Choice { selected, .. }) => s.along_y = selected == 1,
            (LONG, FieldValue::Length(v)) if v > 0.0 => s.length = v,
            (WIDE, FieldValue::Length(v)) if v > 0.0 => s.width = v,
            (HIGH, FieldValue::Length(v)) if v > 0.0 => s.height = v,
            (LEGS, FieldValue::Length(v)) if v >= 0.0 => s.legs = v,
            (LEG, FieldValue::Length(v)) if v > 0.0 => s.leg = v,
            (GAP, FieldValue::Length(v)) if v > 0.0 => s.gap = v,
            (CUT, FieldValue::Length(v)) if v > 0.0 => s.cut = v,
            (ROSE, FieldValue::Length(v)) if v > 0.0 => s.rose = v,
            (OTHER, FieldValue::Length(v)) if v > 0.0 => self.other = Some(v),
            (TWO, FieldValue::Bool(on)) => self.other = on.then_some(s.rose),
            _ => return,
        }
        self.found = None;
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            FOUND => self.found_text(),
            NOTE => self.note_text(),
            _ => String::new(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == FIND {
            self.find(cx)?;
        }
        Ok(Flow::Continue)
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match self.found {
            Some(Ok(_)) => Ok(()),
            _ => Err("err_ana_strip_first"),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        let id = self.cases.chosen().ok_or("err_ana_no_printing_case")?;
        let study = next.studies.iter_mut().find(|s| s.id == id);
        let study = study.ok_or("err_ana_no_printing_case")?;
        study.kind = self.changed(study).ok_or("err_ana_strip_first")?;
        write(cx, next);
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_strip_lies_across_the_first() {
        let mut own = TestStrip::default();
        assert_eq!(own.strips().len(), 1);
        own.set_field(TWO, FieldValue::Bool(true));
        own.set_field(OTHER, FieldValue::Length(0.7));
        let both = own.strips();
        assert!(!both[0].along_y && both[1].along_y);
        assert_eq!([both[0].rose, both[1].rose], [1.0, 0.7]);
        assert_eq!(own.ok_ready(), Some(Err("err_ana_strip_first")));
    }
}
