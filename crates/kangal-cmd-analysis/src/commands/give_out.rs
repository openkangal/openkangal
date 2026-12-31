// SPDX-License-Identifier: AGPL-3.0-or-later
//! Give Out a Model (docs/design/exchanged-models.md, "Giving out"): writes a
//! Fast Warmth study as a package other programs run, by the open standard
//! for the exchange of models. It says for which systems it holds a library;
//! the front end asks where the file goes, as for every export.

use super::analysis_cases::{Cases, KEY as CASES};
use crate::analysis::{Analysis, FormCell, FormValues, Study, Values, FAST_WARMTH};
use crate::analysis_state::current_solution;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request,
};
use crate::i18n::{tr, Lang};
use kangal_packed::description::Version;
use kangal_packed::giving::{c_name, systems, Kit, Network, Warming, EXTENSION};

const FORM: &str = "f_ana_give_form";
const FORMS: &[&str] = &["ana_give_two", "ana_give_three"];
const NAME: &str = "f_ana_give_name";
const MOST: &str = "f_ana_give_most";
const SYSTEMS: &str = "f_ana_give_systems";
const SAID: &str = "f_ana_give_said";
const AUTHOR: &str = "f_ana_rep_author";
const TERMS: &str = "f_ana_give_terms";

/// The results of a Fast Warmth study that is up to date.
fn values<'a>(a: &Analysis, study: &'a Study, cx: &Cx) -> Option<&'a FormValues> {
    match &current_solution(a, study, &cx.analysis)?.values {
        Values::Form(v) if v.form == FAST_WARMTH.id => Some(v),
        _ => None,
    }
}

/// What is known of the model in the study chosen.
fn warming(study: &Study, v: &FormValues) -> Result<Warming, &'static str> {
    let number = |id: &str| v.numbers.get(id).and_then(|n| n.first()).copied();
    // Without it the resistances are for the run and not for a watt.
    let taught_at = number("power").filter(|p| *p > 0.0);
    let taught_at = taught_at.ok_or("err_ana_give_power")?;
    let error = number("error").ok_or("err_ana_give_power")?;
    let wished = study.kind.form().map(|f| f.settings.get("wished"));
    if !wished.is_some_and(|w| error <= w) {
        return Err("err_ana_give_error");
    }
    let run = v.charts.get("taught").and_then(|c| c.first());
    let (run, points) = run.ok_or("err_ana_give_power")?;
    let [Some([_, start]), Some([first, _]), Some([length, _])] =
        [points.first(), points.get(1), points.last()]
    else {
        return Err("err_ana_give_power");
    };
    let mut network = Network {
        start: *start,
        resistance: Vec::new(),
        time: Vec::new(),
    };
    for row in v.tables.get("network").into_iter().flatten() {
        if let [FormCell::Number(time), FormCell::Number(r), ..] = row[..] {
            network.time.push(time);
            network.resistance.push(r);
        }
    }
    let said: Vec<&str> = v.said.iter().map(|s| s.text.as_str()).collect();
    let text = format!(
        "Warmth of the warmest place of a part under any course of its power, learned from the \
         run {run} at {taught_at:.4} W over {length:.4} s. What happens within {first:.4} s of a \
         change of the power is a guess. {}",
        said.join(" ")
    );
    Ok(Warming {
        name: study.name.clone(),
        network,
        most_power: taught_at,
        text,
        author: String::new(),
        license: String::new(),
        tool: crate::version::display_name(),
        length: *length,
    })
}

#[derive(Default)]
pub struct GiveOut {
    cases: Cases,
    kit: Kit,
    three: bool,
    /// The model as it goes out, or why none does.
    model: Option<Result<Warming, &'static str>>,
    /// W; what the run had, for the text when more is asked for.
    taught_at: f64,
    author: String,
    terms: String,
}

impl GiveOut {
    fn version(&self) -> Version {
        match self.three {
            true => Version::Three,
            false => Version::Two,
        }
    }

    fn read(&mut self, cx: &Cx) {
        self.model = cx.doc.analysis().and_then(|a| {
            let study = a.study(self.cases.chosen()?)?;
            Some(warming(study, values(a, study, cx)?))
        });
        if let Some(Ok(m)) = &self.model {
            self.taught_at = m.most_power;
        }
    }

    fn model(&self) -> Option<&Warming> {
        self.model.as_ref()?.as_ref().ok()
    }

    /// The whole text that goes with the model.
    fn said(&self, m: &Warming) -> String {
        match m.most_power > self.taught_at {
            true => format!(
                "{} It is given out for up to {:.4} W, more than it was taught at.",
                m.text, m.most_power
            ),
            false => m.text.clone(),
        }
    }
}

impl Command for GiveOut {
    fn id(&self) -> &'static str {
        "ana_give_out"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_give_out"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        self.cases = Cases::of(cx, |s| values(a, s, cx).is_some());
        if self.cases.is_empty() {
            return Err("err_ana_give_none");
        }
        self.kit = Kit::at_hand();
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        let mut push = |key, value| out.push(Field { key, value });
        push(
            FORM,
            FieldValue::Choice {
                options: FORMS,
                selected: usize::from(self.three),
            },
        );
        push(SYSTEMS, FieldValue::Text);
        if let Some(m) = self.model() {
            push(NAME, FieldValue::Edit);
            push(MOST, FieldValue::Number(m.most_power));
        }
        push(SAID, FieldValue::Text);
        out.push(more_heading());
        let mut push = |key, value| out.push(Field { key, value });
        push(AUTHOR, FieldValue::Edit);
        push(TERMS, FieldValue::Edit);
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            AUTHOR => self.author.clone(),
            TERMS => self.terms.clone(),
            NAME => self.model().map_or_else(String::new, |m| m.name.clone()),
            SYSTEMS => match systems(&self.kit, self.version()) {
                none if none.is_empty() => tr(lang, "err_ana_give_no_library").to_owned(),
                all => all.join(", "),
            },
            SAID => match &self.model {
                Some(Ok(m)) => self.said(m),
                Some(Err(why)) => tr(lang, why).to_owned(),
                None => String::new(),
            },
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        match key {
            AUTHOR => text.clone_into(&mut self.author),
            TERMS => text.clone_into(&mut self.terms),
            NAME if text.is_empty() => return Err("err_ana_give_name"),
            NAME => {
                if let Some(Ok(m)) = &mut self.model {
                    text.clone_into(&mut m.name);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.cases.rows()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == CASES {
            self.cases.select(row);
            self.read(cx);
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (FORM, FieldValue::Choice { selected, .. }) => self.three = selected == 1,
            (MOST, FieldValue::Number(v)) if v.is_finite() && v > 0.0 => {
                if let Some(Ok(m)) = &mut self.model {
                    m.most_power = v;
                }
            }
            _ => {}
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let own = self.model.as_ref().ok_or("err_ana_give_none")?;
        let own = own.as_ref().map_err(|why| *why)?;
        if systems(&self.kit, self.version()).is_empty() {
            return Err("err_ana_give_no_library");
        }
        let model = Warming {
            text: self.said(own),
            author: self.author.clone(),
            license: self.terms.clone(),
            ..own.clone()
        };
        let bytes = model.packed(self.version(), &self.kit).map_err(|why| {
            log::warn!(target: "kangal_core::analysis", "no model given out: {why}");
            "err_ana_give_failed"
        })?;
        cx.file_request = Some(FileRequest::Export {
            name: c_name(&model.name),
            extension: EXTENSION,
            bytes,
        });
        Ok(Flow::Finish)
    }
}
