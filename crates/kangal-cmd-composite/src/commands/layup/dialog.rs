// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the Layup dialog.

use super::depth::{PLACES, RULE, ZEROS};
use super::{materials, numbers, plies, solid, zone_table, Active, LayupCommand};
use crate::body::{Detail, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Overlay, Pick,
    Request, SelFilter, SelItem, Sheet,
};
use crate::commands::{feature, own_body};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::i18n::{tr, Lang};
use crate::table::text_row;
use kangal_composite::Stack;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;

const SURFACE: &str = "f_layup_surface";
const FLIP: &str = "f_layup_flip";
const DIRECTION: &str = "f_layup_direction";
const FOLLOW: &str = "f_layup_follow";
const BY: &str = "f_layup_by";
const LAMINATE: &str = "f_layup_laminate";
const PLIES: &str = "f_layup_plies";
const ZONES: &str = "f_layup_zones";
const CONTOUR: &str = "f_layup_contour";
const CUT: &str = "f_layup_cut";
const CUT_ANGLES: &str = "f_layup_cut_angles";
const PROPOSE: &str = "f_layup_propose_cuts";
const ADVICE: &str = "f_layup_cut_advice";
const ADD: &str = "f_layup_add";
const OUT: &str = "f_layup_remove";
const UP: &str = "f_layup_up";
const DOWN: &str = "f_layup_down";
const MIRROR: &str = "f_layup_mirror";
const SLOPE: &str = "f_layup_slope";
const SIZE: &str = "f_layup_size";
const RULES: &str = "f_layup_rules";
const SOLID: &str = "f_layup_solid";
const BORDER: &str = "f_layup_border";
const JOINT: &str = "f_layup_joint";
const WIDTH: &str = "f_layup_joint_width";
const STAGGER: &str = "f_layup_stagger";
const CUT_ONLY: &str = "f_layup_cut_only";
const COUNTS: &str = "f_layup_counts";
const FIND: &str = "f_layup_find_order";
const STEP: &str = "f_layup_stair_step";
const STAIRS: &str = "f_layup_stairs";
const TABLE: &str = "f_layup_table";
const ADD_PLY: &str = "f_layup_table_add";
const OUT_PLY: &str = "f_layup_table_remove";
const UP_PLY: &str = "f_layup_table_up";
const DOWN_PLY: &str = "f_layup_table_down";
const SAVE_TABLE: &str = "f_layup_table_save";
const READ_TABLE: &str = "f_layup_table_read";
const BORDERS: &str = "f_layup_borders";
const KEEP: &str = "f_layup_keep";
const MARGIN: &str = "f_layup_keep_margin";
const IN_FIELDS: &str = "f_layup_in_fields";
const SEAMS: &str = "f_layup_seams";
const APART: &str = "f_layup_seams_apart";
const LEAST: &str = "f_layup_seams_least";
const PER_SEAM: &str = "f_layup_per_seam";
const STRIP: &str = "f_layup_strip";
const STRIP_FREE: &str = "f_layup_strip_free";
const NET: [&str; 2] = ["f_layup_net_first", "f_layup_net_second"];
const CELLS: &str = "f_layup_cells";
const SEAMS_SAID: &str = "f_layup_seams_said";
const NOTE: &str = "f_layup_note";
const MATERIAL: &str = "f_layup_material";
const LIBRARY: &str = "f_layup_library";
const TAKE: &str = "f_layup_take_library";
const VALUES: &str = "f_layup_values";
const COPY: &str = "f_layup_copy_material";

/// How the pieces of a ply meet.
const JOINTS: &[&str] = &["layup_joint_edge", "layup_joint_overlap", "layup_joint_gap"];
const WAYS: &[&str] = &[
    "layup_by_plies",
    "layup_by_zones",
    "layup_by_table",
    "layup_by_solid",
];

/// A step of stairs when none is typed, mm.
const STAIR: f64 = 5.0;
/// The overlap of the pieces for a roll: so many thicknesses of a ply, and at
/// least so wide.
const OVERLAP: [f64; 2] = [100.0, 20.0];

