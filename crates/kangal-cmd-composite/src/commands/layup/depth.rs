// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of the Layup dialog that most layups do without: 0 degrees round an
//! axis or turned by a table, stacks with names, edges by a rule, slanted edges
//! of cores, and the layup as a file of its own.

use super::{Active, LayupCommand};
use crate::body::{Detail, Failure};
use crate::command::{Cell, Cx, Field, FieldValue, FileRequest, SelFilter, Sheet, SheetRow};
use crate::i18n::{tr, Lang};
use crate::layup::{LayupFile, NamedStack, PlyKind, TurnRow, ZeroBy};
use crate::table::head;
use crate::units::{NumberFormat, Quantity as Q};
use kangal_composite::written::is_name;
use kangal_composite::Stack;

pub(super) const RULE: &str = "f_layup_rule";
const TURNS: &str = "f_layup_turns";
const ADD_TURN: &str = "f_layup_add_turn";
const OUT_TURN: &str = "f_layup_remove_turn";
const STACKS: &str = "f_layup_stacks";
const ADD_STACK: &str = "f_layup_add_stack";
const OUT_STACK: &str = "f_layup_remove_stack";
const SLANT: &str = "f_layup_slant";
pub(super) const PLACES: &str = "f_layup_places";
const SAVE: &str = "f_layup_save_file";
const OPEN: &str = "f_layup_open_file";
const FILE: &str = "f_layup_file";
const OPENED: &str = "f_layup_opened";

const EXTENSION: &str = "json";

/// What 0 degrees is, in the order it is offered.
pub(super) const ZEROS: &[&str] = &[
    "layup_one_direction",
    "layup_along_curve",
    "layup_round_axis",
    "layup_from_axis",
];

impl LayupCommand {
    pub(super) fn zero(&self) -> usize {
        match (self.data.zero, self.data.follow) {
            (ZeroBy::Round, _) => 2,
            (ZeroBy::Radial, _) => 3,
            (ZeroBy::Direction, follow) => usize::from(follow),
        }
    }

    /// What is picked for one kind of direction does not fit another.
    pub(super) fn set_zero(&mut self, kind: usize) {
        if kind == self.zero() || kind >= ZEROS.len() {
            return;
        }
        self.data.follow = kind == 1;
        self.data.zero = match kind {
            2 => ZeroBy::Round,
            3 => ZeroBy::Radial,
            _ => ZeroBy::Direction,
        };
        self.data.direction = None;
        self.active = Active::Direction;
    }

    /// What the box of the direction takes, and what it asks for.
    pub(super) fn direction_asked(&self) -> (SelFilter, &'static str) {
        match self.zero() {
            1 => (SelFilter::Wireframe, "prompt_layup_follow"),
            2 => (SelFilter::Axis, "prompt_layup_round"),
            3 => (SelFilter::RotationElement, "prompt_layup_from"),
            _ => (SelFilter::Direction, "prompt_layup_direction"),
        }
    }

    /// The rule of the chosen ply or zone.
    pub(super) fn rule(&mut self) -> Option<&mut Option<String>> {
        let row = self.row.filter(|_| !self.by_solid)?;
        match self.by_zones {
            true => self.data.zones.get_mut(row).map(|z| &mut z.rule),
            false => self.data.plies.get_mut(row).map(|p| &mut p.rule),
        }
    }

    fn rule_text(&self) -> String {
        let rule = self.row.and_then(|row| match self.by_zones {
            true => self.data.zones.get(row)?.rule.clone(),
            false => self.data.plies.get(row)?.rule.clone(),
        });
        rule.unwrap_or_default()
    }

    fn has_core(&self) -> bool {
        let core = |n: usize| {
            let own = self.data.materials.get(n);
            own.is_some_and(|m| m.kind == PlyKind::Core)
        };
        let of = |text: &str| Stack::read_with(text, 0, &self.data.stacks).unwrap_or_default();
        match self.by_zones {
            _ if self.by_solid => false,
            true if self.by_table => self.data.table.iter().any(|r| core(r.material)),
            true => (self.data.zones.iter())
                .any(|z| of(&z.laminate).layers.iter().any(|l| core(l.material))),
            false => self.data.plies.iter().any(|p| core(p.material)),
        }
    }

