// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands that set an analysis up (docs/design/
//! analysis-document.md, "Commands"): New Analysis (which part or product,
//! and whether what touches is joined at once) and Material
//! (the part's, or one of the analysis' own). Mesh is in analysis_mesh.rs.

use crate::analysis_state::{current, current_mesh};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::commands::material::MaterialList;
use crate::product::Link;

pub(crate) const NO_ANALYSIS: &str = "err_ana_only";

const JOIN: &str = "f_ana_join";

/// New Analysis: the open parts and products, one of them chosen.
#[derive(Default)]
pub struct ChoosePart {
    parts: Vec<Link>,
    chosen: Option<String>,
    /// Look for connections when there are several bodies.
    join: bool,
    /// The bodies listed in the document chosen before the dialog.
    bodies: usize,
}

impl ChoosePart {
    fn row(&self) -> Option<usize> {
        let id = self.chosen.as_ref()?;
        self.parts.iter().position(|l| l.id == *id)
    }
}

impl Command for ChoosePart {
    fn id(&self) -> &'static str {
        "ana_part"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_part"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        self.chosen = a.document.as_ref().map(|l| l.id.clone());
        self.bodies = a.bodies.len();
        self.join = a.connections.is_empty();
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.parts.clone_from(&cx.analysis.open);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_ana_part",
            value: match self.parts.len() {
                0 => FieldValue::Info("ana_no_open_part"),
                rows => FieldValue::List {
                    rows,
                    selected: self.row(),
                },
            },
        }];
        if self.bodies > 1 {
            out.push(Field {
                key: "f_ana_body_count",
                value: FieldValue::Count(self.bodies),
            });
            out.push(Field {
                key: JOIN,
                value: FieldValue::Bool(self.join),
            });
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (JOIN, FieldValue::Bool(on)) = (key, value) {
            self.join = on;
        }
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.parts
            .iter()
            .map(|l| ListRow {
                key: "",
                items: Vec::new(),
                text: Some(l.name.clone()),
            })
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, _key: &str, row: Option<usize>) {
        if let Some(l) = row.and_then(|i| self.parts.get(i)) {
            self.chosen = Some(l.id.clone());
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let current = cx.doc.analysis().ok_or(NO_ANALYSIS)?.document.as_ref();
        // Nothing chosen: the analysis waits for its part, and says so.
        let Some(link) = self.row().map(|i| self.parts[i].clone()) else {
            return Ok(Flow::Finish);
        };
        if current.map(|l| &l.id) != Some(&link.id) {
            cx.doc.checkpoint();
            if let Some(a) = cx.doc.analysis_mut() {
                // Another part has other bodies and faces: what stands on
                // the old ones is reported lost, not dropped.
                a.document = Some(link);
                for m in &mut a.meshes {
                    m.body = None;
                }
            }
            // Its bodies are listed as soon as the workspace knows them.
            cx.analysis.adopt = true;
        } else if self.join && self.bodies > 1 {
            super::analysis_find::find_at_first(cx)?;
        }
        Ok(Flow::Finish)
    }
}

/// Makes `next` the analysis, as one undo step when it differs.
pub(crate) fn write(cx: &mut Cx, next: crate::analysis::Analysis) {
    if cx.doc.analysis() == Some(&next) {
        return;
    }
    cx.doc.checkpoint();
    if let Some(a) = cx.doc.analysis_mut() {
        *a = next;
    }
}

/// Material: the part's, or one of the analysis' own.
pub struct AnalysisMaterial {
    list: MaterialList,
    /// The name of the material the part gives the body.
    of_part: Option<String>,
    /// The temperature the values are taken at, °C.
    celsius: f64,
}

/// The temperature an analysis works at without one of its own, °C.
const ROOM: f64 = 20.0;

impl AnalysisMaterial {
    pub fn new(cx: &Cx) -> Self {
        let a = cx.doc.analysis();
        let study = a.and_then(|a| current(a, &cx.analysis));
        let own = a.zip(study).and_then(|(a, study)| a.material_of(study));
        let mut list = MaterialList::new(cx, own, "ana_material_of_part");
        if own.is_none() {
            list.choose_none();
        }
        let temperature = a.and_then(|a| a.temperature);
        list.show_at(temperature);
        let source = cx.analysis.source.as_ref();
        let body = a.and_then(|a| source?.solid(current_mesh(a, &cx.analysis).body));
        let body = body.map(|s| s.feature);
        AnalysisMaterial {
            list,
            celsius: temperature.unwrap_or(ROOM),
            of_part: source
                .and_then(|s| s.material(body?))
                .map(|m| m.name.clone()),
        }
    }
}

impl AnalysisMaterial {
    /// The temperature as the document keeps it.
    fn temperature(&self) -> Option<f64> {
        (self.celsius != ROOM).then_some(self.celsius)
    }
}

impl Command for AnalysisMaterial {
    fn id(&self) -> &'static str {
        "ana_material"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_material"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_ana_part_material",
            value: match &self.of_part {
                Some(_) => FieldValue::Text,
                None => FieldValue::Info("ana_no_material"),
            },
        }];
        out.push(Field {
            key: "f_ana_material_temperature",
            value: FieldValue::Number(self.celsius),
        });
        self.list.push_fields(&mut out);
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.list.list_rows(key)
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        self.list.select_row(key, row);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if let ("f_ana_material_temperature", FieldValue::Number(v)) = (key, value) {
            self.celsius = v;
            self.list.show_at(self.temperature());
        }
        self.list.set_family(&cx.library, key, &value);
    }

    fn live_text(&self, key: &str) -> bool {
        key == "f_mat_search"
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.list.set_text(&cx.library, key, text);
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        Ok(match self.list.press(cx, key) {
            true => Flow::Finish,
            false => Flow::Continue,
        })
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match &self.of_part {
            Some(name) if key == "f_ana_part_material" => name.clone(),
            _ => self.list.text(key),
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let row = self.list.row().ok_or("err_material_choose")?;
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let study = current(&next, &cx.analysis).ok_or("err_ana_no_study")?.id;
        if self.celsius <= -273.15 {
            return Err("err_ana_material_temperature");
        }
        next.set_material(study, row.cloned());
        next.temperature = self.temperature();
        if let Some(m) = row {
            cx.library.note_used(&m.name);
        }
        write(cx, next);
        Ok(Flow::Finish)
    }
}