/// Width a joint starts with, mm: none, an overlap, a gap.
const USUAL: [f64; 3] = [0.0, 20.0, 1.0];

/// The width of a joint as the layup keeps it: of a gap below 0.
fn signed(joint: usize, width: f64) -> f64 {
    match joint {
        0 => 0.0,
        1 => width,
        _ => -width,
    }
}

impl LayupCommand {
    /// Is any ply cut into pieces?
    fn has_joints(&self) -> bool {
        let cut = |p: &crate::layup::PlyRow| p.cut.is_some() || !p.cut_angles.is_empty();
        let own = !self.by_zones && !self.by_solid;
        self.data.seams.is_some() || (own && self.data.plies.iter().any(cut))
    }

    fn stair_step(&self) -> f64 {
        if self.stair > 0.0 {
            self.stair
        } else {
            STAIR
        }
    }

    /// Divides plies for the roll or not; with an overlap when none is chosen.
    fn set_seams(&mut self, on: bool) {
        self.data.seams = on.then(|| self.data.seams.unwrap_or_default());
        if on && self.joint == 0 {
            let thick = self.data.materials.first().map_or(0.0, |m| m.thickness);
            (self.joint, self.data.joint) = (1, (OVERLAP[0] * thick).max(OVERLAP[1]));
        }
    }

    /// The table of plies with its buttons, and the borders of the zones.
    fn zone_rows(&self, out: &mut Vec<Field>) {
        let row = |key, value| Field { key, value };
        let button = |key, enabled| row(key, FieldValue::Button { enabled });
        if self.by_table {
            let (rows, selected) = (self.data.table.len(), self.ply);
            out.push(row(TABLE, FieldValue::Table { rows, selected }));
            out.push(button(ADD_PLY, true));
            out.push(button(OUT_PLY, selected.is_some()));
            out.push(button(UP_PLY, selected.is_some_and(|r| r + 1 < rows)));
            out.push(button(DOWN_PLY, selected.is_some_and(|r| r > 0)));
            out.push(button(SAVE_TABLE, rows > 0));
            out.push(button(READ_TABLE, true));
        }
        out.push(row(SLOPE, FieldValue::Number(self.data.slope)));
        let rows = zone_table::pairs(&self.data, self.ends()).len();
        if rows > 0 {
            let selected = None;
            out.push(row(BORDERS, FieldValue::Table { rows, selected }));
        }
    }

    /// The fields kept free and the seams for the roll.
    fn free_rows(&self, out: &mut Vec<Field>) {
        let row = |key, value| Field { key, value };
        out.push(self.slot_row(KEEP, 4, Active::Keep));
        if self.data.keep_free.is_some() {
            out.push(row(MARGIN, FieldValue::Length(self.data.keep_margin)));
            if !self.told[0].is_empty() {
                out.push(row(IN_FIELDS, FieldValue::Text));
            }
        }
        out.push(row(SEAMS, FieldValue::Bool(self.data.seams.is_some())));
        if let Some(rules) = &self.data.seams {
            out.push(row(APART, FieldValue::Length(rules.apart)));
            out.push(row(LEAST, FieldValue::Length(rules.least)));
            if self.data.materials.iter().any(|m| m.widths().len() > 1) {
                out.push(row(PER_SEAM, FieldValue::Length(rules.per_seam)));
            }
            if !self.told[1].is_empty() {
                out.push(row(SEAMS_SAID, FieldValue::Text));
            }
        }
    }

    /// Of the chosen zone: is it a strip, and how much of it stays free.
    fn strip_rows(&self, out: &mut Vec<Field>) {
        let row = |key, value| Field { key, value };
        let zone = self.row.and_then(|r| self.data.zones.get(r));
        let Some(zone) = zone.filter(|_| self.by_zones) else {
            return;
        };
        out.push(row(STRIP, FieldValue::Bool(zone.strip.is_some())));
        if let Some(free) = zone.strip {
            out.push(row(STRIP_FREE, FieldValue::Number(100.0 * free)));
        }
    }

