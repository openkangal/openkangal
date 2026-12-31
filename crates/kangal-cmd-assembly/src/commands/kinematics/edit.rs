// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edit Joint: the command of a joint with its limits, direction and law,
//! the limits of its other motions, its zero, and the ratio of a gear, a
//! rack or a cable (docs/design/kinematics.md "Commands of joints"). A
//! double-click on a joint in the tree opens it there.

use super::couple::{check_ratio, in_mesh, ratio_fields, set_ratio};
use super::joint::check_pitch;
use super::law_table;
use super::limits::Limits;
use super::on_curve::SLIPS;
use super::{joint_in_use, joint_row, mechanism_in_use, select};
use crate::asm_constraint::refresh;
use crate::asm_flexible::AsBuilt;
use crate::body::{Detail, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, Sheet};
use crate::commands::feature::{note_row, note_text};
use crate::i18n::Lang;
use crate::kinematics::machine::Machine;
use crate::kinematics::{command_law, Joint, JointId, JointKind, Mechanism};
use crate::law::LawExpr;
use crate::product::Placement;
use crate::units::NumberFormat;
use kangal_cmd_base::commands::pair_table;

/// The row that says what is wrong with a law.
const NOTE: &str = "f_kin_law_note";

#[derive(Default)]
pub struct EditJoint {
    /// The mechanism with the changes made so far.
    draft: Option<Mechanism>,
    rows: Vec<ListRow>,
    chosen: Option<usize>,
    /// The law of each joint as typed.
    laws: Vec<String>,
    /// The row chosen of the table of the chosen joint.
    row: Option<usize>,
    format: NumberFormat,
    lang: Lang,
    /// The joints whose values are to be 0 where they are now.
    zeroed: Vec<JointId>,
    fault: Option<Failure>,
}

/// The law typed for joint `j`; `None` for none.
fn law_of(cx: &Cx, j: &Joint, text: &str) -> Result<Option<LawExpr>, Failure> {
    let Some(drive) = j.command.filter(|_| !text.trim().is_empty()) else {
        return Ok(None);
    };
    let read = command_law::parse(&cx.doc, text, drive.motion);
    read.map(Some).map_err(|e| Failure {
        key: "err_formula",
        detail: Some(Detail::raw(e.text(Lang::En))),
    })
}

impl EditJoint {
    pub fn new() -> Self {
        Self::default()
    }

    fn joint(&self) -> Option<&Joint> {
        self.draft.as_ref()?.joints.get(self.chosen?)
    }

    /// The joints a table of the chosen one can go over.
    fn leads(&self) -> Vec<law_table::Lead> {
        let all = self.draft.as_ref().map(|m| &m.joints);
        let both = all.zip(self.joint());
        both.map_or_else(Vec::new, |(all, j)| law_table::leads(all, j))
    }

    fn joint_mut(&mut self) -> Option<&mut Joint> {
        self.draft.as_mut()?.joints.get_mut(self.chosen?)
    }