    /// The slant shows once there is a core.
    pub(super) fn slant_row(&self) -> Option<Field> {
        let value = FieldValue::Number(self.data.slant);
        let shown = self.has_core() || self.data.slant != 0.0;
        shown.then_some(Field { key: SLANT, value })
    }

    /// Those that are folded.
    pub(super) fn more_rows(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let button = |key, enabled| row(key, FieldValue::Button { enabled });
        let table = |key, rows, selected| row(key, FieldValue::Table { rows, selected });
        let mut out = Vec::new();
        let stacks = self.data.stacks.len();
        if stacks > 0 {
            out.push(table(STACKS, stacks, self.stack));
        }
        out.push(button(ADD_STACK, true));
        if stacks > 0 {
            out.push(button(OUT_STACK, self.stack.is_some()));
        }
        let turns = self.data.turns.len();
        if turns > 0 {
            out.push(table(TURNS, turns, self.turn));
        }
        out.push(button(ADD_TURN, true));
        if turns > 0 {
            out.push(button(OUT_TURN, self.turn.is_some()));
        }
        let laid = self.computed.as_ref().is_some_and(|c| c.laid.is_some());
        out.push(button(SAVE, laid));
        out.push(button(OPEN, true));
        out
    }

    /// After a file: the rows that wait for their curves.
    pub(super) fn opened_row(&self) -> Option<Field> {
        let value = FieldValue::Text;
        (!self.opened.is_empty()).then_some(Field { key: OPENED, value })
    }

    pub(super) fn more_sheet(&self, key: &str) -> Sheet {
        let (f, lang) = (&self.format, self.lang);
        let word = |k| tr(lang, k).to_owned();
        let typed = |t: String| Cell::typed(t, true);
        match key {
            STACKS => Sheet {
                columns: ["cmp_col_name", "cmp_col_laminate"].map(word).to_vec(),
                rows: (self.data.stacks.iter())
                    .map(|s| SheetRow::of(vec![typed(s.name.clone()), typed(s.laminate.clone())]))
                    .collect(),
            },
            TURNS => {
                let mut columns: Vec<String> =
                    ["X", "Y", "Z"].map(|k| head(k, f, Q::Length)).to_vec();
                columns.push(word("cmp_col_turned"));
                let row = |t: &TurnRow| {
                    let mut own = t.at.map(|v| typed(f.number(Q::Length, v))).to_vec();
                    own.push(typed(t.angle.to_string()));
                    SheetRow::of(own)
                };
                Sheet {
                    columns,
                    rows: self.data.turns.iter().map(row).collect(),
                }
            }
            _ => Sheet::default(),
        }
    }

    pub(super) fn set_more_cell(
        &mut self,
        key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        match key {
            STACKS => set_stack(&mut self.data.stacks, cell, text),
            TURNS => set_turn(&mut self.data.turns, cell, text, &self.format),
            _ => Err("err_cmp_cell"),
        }
    }

    pub(super) fn select_more(&mut self, key: &str, row: Option<usize>) {
        match key {
            STACKS => self.stack = row,
            TURNS => self.turn = row,
            _ => {}
        }
    }

    pub(super) fn more_text(&self, key: &str, lang: Lang) -> Option<String> {
        Some(match key {
            RULE => self.rule_text(),
            OPENED => tr(lang, "layup_opened").replacen("{}", &self.opened.join(", "), 1),
            _ => return None,
        })
    }

    /// Was it one of these rows?
    pub(super) fn set_more_text(&mut self, key: &str, text: &str) -> Result<bool, &'static str> {
        match key {
            RULE => {
                let text = text.trim();
                if !text.is_empty() {
                    if let Err(e) = kangal_layup::Rule::read(text) {
                        self.refused = Some(Failure {
                            key: "err_layup_rule",
                            detail: Some(Detail::raw(e.to_string())),
                        });
                        return Err("err_layup_rule");
                    }
                }
                if let Some(rule) = self.rule() {
                    *rule = (!text.is_empty()).then(|| text.to_owned());
                }
                // It says where the ply lies in place of the contour.
                if !text.is_empty() {
                    if let Some(contour) = self.contour() {
                        *contour = None;
                    }
                    if let Some(zone) = self.zone() {
                        zone.cell = None;
                    }
                }
            }
            FILE => self.open(text)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn open(&mut self, text: &str) -> Result<(), &'static str> {
        let file = LayupFile::from_text(text).map_err(|why| {
            self.refused = Some(Failure {
                key: "err_layup_file",
                detail: Some(Detail::raw(why.0)),
            });
            "err_layup_file"
        })?;
        self.opened = file.into_layup(&mut self.data);
        self.by_zones = !self.data.zones.is_empty();
        (self.by_solid, self.by_table) = (false, !self.data.table.is_empty());
        self.ply = None;
        (self.material, self.stack, self.turn) = (0, None, None);
        self.choose(None);
        Ok(())
    }