    /// The curves whose cells become zones.
    fn net_rows(&self, out: &mut Vec<Field>) {
        for (k, key) in NET.into_iter().enumerate() {
            out.push(self.slot_row(key, 6 + k, Active::Net(k)));
        }
        let enabled = !self.data.net.is_empty();
        let value = FieldValue::Button { enabled };
        out.push(Field { key: CELLS, value });
    }

    /// A button of the table of plies.
    fn press_table(&mut self, cx: &mut Cx, key: &str) {
        match (key, self.ply) {
            (ADD_PLY, _) => {
                let angle = self.data.table.last().map_or(0.0, |r| r.angle);
                self.data.add_row(self.material, angle);
                self.ply = self.data.table.len().checked_sub(1);
            }
            (OUT_PLY, Some(row)) if row < self.data.table.len() => {
                self.data.table.remove(row);
                let last = self.data.table.len().checked_sub(1);
                self.ply = last.map(|l| row.min(l));
            }
            (UP_PLY, Some(row)) => self.ply = Some(plies::moved(&mut self.data.table, row, true)),
            (DOWN_PLY, Some(row)) => {
                self.ply = Some(plies::moved(&mut self.data.table, row, false));
            }
            (SAVE_TABLE, _) => {
                cx.file_request = Some(FileRequest::Export {
                    name: format!("{} ply table", cx.doc.state.name),
                    extension: "csv",
                    bytes: self.data.table_text().into_bytes(),
                });
            }
            (READ_TABLE, _) => {
                cx.file_request = Some(FileRequest::Text {
                    field: TABLE,
                    extensions: &["csv", "txt"],
                });
            }
            _ => {}
        }
    }

    fn table(&self) -> &'static str {
        match self.by_zones {
            true => ZONES,
            false => PLIES,
        }
    }

    fn slot_row(&self, key: &'static str, n: usize, active: Active) -> Field {
        Field {
            key,
            value: FieldValue::Slot {
                filled: self.filled[n],
                active: self.active == active,
            },
        }
    }

    fn take_out(&mut self, row: usize) {
        match self.by_zones {
            true => drop(self.data.remove_zone(row)),
            false => drop(self.data.plies.remove(row)),
        }
        self.choose(self.count().checked_sub(1).map(|last| row.min(last)));
    }

    pub(super) fn choose(&mut self, row: Option<usize>) {
        self.advice = None;
        self.row = row.filter(|r| *r < self.count());
        let none = self.row.is_none() || self.by_solid;
        let gone = none || (self.by_zones && self.active == Active::Cut);
        if gone && matches!(self.active, Active::Contour | Active::Cut) {
            self.active = Active::Surface;
        }
    }

    fn move_row(&mut self, row: usize, up: bool) {
        self.row = Some(match self.by_zones {
            true => {
                let to = if up { row + 1 } else { row.wrapping_sub(1) };
                let there = to < self.data.zones.len();
                if there {
                    self.data.swap_zones(row, to);
                }
                if there {
                    to
                } else {
                    row
                }
            }
            false => plies::moved(&mut self.data.plies, row, up),
        });
    }
}

