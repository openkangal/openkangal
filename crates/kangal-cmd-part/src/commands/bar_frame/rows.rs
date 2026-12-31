// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Frame dialog shows.

use super::{label, Active, BarFrameCommand, CORNERS};
use crate::command::{more_heading, Field, FieldValue, ListRow, Pick};
use crate::doc::FeatureId;
use crate::frame::{CornerKind, OnLine, OwnSection, Plate, PlateKind, Profile, Section};
use crate::i18n::{tr, Lang};
use crate::intern;
use crate::standard_part::library::catalogue;
use crate::units::Quantity as Q;

pub(super) const NOTE: &str = "f_frame_state";
pub(super) const LINES: &str = "f_frame_lines";
pub(super) const SINGLE: &str = "f_frame_single";
pub(super) const FROM: &str = "f_frame_from";
pub(super) const FAMILY: &str = "f_frame_family";
pub(super) const SIZE: &str = "f_frame_size";
pub(super) const SKETCH: &str = "f_frame_sketch";
pub(super) const AT: &str = "f_frame_at";
pub(super) const OFFSET_X: &str = "f_frame_offset_x";
pub(super) const OFFSET_Y: &str = "f_frame_offset_y";
pub(super) const TURN: &str = "f_frame_turn";
pub(super) const MIRRORED: &str = "f_frame_mirrored";
pub(super) const TWO: &str = "f_frame_two";
pub(super) const MORE: &str = "f_frame_more";
pub(super) const GAP: &str = "f_frame_gap";
pub(super) const BARS: &str = "f_frame_bars";
pub(super) const OWN: &str = "f_frame_own";
pub(super) const CORNER_LIST: &str = "f_frame_corners";
pub(super) const CORNER_KIND: &str = "f_frame_corner_kind";
pub(super) const CORNER_NEXT: &str = "f_frame_corner_next";
pub(super) const PLATES: &str = "f_frame_plates";
pub(super) const PLATE_ADD: &str = "f_frame_plate_add";
pub(super) const PLATE_REMOVE: &str = "f_frame_plate_remove";
pub(super) const PLATE_KIND: &str = "f_frame_plate_kind";
pub(super) const PLATE_BAR: &str = "f_frame_plate_bar";
pub(super) const PLATE_END: &str = "f_frame_plate_end";
pub(super) const PLATE_OTHER: &str = "f_frame_plate_other";
pub(super) const PLATE_THICKNESS: &str = "f_frame_plate_thickness";
pub(super) const PLATE_ROOM: &str = "f_frame_plate_room";
pub(super) const PLATE_BORDER: &str = "f_frame_plate_border";
pub(super) const PLATE_HOLE: &str = "f_frame_plate_hole";
pub(super) const PLATE_EDGE: &str = "f_frame_plate_edge";
pub(super) const PLATE_LEG1: &str = "f_frame_plate_leg1";
pub(super) const PLATE_LEG2: &str = "f_frame_plate_leg2";
pub(super) const PLATE_CLEAR: &str = "f_frame_plate_clear";
pub(super) const UP: &str = "f_frame_up";
pub(super) const FLAT: &str = "f_frame_flat";
pub(super) const PARTED: &str = "f_frame_parted";

const FROMS: &[&str] = &["frame_from_library", "frame_from_sketch"];
const KINDS: &[&str] = &["frame_mitre", "frame_in_turn"];
const CORNER_KINDS: &[&str] = &["frame_as_frame", "frame_mitre", "frame_in_turn"];
const PLATE_KINDS: &[&str] = &[
    "frame_plate_cap",
    "frame_plate_inside",
    "frame_plate_foot",
    "frame_plate_gusset",
];
const ENDS: &[&str] = &["frame_end_begin", "frame_end_end"];

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn choice(options: &'static [&'static str], selected: usize) -> FieldValue {
    FieldValue::Choice { options, selected }
}

pub(super) fn kind_index(kind: CornerKind) -> usize {
    CORNERS.iter().position(|k| *k == kind).unwrap_or(0)
}

pub(super) fn plate_index(kind: &PlateKind) -> usize {
    match kind {
        PlateKind::Cap => 0,
        PlateKind::Inside { .. } => 1,
        PlateKind::Foot { .. } => 2,
        PlateKind::Gusset { .. } => 3,
    }
}