    pub(super) fn press_more(&mut self, cx: &mut Cx, key: &str) -> Result<(), &'static str> {
        match key {
            ADD_STACK => {
                let taken = |n: &String| self.data.stacks.iter().any(|s| s.name == *n);
                let mut names = (self.data.stacks.len() + 1..).map(|n| format!("stack{n}"));
                let laminate = match self.data.plies.is_empty() {
                    true => "[45/-45]".to_owned(),
                    false => self.data.stack().written(0),
                };
                let name = names.find(|n| !taken(n)).unwrap_or_default();
                self.data.stacks.push(NamedStack { name, laminate });
                self.stack = Some(self.data.stacks.len() - 1);
            }
            OUT_STACK => {
                let row = self.stack.filter(|r| *r < self.data.stacks.len());
                self.data.stacks.remove(row.ok_or("err_cmp_cell")?);
                self.stack = None;
            }
            ADD_TURN => {
                let last = self.data.turns.last().copied().unwrap_or_default();
                self.data.turns.push(last);
                self.turn = Some(self.data.turns.len() - 1);
            }
            OUT_TURN => {
                let row = self.turn.filter(|r| *r < self.data.turns.len());
                self.data.turns.remove(row.ok_or("err_cmp_cell")?);
                self.turn = None;
            }
            SAVE => {
                self.check()?;
                let laid = self.computed.as_ref().and_then(|c| c.laid.as_ref());
                let file = LayupFile::of(&self.made(), laid.ok_or("err_layup")?);
                cx.file_request = Some(FileRequest::Export {
                    name: format!("{} layup", cx.doc.state.name),
                    extension: EXTENSION,
                    bytes: file.to_text().into_bytes(),
                });
            }
            OPEN => {
                cx.file_request = Some(FileRequest::Text {
                    field: FILE,
                    extensions: &[EXTENSION],
                });
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn set_more(&mut self, key: &str, value: &FieldValue) {
        match (key, value) {
            (SLANT, FieldValue::Number(v)) => self.data.slant = *v,
            (PLACES, FieldValue::Integer { value, .. }) => {
                self.data.places = usize::try_from(*value).unwrap_or(0);
            }
            _ => {}
        }
    }
}

fn set_stack(
    stacks: &mut [NamedStack],
    (row, column): (usize, usize),
    text: &str,
) -> Result<(), &'static str> {
    let text = text.trim();
    let used = stacks.iter().enumerate();
    let mut used = used.filter(|(n, _)| *n != row).map(|(_, s)| &s.name);
    match column {
        0 if !is_name(text) || used.any(|n| n == text) => return Err("err_cmp_stack_name"),
        0 | 1 => {}
        _ => return Err("err_cmp_cell"),
    }
    let mut new = stacks.to_vec();
    let own = new.get_mut(row).ok_or("err_cmp_cell")?;
    match column {
        0 => own.name = text.to_owned(),
        _ => own.laminate = text.to_owned(),
    }
    // Neither a slip of the pen nor a stack that is a part of itself.
    if column == 1 {
        Stack::read_with(&format!("[{}]", new[row].name), 0, &new)
            .map_err(|_| "err_cmp_written")?;
    }
    stacks.clone_from_slice(&new);
    Ok(())
}

fn set_turn(
    turns: &mut [TurnRow],
    (row, column): (usize, usize),
    text: &str,
    f: &NumberFormat,
) -> Result<(), &'static str> {
    let own = turns.get_mut(row).ok_or("err_cmp_cell")?;
    if column == 3 {
        let angle = text.trim().trim_end_matches('°').parse::<f64>().ok();
        own.angle = angle.filter(|a| a.is_finite()).ok_or("err_cmp_number")?;
        return Ok(());
    }
    let at = own.at.get_mut(column).ok_or("err_cmp_cell")?;
    let v = f.parse_quantity_over(Q::Length, text, *at);
    *at = v.map_err(|_| "err_cmp_number")?;
    Ok(())
}