impl Command for LayupCommand {
    fn id(&self) -> &'static str {
        "cmp_layup"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Surface => "prompt_layup_surface",
            Active::Direction => self.direction_asked().1,
            Active::Contour => "prompt_layup_contour",
            Active::Cut => "prompt_layup_cut",
            Active::Solid => "prompt_layup_fill",
            Active::Keep => "prompt_layup_keep",
            Active::Net(_) => "prompt_layup_net",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Direction => self.direction_asked().0,
                Active::Solid => SelFilter::BodyNode,
                _ => SelFilter::Wireframe,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let button = |key, enabled| row(key, FieldValue::Button { enabled });
        let (rows, selected) = (self.count(), self.row);
        let mut out = vec![
            self.slot_row(SURFACE, 0, Active::Surface),
            row(FLIP, FieldValue::Bool(self.data.flip)),
            row(
                FOLLOW,
                FieldValue::Choice {
                    options: ZEROS,
                    selected: self.zero(),
                },
            ),
            self.slot_row(DIRECTION, 1, Active::Direction),
            row(
                BY,
                FieldValue::Choice {
                    options: WAYS,
                    selected: match self.by_solid {
                        true => 3,
                        false => usize::from(self.by_zones) + usize::from(self.by_table),
                    },
                },
            ),
        ];
        if self.by_solid {
            out.push(self.slot_row(solid::SOLID, 5, Active::Solid));
            out.extend(solid::usual(&self.out_of));
            let notes = !self.findings().is_empty();
            let chosen = selected.filter(|r| *r < rows);
            out.extend(solid::result(self.laid(), chosen, notes));
        } else {
            if !self.by_zones {
                out.push(row(LAMINATE, FieldValue::Edit));
            }
            if !self.by_table {
                out.push(row(COUNTS, FieldValue::Edit));
                out.push(button(FIND, true));
            }
            out.push(row(self.table(), FieldValue::Table { rows, selected }));
            out.push(button(ADD, true));
            out.push(button(OUT, selected.is_some()));
            out.push(button(UP, selected.is_some_and(|r| r + 1 < rows)));
            out.push(button(DOWN, selected.is_some_and(|r| r > 0)));
            if !self.by_zones {
                out.push(button(MIRROR, rows > 0));
            }
        }
        if selected.is_some() && !self.by_solid {
            out.push(self.slot_row(CONTOUR, 2, Active::Contour));
            out.push(row(RULE, FieldValue::Edit));
            self.strip_rows(&mut out);
            if !self.by_zones {
                out.push(self.slot_row(CUT, 3, Active::Cut));
                out.push(row(CUT_ANGLES, FieldValue::Edit));
                out.push(button(PROPOSE, true));
                out.push(row(STEP, FieldValue::Length(self.stair_step())));
                out.push(button(STAIRS, true));
            }
            if self.advice.is_some() {
                out.push(row(ADVICE, FieldValue::Text));
            }
        }
        if self.by_solid {
            out.push(row(SLOPE, FieldValue::Number(self.data.slope)));
        } else if self.by_zones {
            self.zone_rows(&mut out);
        }
        out.extend(self.slant_row());
        if !self.said[0].is_empty() {
            out.extend([row(SIZE, FieldValue::Text), row(RULES, FieldValue::Text)]);
        }
        self.free_rows(&mut out);
        out.push(row(BORDER, FieldValue::Length(self.data.border)));
        if self.has_joints() {
            out.push(row(
                JOINT,
                FieldValue::Choice {
                    options: JOINTS,
                    selected: self.joint,
                },
            ));
            if self.joint != 0 {
                out.push(row(WIDTH, FieldValue::Length(self.data.joint.abs())));
            }
            out.push(row(STAGGER, FieldValue::Length(self.data.stagger)));
            if self.data.stagger > 0.0 {
                let value = FieldValue::Integer {
                    value: self.data.places as i64,
                    min: 2,
                    max: 50,
                };
                out.push(row(PLACES, value));
            }
        }
        if self.data.border != 0.0 || self.data.joint > 0.0 {
            out.push(row(CUT_ONLY, FieldValue::Text));
        }
        out.push(row(SOLID, FieldValue::Bool(self.data.solid)));
        out.extend(self.opened_row());
        out.extend(feature::note_row(NOTE, self.note()));
        let rows = self.data.materials.len();
        out.push(more_heading());
        if self.by_solid {
            out.extend(solid::rest(&self.out_of));
        }
        if self.by_zones {
            self.net_rows(&mut out);
        }
        out.push(row(
            MATERIAL,
            FieldValue::List {
                rows,
                selected: Some(self.material),
            },
        ));
        out.push(button(COPY, true));
        if !self.library.is_empty() {
            let (rows, selected) = (self.library.len(), Some(self.from));
            out.push(row(LIBRARY, FieldValue::List { rows, selected }));
            out.push(button(TAKE, true));
        }
        out.push(row(
            VALUES,
            FieldValue::Table {
                rows: self.sheet(VALUES).rows.len(),
                selected: None,
            },
        ));
        out.extend(self.more_rows());
        out
    }

    fn sheet(&self, key: &str) -> Sheet {
        match key {
            PLIES => plies::plies(&self.data, &self.format, self.lang),
            ZONES => plies::zones(&self.data, self.by_table, self.lang),
            TABLE => zone_table::table(&self.data, self.lang),
            BORDERS => zone_table::borders(&self.data, self.ends(), &self.format, self.lang),
            VALUES => materials::sheet(&self.data.materials, &self.format, self.lang),
            solid::FOUND => solid::sheet(self.laid(), &self.format, self.lang),
            _ => self.more_sheet(key),
        }
    }

    fn takes_number(&self, key: &str, cell: Option<(usize, usize)>) -> bool {
        key == BORDERS && cell.is_some_and(|c| c.1 == 3)
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        self.refused = None;
        match key {
            PLIES => plies::set_ply(&mut self.data, cell, text, &self.format)?,
            ZONES if self.by_table && cell.1 == 1 => return Err("err_cmp_cell"),
            ZONES => plies::set_zone(&mut self.data, cell, text)?,
            TABLE => zone_table::set_table(&mut self.data, cell, text)?,
            BORDERS => {
                let ends = self.ends().to_vec();
                zone_table::set_border(&mut self.data, &ends, cell, text, self.lang)?;
            }
            VALUES => {
                let own = &mut self.data.materials;
                materials::set(own, cell, text, &self.format, self.lang)?;
            }
            _ => self.set_more_cell(key, cell, text)?,
        }
        self.sync(cx);
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            MATERIAL => {
                let names = self.data.materials.iter().map(|m| m.name.clone());
                names.map(text_row).collect()
            }
            LIBRARY => self.library.iter().cloned().map(text_row).collect(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            PLIES | ZONES | solid::FOUND => self.choose(row),
            TABLE => self.ply = row.filter(|r| *r < self.data.table.len()),
            MATERIAL => self.material = row.unwrap_or(self.material),
            LIBRARY => self.from = row.unwrap_or(self.from),
            _ => {
                self.select_more(key, row);
                return;
            }
        }
        self.sync(cx);
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            LAMINATE => self.data.stack().written(self.material),
            SIZE => self.said[0].clone(),
            RULES => self.said[1].clone(),
            solid::ORDER => self.out_of.laminate.clone(),
            solid::FILLS => {
                let laid = self.laid();
                let told = laid.and_then(|l| l.source.as_ref().map(|s| (l, &s.told)));
                told.map_or_else(String::new, |(l, t)| solid::fills(l, t, &self.format, lang))
            }
            solid::FINDINGS => self.findings(),
            COUNTS if self.counts.is_empty() => numbers::written(&self.shown()),
            COUNTS => self.counts.clone(),
            IN_FIELDS => self.told[0].clone(),
            SEAMS_SAID => self.told[1].clone(),
            CUT_ONLY => tr(lang, "layup_cut_only").to_owned(),
            CUT_ANGLES => {
                let ply = self.row.and_then(|r| self.data.plies.get(r));
                ply.map_or_else(String::new, |p| plies::written(&p.cut_angles))
            }
            ADVICE => self.advice.map_or("", |k| tr(lang, k)).to_owned(),
            _ => (self.more_text(key, lang))
                .unwrap_or_else(|| feature::note_text(key, NOTE, self.note(), lang)),
        }
    }

    /// The written laminate puts new plies over the whole surface.
    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == CUT_ANGLES {
            (self.refused, self.advice) = (None, None);
            let angles = plies::angles(text)?;
            if let Some(ply) = self.chosen_ply() {
                ply.cut_angles = angles;
            }
            self.sync(cx);
            return Ok(());
        }
        if key == solid::ORDER {
            // Read as it will be, so that a slip is told at once.
            Stack::read_with(text, 0, &self.data.stacks).map_err(|_| "err_cmp_written")?;
            self.refused = None;
            self.out_of.laminate = text.trim().to_owned();
            self.sync(cx);
            return Ok(());
        }
        if key == COUNTS {
            numbers::read(text, 0)?;
            self.counts = text.trim().to_owned();
            return Ok(());
        }
        // A table read from a file.
        if key == TABLE {
            self.refused = None;
            let read = self.data.read_table(text);
            self.refused = read.err().map(|line| Failure {
                key: "err_layup_table_file",
                detail: Some(Detail::raw(line)),
            });
            self.ply = None;
            self.sync(cx);
            return Ok(());
        }
        if key != LAMINATE {
            self.refused = None;
            if self.set_more_text(key, text)? {
                self.sync(cx);
            }
            return Ok(());
        }
        if text.trim() == self.data.stack().written(self.material) {
            return Ok(());
        }
        self.refused = None;
        let read = Stack::read_with(text, self.material, &self.data.stacks);
        self.counts.clear();
        self.replace_plies(read.map_err(|_| "err_cmp_written")?);
        self.sync(cx);
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        (self.refused, self.advice) = (None, None);
        match (key, self.row) {
            (PROPOSE, _) => self.refused = self.propose(cx).err(),
            // The plies of a solid have no buttons.
            (ADD | OUT | UP | DOWN | MIRROR | FIND | STAIRS, _) if self.by_solid => {}
            (FIND, _) => self.refused = self.find_order().err(),
            (CELLS, _) if self.by_zones => self.refused = self.take_cells(cx).err(),
            (STAIRS, Some(row)) if !self.by_zones => {
                let step = self.stair_step();
                self.data.stairs(row, step);
            }
            (ADD_PLY | OUT_PLY | UP_PLY | DOWN_PLY | SAVE_TABLE | READ_TABLE, _) => {
                self.press_table(cx, key);
            }
            (ADD, _) if self.by_zones => {
                plies::add_zone(&mut self.data);
                self.row = self.count().checked_sub(1);
            }
            (ADD, _) => {
                let angle = self.data.plies.last().map_or(0.0, |p| p.angle);
                self.data.add(self.material, angle);
                self.row = self.count().checked_sub(1);
            }
            (OUT, Some(row)) => self.take_out(row),
            (UP, Some(row)) => self.move_row(row, true),
            (DOWN, Some(row)) => self.move_row(row, false),
            (MIRROR, _) => self.data.mirror(),
            (COPY, _) => {
                let mut own = self.data.materials[self.material].clone();
                let taken = |n: &str| self.data.materials.iter().any(|m| m.name == n);
                let mut names = (2..).map(|n| format!("{} ({n})", own.name));
                own.name = names.find(|n| !taken(n)).unwrap_or_default();
                self.data.materials.push(own);
                self.material = self.data.materials.len() - 1;
            }
            (TAKE, _) => {
                let name = self.library.get(self.from).ok_or("err_cmp_material")?;
                self.material = materials::take(&mut self.data.materials, &cx.library, name)?;
            }
            _ => self.press_more(cx, key)?,
        }
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let contour = self.contour().and_then(|c| c.clone());
        let cut = self.chosen_ply().and_then(|p| p.cut.clone());
        let body = self.out_of.solid.map(Reference::Plane);
        let refs = [
            self.data.surface.as_ref(),
            self.data.direction.as_ref(),
            contour.as_ref(),
            cut.as_ref(),
            self.data.keep_free.as_ref(),
            body.as_ref(),
            self.data.net.curves[0].as_ref(),
            self.data.net.curves[1].as_ref(),
        ];
        let filled: [Option<Pick>; 8] =
            refs.map(|r| r.map(|r| crate::transformation::pick_of(cx, r)));
        self.filled = filled;
        self.say(cx);
        self.update(cx);
        self.tell(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        if self.by_solid && solid::set(&mut self.out_of, key, &value) {
            return;
        }
        let active = match key {
            SURFACE => Active::Surface,
            DIRECTION => Active::Direction,
            CUT => Active::Cut,
            solid::SOLID => Active::Solid,
            KEEP => Active::Keep,
            _ if key == NET[0] => Active::Net(0),
            _ if key == NET[1] => Active::Net(1),
            _ => Active::Contour,
        };
        match (key, value) {
            (
                // Whatever box it is, `active` says so.
                _,
                FieldValue::Slot { filled, active: on },
            ) => {
                let old = std::mem::replace(&mut self.active, active);
                if filled.is_none() && active == Active::Solid {
                    self.out_of.solid = None;
                } else if filled.is_none() {
                    if let Some(slot) = self.slot() {
                        *slot = None;
                    }
                }
                if !on {
                    self.active = old;
                }
            }
            (FLIP, FieldValue::Bool(v)) => self.data.flip = v,
            (SOLID, FieldValue::Bool(v)) => self.data.solid = v,
            (SLOPE, FieldValue::Number(v)) => self.data.slope = v,
            (BORDER, FieldValue::Length(v)) => self.data.border = v,
            (STAGGER, FieldValue::Length(v)) => self.data.stagger = v,
            (MARGIN, FieldValue::Length(v)) => self.data.keep_margin = v,
            (STEP, FieldValue::Length(v)) => self.stair = v,
            (SEAMS, FieldValue::Bool(on)) => self.set_seams(on),
            (PER_SEAM, FieldValue::Length(v)) => {
                self.data.seams.iter_mut().for_each(|s| s.per_seam = v);
            }
            (STRIP, FieldValue::Bool(on)) => {
                if let Some(zone) = self.zone() {
                    zone.strip = on.then_some(0.0);
                }
            }
            (STRIP_FREE, FieldValue::Number(v)) => {
                if let Some(zone) = self.zone().filter(|z| z.strip.is_some()) {
                    zone.strip = Some(0.01 * v);
                }
            }
            (APART, FieldValue::Length(v)) => {
                self.data.seams.iter_mut().for_each(|s| s.apart = v);
            }
            (LEAST, FieldValue::Length(v)) => {
                self.data.seams.iter_mut().for_each(|s| s.least = v);
            }
            (WIDTH, FieldValue::Length(v)) => self.data.joint = signed(self.joint, v.abs()),
            (JOINT, FieldValue::Choice { selected, .. }) if selected < JOINTS.len() => {
                self.joint = selected;
                let width = match self.data.joint.abs() {
                    0.0 => USUAL[selected],
                    old => old,
                };
                self.data.joint = signed(selected, width);
            }
            (FOLLOW, FieldValue::Choice { selected, .. }) => self.set_zero(selected),
            (BY, FieldValue::Choice { selected, .. }) if selected < WAYS.len() => {
                self.go_by(selected);
            }
            (_, value) => self.set_more(key, &value),
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        self.pick_item(cx, item);
        let held = [&self.data.surface, &self.data.direction];
        let held = held.into_iter().flatten();
        cx.selection = held.filter_map(crate::transformation::item_of).collect();
        let body = self.out_of.solid.filter(|_| self.by_solid);
        cx.selection.extend(body.map(SelItem::Feature));
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    /// The preview is the whole changed body.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        own_body::body(cx, self.editing)
    }

    fn preview_solid(&self) -> Option<&Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    fn overlay(&self) -> Overlay {
        self.drawn()
    }

    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        self.data.surface.is_some() || self.data.direction.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        if !self.waits_for_itself(cx)? {
            self.outcome().ready()?;
        }
        let kind = FeatureKind::Layup(Box::new(self.made()));
        feature::commit(cx, self.editing, "Layup", kind);
        Ok(Flow::Finish)
    }
}