pub(super) fn help(key: &str, lang: Lang) -> String {
    let help = match key {
        SINGLE => "f_frame_single_help",
        TWO | MORE => "f_frame_two_help",
        GAP => "f_frame_gap_help",
        OWN => "f_frame_own_help",
        CORNER_NEXT => "f_frame_corner_next_help",
        UP => "f_frame_up_help",
        FLAT => "f_frame_flat_help",
        PARTED => "f_frame_parted_help",
        PLATE_LEG2 => "f_frame_plate_leg2_help",
        _ => return String::new(),
    };
    tr(lang, help).to_owned()
}

impl BarFrameCommand {
    /// The section of the chosen bar, when it has one of its own.
    pub(super) fn own_section(&self) -> Option<&OwnSection> {
        let bar = self.bar.as_ref()?;
        self.data.others.iter().find(|o| o.bar == *bar)
    }

    /// The section the rows show and change.
    pub(super) fn section(&self) -> &Section {
        self.own_section()
            .map_or(&self.data.section, |o| &o.section)
    }

    /// The nodes where at least two bars meet, one of them with its end.
    pub(super) fn meeting(&self) -> Vec<usize> {
        let Some(made) = self.made() else {
            return Vec::new();
        };
        let layout = &made.layout;
        let all = 0..layout.nodes.len();
        all.filter(|n| {
            let ending = layout.ending(*n).len();
            ending > 0 && ending + layout.passing[*n].len() > 1
        })
        .collect()
    }

    /// The keys of the bars in the order of the list.
    pub(super) fn bar_keys(&self) -> Vec<Vec<u32>> {
        let bars = self.made().map(|m| &m.layout.bars[..]);
        bars.unwrap_or_default()
            .iter()
            .map(|b| b.key.clone())
            .collect()
    }

    fn slot(&self, filled: Option<Pick>, box_: Active) -> FieldValue {
        FieldValue::Slot {
            filled,
            active: self.active == box_,
        }
    }

    pub(super) fn shown(&self) -> Vec<Field> {
        let data = &self.data;
        let lines = data.lines.len();
        let mut rows = vec![
            row(
                LINES,
                self.slot((lines > 0).then_some(Pick::Several(lines)), Active::Lines),
            ),
            row(SINGLE, FieldValue::Bool(self.single)),
        ];
        let bars = self.bar_keys();
        if !bars.is_empty() {
            let selected = bars.iter().position(|b| self.bar.as_ref() == Some(b));
            let list = FieldValue::List {
                rows: bars.len(),
                selected,
            };
            rows.push(row(BARS, list));
            if selected.is_some() {
                rows.push(row(OWN, FieldValue::Bool(self.own_section().is_some())));
            }
        }
        self.profile_rows(&mut rows);
        rows.extend([
            row(TWO, choice(KINDS, kind_index(data.two))),
            row(MORE, choice(KINDS, kind_index(data.more))),
            row(GAP, FieldValue::Length(data.gap)),
        ]);
        rows.extend(super::feature::note_row(NOTE, self.failure()));
        self.corner_rows(&mut rows);
        self.plate_rows(&mut rows, &bars);
        rows.push(more_heading());
        rows.extend([
            row(UP, self.slot(self.up, Active::Up)),
            row(FLAT, FieldValue::Bool(data.flat)),
            row(PARTED, FieldValue::Bool(data.parted)),
        ]);
        rows
    }

    fn profile_rows(&self, rows: &mut Vec<Field>) {
        let section = self.section();
        match &section.profile {
            Profile::Library(own) => {
                rows.push(row(FROM, choice(FROMS, 0)));
                let families: Vec<_> = catalogue::profiles().collect();
                let at = families.iter().position(|f| f.about().id == own.family);
                let names = families.iter().map(|f| f.about().name).collect();
                rows.push(row(FAMILY, choice(intern::list(names), at.unwrap_or(0))));
                if let Some(family) = at.map(|i| families[i]) {
                    let sizes = family.sizes();
                    let size = sizes.iter().position(|s| *s == own.size).unwrap_or(0);
                    rows.push(row(SIZE, choice(intern::list(sizes), size)));
                }
            }
            Profile::Drawn(_) => {
                rows.push(row(FROM, choice(FROMS, 1)));
                rows.push(row(SKETCH, self.slot(self.sketch, Active::Sketch)));
            }
        }
        let at = OnLine::ALL.iter().position(|a| *a == section.at);
        rows.extend([
            row(AT, choice(OnLine::KEYS, at.unwrap_or(0))),
            row(OFFSET_X, FieldValue::Length(section.offset[0])),
            row(OFFSET_Y, FieldValue::Length(section.offset[1])),
            row(TURN, FieldValue::Angle(section.turn)),
            row(MIRRORED, FieldValue::Bool(section.mirrored)),
        ]);
    }

