// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mechanism Analysis: the degrees of freedom, the joints and what is
//! missing before the mechanism can be simulated (docs/design/
//! kinematics.md "Mechanism Analysis").

use super::{joint_in_use, joint_row, mechanism_in_use, motion_text, select};
use crate::asm_doubled::{of_joints, Doubled};
use crate::asm_flexible::AsBuilt;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::kinematics::analysis::{analyse, part_name, Analysis};
use crate::kinematics::machine::Machine;
use crate::kinematics::{JointId, MechanismId};

#[derive(Default)]
pub struct MechanismAnalysis {
    shown: Option<MechanismId>,
    /// Every mechanism of the product and its name.
    all: Vec<(MechanismId, String)>,
    fixed: Option<String>,
    joints: Vec<(JointId, ListRow)>,
    chosen: Option<usize>,
    report: Option<Analysis>,
    /// What the joints hold twice, with their names.
    doubled: Doubled,
    names: Vec<(JointId, String)>,
}

impl MechanismAnalysis {
    pub fn new() -> Self {
        Self::default()
    }

    /// The names of joints, in words.
    fn named(&self, ids: &[JointId]) -> String {
        let name = |id: &JointId| self.names.iter().find(|(k, _)| k == id);
        let names: Vec<&str> = (ids.iter().filter_map(name))
            .map(|(_, n)| n.as_str())
            .collect();
        names.join(", ")
    }

    fn read(&mut self, cx: &Cx) {
        let (Some(p), Some(built)) = (cx.doc.product(), AsBuilt::of(cx)) else {
            return;
        };
        self.all = p
            .mechanisms
            .iter()
            .map(|m| (m.id, m.name.clone()))
            .collect();
        let Some(m) = self.shown.and_then(|id| p.mechanism(id)) else {
            return;
        };
        let machine = Machine::new(p, &built, m);
        self.fixed = m.fixed.map(|c| part_name(p, &built, c));
        self.joints = m
            .joints
            .iter()
            .map(|j| {
                let command = machine.commands.iter().find(|c| c.joint == j.id);
                let more = match machine.broken.iter().find(|(id, _)| *id == j.id) {
                    Some((_, why)) => format!(": {}", tr(cx.options.language, why)),
                    None => command.map_or_else(String::new, |c| {
                        format!(" = {}", motion_text(cx, c.motion, c.value))
                    }),
                };
                (j.id, joint_row(p, &built, j, &more))
            })
            .collect();
        self.names = m.joints.iter().map(|j| (j.id, j.name.clone())).collect();
        self.doubled = of_joints(m, &machine);
        self.report = Some(analyse(p, &built, m, &machine));
        let at = joint_in_use(cx, m);
        self.chosen = self.joints.iter().position(|(id, _)| Some(*id) == at);
    }
}

impl Command for MechanismAnalysis {
    fn id(&self) -> &'static str {
        "kin_analysis"
    }

    fn prompt(&self) -> &'static str {
        "prompt_kin_analysis"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.shown = mechanism_in_use(cx);
        self.shown.ok_or("err_kin_no_mechanism")?;
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let mut out = vec![field(
            "f_kin_mechanism",
            FieldValue::List {
                rows: self.all.len(),
                selected: self.all.iter().position(|(id, _)| Some(*id) == self.shown),
            },
        )];
        let Some(r) = &self.report else { return out };
        out.push(field(
            "f_kin_ready",
            FieldValue::Info(if r.can_simulate() { "yes" } else { "no" }),
        ));
        out.push(field("f_kin_fixed", FieldValue::Text));
        out.push(field("f_kin_dof", FieldValue::Count(r.free)));
        out.push(field("f_kin_dof_commands", FieldValue::Count(r.left)));
        out.push(field(
            "f_kin_joints",
            FieldValue::List {
                rows: self.joints.len(),
                selected: self.chosen,
            },
        ));
        if !r.lacks.is_empty() {
            out.push(field(
                "f_kin_lacks",
                FieldValue::List {
                    rows: r.lacks.len(),
                    selected: None,
                },
            ));
        }
        if !self.doubled.spare.is_empty() {
            out.push(field(
                "f_kin_spare",
                FieldValue::List {
                    rows: self.doubled.spare.len(),
                    selected: None,
                },
            ));
        }
        if !self.doubled.partly.is_empty() {
            out.push(field("f_kin_partly", FieldValue::Text));
        }
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == "f_kin_partly" {
            return tr(lang, "kin_partly")
                .replacen("{}", &self.named(&self.doubled.partly), 1)
                .replacen("{}", &self.doubled.directions.to_string(), 1);
        }
        match &self.fixed {
            Some(name) => name.clone(),
            None => tr(lang, "kin_drive_none").to_owned(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            "f_kin_mechanism" => self
                .all
                .iter()
                .map(|(_, name)| ListRow {
                    key: "",
                    items: Vec::new(),
                    text: Some(name.clone()),
                })
                .collect(),
            "f_kin_joints" => self.joints.iter().map(|(_, r)| r.clone()).collect(),
            "f_kin_spare" => (self.doubled.spare.iter())
                .map(|(id, with)| {
                    let text = tr(Lang::En, "kin_spare_as")
                        .replacen("{}", &self.named(&[*id]), 1)
                        .replacen("{}", &self.named(with), 1);
                    ListRow {
                        key: "",
                        items: Vec::new(),
                        text: Some(text),
                    }
                })
                .collect(),
            "f_kin_lacks" => self.report.as_ref().map_or_else(Vec::new, |r| {
                r.lacks
                    .iter()
                    .map(|l| ListRow {
                        key: l.key,
                        items: Vec::new(),
                        text: l.about.clone(),
                    })
                    .collect()
            }),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        let Some(row) = row else { return };
        if key == "f_kin_mechanism" {
            if let Some((id, _)) = self.all.get(row) {
                self.shown = Some(*id);
                select(cx, *id);
                self.read(cx);
            }
        } else if key == "f_kin_spare" {
            if let Some((id, _)) = self.doubled.spare.get(row) {
                select(cx, *id);
                self.chosen = self.joints.iter().position(|(j, _)| j == id);
            }
        } else if key == "f_kin_joints" {
            if let Some((id, _)) = self.joints.get(row) {
                select(cx, *id);
                self.chosen = Some(row);
            }
        }
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
