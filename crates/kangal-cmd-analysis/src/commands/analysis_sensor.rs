// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sensor (docs/design/analysis-document.md, "Sensors"): a value of a study
//! watched in the tree. Definition changes what an existing one watches.

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use super::analysis_setup::write;
use crate::analysis::{ItemId, SensorKind};
use crate::analysis_sensors::value;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};

const WHAT: &str = "f_ana_sensor";

#[derive(Default)]
pub struct SensorSetup {
    editing: Option<ItemId>,
    cases: Cases,
    /// What the chosen study can watch, with the names shown.
    kinds: &'static [SensorKind],
    names: Vec<String>,
    kind: usize,
    now: String,
}

impl SensorSetup {
    /// Takes over what the chosen study offers, and the value now.
    fn read(&mut self, cx: &Cx) {
        let lang = cx.options.language;
        let study = (cx.doc.analysis()).and_then(|a| Some((a, a.study(self.cases.chosen()?)?)));
        let Some((a, study)) = study else { return };
        self.kinds = study.kind.sensors();
        self.names = (self.kinds.iter())
            .map(|k| tr(lang, k.key()).to_owned())
            .collect();
        self.kind = self.kind.min(self.kinds.len() - 1);
        self.now = value(
            a,
            study,
            &cx.analysis,
            self.kinds[self.kind],
            &cx.options.reading_format(),
        )
        .unwrap_or_else(|| tr(lang, "ana_sensor_no_value").to_owned());
    }
}

impl Command for SensorSetup {
    fn id(&self) -> &'static str {
        "ana_sensor"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_sensor"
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
        self.cases = Cases::of(cx, |_| true);
        if let Some(id) = cx.analysis.edit.take() {
            let found = a.studies.iter().find_map(|s| {
                let sensor = s.sensors.iter().find(|x| x.id == id)?;
                Some((s, sensor.what))
            });
            if let Some((study, what)) = found {
                self.editing = Some(id);
                self.cases.choose(study.id);
                let kinds = study.kind.sensors();
                self.kind = kinds.iter().position(|k| *k == what).unwrap_or(0);
            }
        }
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        if self.editing.is_none() {
            self.cases.push_field(&mut out);
        }
        out.push(Field {
            key: WHAT,
            value: FieldValue::List {
                rows: self.names.len(),
                selected: Some(self.kind),
            },
        });
        out.push(Field {
            key: "f_ana_sensor_now",
            value: FieldValue::Text,
        });
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == CASES {
            self.cases.rows()
        } else {
            self.names.iter().cloned().map(text_row).collect()
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (CASES, _) => self.cases.select(row),
            (WHAT, Some(i)) if i < self.kinds.len() => self.kind = i,
            _ => {}
        }
        self.read(cx);
    }

    fn text(&self, _key: &str, _lang: Lang) -> String {
        self.now.clone()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        let what = *self.kinds.get(self.kind).ok_or("err_ana_only")?;
        let study = self.cases.chosen().ok_or("err_ana_only")?;
        // The name says what is watched: another kind is a new name.
        let mut sensor = next.new_sensor(what);
        let Some(study) = next.study_mut(study) else {
            return Err("err_ana_only");
        };
        match self.editing {
            Some(id) => {
                let old = study.sensors.iter_mut().find(|s| s.id == id);
                match old {
                    Some(old) if old.what != what => {
                        sensor.id = id;
                        *old = sensor;
                    }
                    _ => return Ok(Flow::Finish),
                }
            }
            None => study.sensors.push(sensor),
        }
        write(cx, next);
        Ok(Flow::Finish)
    }
}