    fn corner_rows(&self, rows: &mut Vec<Field>) {
        let nodes = self.meeting();
        if nodes.is_empty() {
            return;
        }
        let selected = nodes.iter().position(|n| self.corner == Some(*n));
        let list = FieldValue::List {
            rows: nodes.len(),
            selected,
        };
        rows.push(row(CORNER_LIST, list));
        if selected.is_none() {
            return;
        }
        let own = self.corner_rule().map(|c| 1 + kind_index(c.kind));
        rows.push(row(CORNER_KIND, choice(CORNER_KINDS, own.unwrap_or(0))));
        if self.corner_kind() == Some(CornerKind::InTurn) {
            rows.push(row(CORNER_NEXT, FieldValue::Button { enabled: true }));
        }
    }

    fn plate_rows(&self, rows: &mut Vec<Field>, bars: &[Vec<u32>]) {
        if bars.is_empty() {
            return;
        }
        let plates = &self.data.plates;
        let chosen = plates.iter().position(|p| self.plate == Some(p.id));
        if !plates.is_empty() {
            let list = FieldValue::List {
                rows: plates.len(),
                selected: chosen,
            };
            rows.push(row(PLATES, list));
        }
        rows.push(row(PLATE_ADD, FieldValue::Button { enabled: true }));
        let Some(plate) = chosen.map(|i| &plates[i]) else {
            return;
        };
        let names = intern::list(bars.iter().map(|b| intern::text(&label(b))).collect());
        let place = |key: &Vec<u32>| bars.iter().position(|b| b == key).unwrap_or(0);
        rows.extend([
            row(PLATE_KIND, choice(PLATE_KINDS, plate_index(&plate.kind))),
            row(PLATE_BAR, choice(names, place(&plate.bar))),
            row(PLATE_END, choice(ENDS, usize::from(plate.end))),
            row(PLATE_THICKNESS, FieldValue::Length(plate.thickness)),
        ]);
        let length = |key, v: f64| row(key, FieldValue::Length(v));
        match &plate.kind {
            PlateKind::Cap => {}
            PlateKind::Inside { room } => rows.push(length(PLATE_ROOM, *room)),
            PlateKind::Foot { border, hole, edge } => rows.extend([
                length(PLATE_BORDER, *border),
                length(PLATE_HOLE, *hole),
                length(PLATE_EDGE, *edge),
            ]),
            PlateKind::Gusset { other, legs, clear } => rows.extend([
                row(PLATE_OTHER, choice(names, place(other))),
                length(PLATE_LEG1, legs[0]),
                length(PLATE_LEG2, legs[1]),
                length(PLATE_CLEAR, *clear),
            ]),
        }
        rows.push(row(PLATE_REMOVE, FieldValue::Button { enabled: true }));
    }

    pub(super) fn listed(&self, key: &str) -> Vec<ListRow> {
        let length = |v: f64| self.format.result(Q::Length, v);
        let Some(made) = self.made() else {
            return Vec::new();
        };
        let layout = &made.layout;
        match key {
            BARS => (layout.bars.iter())
                .map(|b| {
                    let own = [label(&b.key), length(b.length()), b.cut.name.clone()];
                    ListRow::plain(own.join("   "))
                })
                .collect(),
            CORNER_LIST => (self.meeting().into_iter())
                .map(|n| {
                    let name = |b: &usize| label(&layout.bars[*b].key);
                    let ending = self.order_at(n);
                    let ending = ending.iter().map(name);
                    let passing = layout.passing[n].iter().map(name);
                    let all: Vec<String> = passing.chain(ending).collect();
                    ListRow::plain(all.join(" + "))
                })
                .collect(),
            PLATES => {
                let one = |p: &Plate| ListRow {
                    key: PLATE_KINDS[plate_index(&p.kind)],
                    items: Vec::new(),
                    text: Some(format!("{}   {}", label(&p.bar), length(p.thickness))),
                };
                self.data.plates.iter().map(one).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// A sketch that is not picked yet.
pub(super) const NO_SKETCH: FeatureId = FeatureId(0);