    /// The draft with its laws read and its ratios and zeros as the parts
    /// are now.
    fn finished(&mut self, cx: &Cx) -> Result<Mechanism, &'static str> {
        let mut draft = self.draft.clone().ok_or("err_kin_no_mechanism")?;
        for (j, text) in draft.joints.iter_mut().zip(&self.laws) {
            Limits::of(j).check()?;
            check_pitch(&j.kind)?;
            check_ratio(&j.kind)?;
            j.table = j.table.take().filter(|_| j.command.is_some());
            if let Some(table) = &j.table {
                table.check()?;
                j.law = None;
                continue;
            }
            j.law = match law_of(cx, j, text) {
                Ok(law) => law,
                Err(why) => {
                    self.fault = Some(why);
                    return Err("err_kin_law");
                }
            };
        }
        for j in &draft.joints {
            draft.lead_of(j)?;
        }
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let before = p.mechanism(draft.id).ok_or("err_kin_no_mechanism")?;
        for j in draft
            .joints
            .iter_mut()
            .filter(|j| self.zeroed.contains(&j.id))
        {
            let [a, b] = j.parts[..] else { continue };
            if let Some((a, b)) = p.world(a).zip(p.world(b)) {
                j.zero = Placement::from_transform(&b.then(&a.inverse()));
                j.turned = 0.0;
            }
        }
        // A gear with other wheels, or counted from elsewhere, meshes from
        // where the joints are: found without the couples, which would move
        // the parts to where they meshed before.
        let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
        let mut open = draft.clone();
        open.joints.retain(|j| j.kind.couples().is_none());
        let machine = Machine::new(p, &built, &open);
        let mut kinds = Vec::new();
        for (j, old) in draft.joints.iter().zip(&before.joints) {
            let couples = j.kind.couples();
            let zeroed = |id: &JointId| self.zeroed.contains(id);
            let moved = couples.is_some_and(|c| c.iter().any(zeroed))
                || j.wheels.iter().any(|w| zeroed(&w.joint));
            let anew = couples.is_some() && (moved || j.kind != old.kind);
            let kind = match anew {
                true => in_mesh(&machine, &draft, j.kind)?,
                false => j.kind,
            };
            // The other wheels of a belt mesh with its first one anew as well.
            let own = Joint::belt_of(kind, j.wheels.clone());
            kinds.push((
                kind,
                match anew {
                    true => machine.belt_phases(&draft, &own)?,
                    false => own.wheels,
                },
            ));
        }
        for (j, made) in draft.joints.iter_mut().zip(kinds) {
            (j.kind, j.wheels) = made;
        }
        Ok(draft)
    }
}

impl Command for EditJoint {
    fn id(&self) -> &'static str {
        "kin_joint_edit"
    }

    fn prompt(&self) -> &'static str {
        "prompt_kin_joint"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.format = cx.options.reading_format();
        self.lang = cx.options.language;
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sync(cx);
        let id = mechanism_in_use(cx);
        let (Some(p), Some(built)) = (cx.doc.product(), AsBuilt::of(cx)) else {
            return Err("err_asm_not_product");
        };
        let Some(m) = id.and_then(|id| p.mechanism(id)) else {
            return Ok(Flow::Continue);
        };
        let at = joint_in_use(cx, m);
        self.chosen = m.joints.iter().position(|j| Some(j.id) == at);
        self.rows = m
            .joints
            .iter()
            .map(|j| joint_row(p, &built, j, ""))
            .collect();
        let shown = |j: &Joint| {
            j.law
                .as_ref()
                .map_or_else(String::new, |l| l.shown(&cx.doc))
        };
        self.laws = m.joints.iter().map(shown).collect();
        self.draft = Some(m.clone());
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let mut out = vec![field(
            "f_kin_joint",
            FieldValue::List {
                rows: self.rows.len(),
                selected: self.chosen,
            },
        )];
        let Some(j) = self.joint() else { return out };
        out.extend(ratio_fields(&j.kind));
        if let JointKind::Rolling { slips } = j.kind {
            out.push(field(SLIPS, FieldValue::Bool(slips)));
        }
        if j.kind.motions().is_empty() {
            return out;
        }
        if let JointKind::Screw { pitch } = j.kind {
            out.push(field("f_kin_pitch", FieldValue::Length(pitch)));
        }
        out.extend(Limits::of(j).fields(&j.kind));
        if j.command.is_some() {
            let mut formula = vec![field("f_kin_law", FieldValue::Edit)];
            formula.extend(note_row(NOTE, self.fault.as_ref()));
            out.extend(law_table::fields(j, &self.leads(), self.row, formula));
        }
        out.push(field("f_kin_reversed", FieldValue::Bool(j.reversed)));
        // The length of a curve counts from its start.
        if !j.kind.on_curve() {
            out.push(field(
                "f_kin_zero",
                FieldValue::Button {
                    enabled: !self.zeroed.contains(&j.id),
                },
            ));
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            "f_kin_joint" => self.rows.clone(),
            law_table::LEAD => law_table::lead_rows(&self.leads()),
            _ => Vec::new(),
        }
    }

    fn sheet(&self, _key: &str) -> Sheet {
        let j = self.joint();
        j.map_or_else(Sheet::default, |j| {
            law_table::sheet(j, &self.format, self.lang)
        })
    }

    fn takes_number(&self, _key: &str, cell: Option<(usize, usize)>) -> bool {
        cell.is_some()
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        _key: &str,
        at: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        let f = self.format;
        if let Some(j) = self.joint_mut() {
            self.row = law_table::type_in(j, at, text, &f)?;
        }
        Ok(())
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, self.joint()) {
            (law_table::TABLE, Some(j)) => return law_table::lines(j, &self.format),
            (law_table::NOTE, Some(j)) => return law_table::note(j, &self.format, lang),
            _ => {}
        }
        if key == "f_kin_law" {
            let law = self.chosen.and_then(|i| self.laws.get(i));
            return law.cloned().unwrap_or_default();
        }
        note_text(key, NOTE, self.fault.as_ref(), lang)
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == law_table::TABLE {
            let f = self.format;
            self.row = None;
            return self
                .joint_mut()
                .map_or(Ok(()), |j| law_table::paste(j, text, &f));
        }
        let at = self.chosen.filter(|i| *i < self.laws.len());
        if let ("f_kin_law", Some(i)) = (key, at) {
            self.laws[i] = text.to_owned();
            self.fault = self.joint().and_then(|j| law_of(cx, j, text).err());
        }
        Ok(())
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == law_table::TABLE {
            self.row = row;
            return;
        }
        self.row = None;
        if key == law_table::LEAD {
            let leads = self.leads();
            if let Some(j) = self.joint_mut() {
                law_table::choose_lead(j, &leads, row);
            }
            return;
        }
        self.chosen = row.filter(|r| *r < self.rows.len());
        self.fault = None;
        if let Some(id) = self.joint().map(|j| j.id) {
            select(cx, id);
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let (chosen, leads) = (self.chosen, self.leads());
        let Some(j) = self.draft.as_mut().and_then(|m| m.joints.get_mut(chosen?)) else {
            return;
        };
        if law_table::set(j, &leads, key, &value) {
            self.row = None;
            return;
        }
        match (key, value) {
            ("f_kin_reversed", FieldValue::Bool(v)) => j.reversed = v,
            (SLIPS, FieldValue::Bool(slips)) => j.kind = JointKind::Rolling { slips },
            ("f_kin_pitch", FieldValue::Length(v)) => j.kind = JointKind::Screw { pitch: v },
            (_, value) if j.kind.couples().is_some() => set_ratio(&mut j.kind, key, &value),
            (_, value) => {
                let mut limits = Limits::of(j);
                let was = j.command.map(|d| d.motion);
                limits.set(&j.kind, key, &value);
                limits.write(j);
                // An angle is no length.
                if j.command.map(|d| d.motion) != was {
                    j.table = None;
                }
            }
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let id = self.joint().map(|j| j.id);
        if key == "f_kin_zero" {
            self.zeroed.extend(id);
        }
        let row = self.row;
        if let Some(t) = self.joint_mut().and_then(|j| j.table.as_mut()) {
            match key {
                law_table::ADD => self.row = Some(pair_table::add(&mut t.points)),
                law_table::REMOVE => {
                    pair_table::remove(&mut t.points, row);
                    self.row = None;
                }
                _ => {}
            }
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let draft = self.finished(cx)?;
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        if p.mechanism(draft.id) == Some(&draft) {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        if let Some(m) = cx.doc.product_mut().and_then(|p| p.mechanism_mut(draft.id)) {
            *m = draft;
        }
        refresh(cx);
        Ok(Flow::Finish)
    }
}
