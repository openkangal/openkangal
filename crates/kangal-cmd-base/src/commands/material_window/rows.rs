// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the material window, by column and page.

use super::curves::NUMBERS;
use super::files::ON_DUPLICATE;
use super::points::SUBJECT_KEYS;
use super::tree::Show;
use super::values::{remarks, Subject};
use super::{chart, files, suitability, MaterialWindow, On, POINTS};
use crate::command::{Field, FieldValue, Pick};
use crate::material::{Shelf, FAMILY_KEYS};
use kangal_matdata::Property;

/// The first rows of the middle and the right column.
pub(super) const MIDDLE: &str = "f_matw_page";
pub(super) const RIGHT: &str = "f_matw_use";

/// The pages of the middle column, in the order of [`Page::KEYS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    Values,
    Curves,
    Law,
    Pairs,
    Find,
    Chart,
    Compare,
    Used,
    Files,
}

impl Page {
    const ALL: [Page; 9] = [
        Page::Values,
        Page::Curves,
        Page::Law,
        Page::Pairs,
        Page::Find,
        Page::Chart,
        Page::Compare,
        Page::Used,
        Page::Files,
    ];
    const KEYS: &'static [&'static str] = &[
        "matw_page_values",
        "matw_page_curves",
        "matw_page_law",
        "matw_page_pairs",
        "matw_page_find",
        "matw_page_chart",
        "matw_page_compare",
        "matw_page_used",
        "matw_page_files",
    ];

    pub fn at(index: usize) -> Page {
        Page::ALL.get(index).copied().unwrap_or_default()
    }
}

fn field(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// The number `at`, counted from one, of `of`.
fn whole(key: &'static str, at: usize, of: usize) -> Field {
    let (value, max) = (at as i64 + 1, of as i64);
    field(key, FieldValue::Integer { value, min: 1, max })
}

fn choice(key: &'static str, options: &'static [&'static str], selected: usize) -> Field {
    field(key, FieldValue::Choice { options, selected })
}

pub(super) fn button(key: &'static str, enabled: bool) -> Field {
    field(key, FieldValue::Button { enabled })
}

pub(super) fn table(key: &'static str, rows: usize, selected: Option<usize>) -> Field {
    field(key, FieldValue::Table { rows, selected })
}

impl MaterialWindow {
    pub(super) fn all_fields(&self) -> Vec<Field> {
        let mut out = self.left();
        out.extend(self.middle());
        out.extend(self.right());
        out
    }

    fn left(&self) -> Vec<Field> {
        let chosen = self.chosen.is_some();
        vec![
            field("f_matw_search", FieldValue::Edit),
            choice("f_matw_show", Show::KEYS, self.tree.show.index()),
            field(
                "f_matw_tree",
                FieldValue::List {
                    rows: self.tree.len(),
                    selected: self.tree.row_of(self.chosen.as_ref()),
                },
            ),
            button("f_matw_new", true),
            button("f_matw_duplicate", chosen),
            button("f_matw_delete", self.can_edit()),
            button("f_matw_favourite", chosen),
            button("f_matw_compare", chosen),
        ]
    }

    fn middle(&self) -> Vec<Field> {
        let page = Page::ALL.iter().position(|p| *p == self.page).unwrap_or(0);
        let mut out = vec![choice(MIDDLE, Page::KEYS, page)];
        let of_one = matches!(
            self.page,
            Page::Values | Page::Curves | Page::Law | Page::Pairs
        );
        if self.draft.is_none() && of_one {
            out.push(field(
                "f_matw_note",
                FieldValue::Info("matw_nothing_chosen"),
            ));
            return out;
        }
        out.extend(match self.page {
            Page::Values => self.value_rows(),
            Page::Curves => self.curve_rows(),
            Page::Law => self.law_rows(),
            Page::Pairs => self.pair_rows(),
            Page::Find => self.find.fields(),
            Page::Chart => {
                let chosen = self.chosen.as_ref();
                self.map.fields(&self.library, self.celsius, chosen)
            }
            Page::Compare => self.compare_rows(),
            Page::Used => self.used_rows(),
            Page::Files => self.file_rows(),
        });
        out
    }

    /// The rows over both pages about the chosen material.
    fn head_rows(&self) -> Vec<Field> {
        let mut out = vec![field("f_mat_name", FieldValue::Edit)];
        if !self.can_edit() {
            out.push(field("f_matw_note", FieldValue::Info("matw_read_only")));
        }
        out
    }

    fn value_rows(&self) -> Vec<Field> {
        let m = self.shown();
        let axes = |key, p| field(key, FieldValue::Bool(m.is_directional(p)));
        let rows = super::values::count(&m);
        let mut out = self.head_rows();
        out.extend([
            field("f_matw_description", FieldValue::Edit),
            choice("f_mat_family", FAMILY_KEYS, m.family.index()),
            field("f_matw_group", FieldValue::Edit),
            field(
                "f_mat_colour",
                FieldValue::Colour {
                    rgb: m.color,
                    default: false,
                    mixed: false,
                    can_default: false,
                },
            ),
            table("f_matw_sheet", rows, self.value_row),
            axes("f_matw_axes_elastic", Property::Elasticity),
            axes("f_matw_axes_expansion", Property::Expansion),
            axes("f_matw_axes_conductivity", Property::Conductivity),
        ]);
        self.push_remarks(&mut out);
        out
    }

    fn push_remarks(&self, out: &mut Vec<Field>) {
        if !self.row_text("f_matw_remarks").is_empty() {
            out.push(field("f_matw_remarks", FieldValue::Text));
        }
    }

    fn law_rows(&self) -> Vec<Field> {
        let mut out = self.head_rows();
        out.extend(super::special::fields(&self.shown(), self.law_row));
        self.push_remarks(&mut out);
        out
    }

    fn pair_rows(&self) -> Vec<Field> {
        let mut out = self.head_rows();
        out.extend(self.pairs.fields(&self.shown(), self.can_edit()));
        self.push_remarks(&mut out);
        out
    }

    fn curve_rows(&self) -> Vec<Field> {
        let m = self.shown();
        let edit = self.can_edit();
        let count = self.points.points(&m).len();
        let is_curve = matches!(self.points.subject, Subject::Curve(_));
        let mut out = self.head_rows();
        out.push(choice(
            "f_matw_subject",
            SUBJECT_KEYS,
            self.points.subject_index(),
        ));
        if let Some((at, of)) = self.points.ratio(&m).filter(|r| r.1 > 1) {
            out.push(whole("f_matw_ratio_set", at, of));
        }
        out.push(field("f_matw_unit", FieldValue::Edit));
        if self.points.has_temperatures() {
            let curves = self.points.count(&m);
            if curves > 1 {
                out.push(whole("f_matw_curve", self.points.curve, curves));
            }
            out.push(field("f_matw_curve_temperature", FieldValue::Edit));
        }
        let numbers = self.points.numbers(&m).into_iter();
        out.extend(numbers.map(|(key, _)| field(key, FieldValue::Edit)));
        out.extend(self.points.setting_fields(&m));
        out.push(table(POINTS, count, self.points.row));
        out.push(button("f_matw_point_add", edit));
        out.push(button("f_matw_point_remove", edit && count > 0));
        if self.points.has_temperatures() {
            let enough = if self.points.takes_one_point() { 1 } else { 2 };
            out.push(button("f_matw_curve_add", edit && count >= enough));
        }
        if self.points.ratio(&m).is_some() {
            out.push(button("f_matw_ratio_add", edit && count > 1));
        }
        if !is_curve {
            out.push(button("f_matw_constant", edit && count > 0));
        }
        out.push(button("f_matw_points_read", edit));
        out.push(button("f_matw_points_write", count > 0));
        out.push(field("f_matw_chart", FieldValue::Chart));
        self.push_remarks(&mut out);
        out
    }

    fn compare_rows(&self) -> Vec<Field> {
        if self.compare.len() == 0 {
            return vec![field("f_matw_note", FieldValue::Info("matw_compare_empty"))];
        }
        let sheet = self.compare.sheet(&self.library, self.celsius);
        vec![
            table("f_matw_comparison", sheet.rows.len(), None),
            button("f_matw_compare_clear", true),
        ]
    }

    fn used_rows(&self) -> Vec<Field> {
        if self.used.len() == 0 {
            return vec![field("f_matw_note", FieldValue::Info("matw_used_nowhere"))];
        }
        vec![
            table("f_matw_used", self.used.len(), None),
            button("f_matw_renew", self.on == On::Part),
        ]
    }

    fn file_rows(&self) -> Vec<Field> {
        let shelves = files::writable(&self.library);
        let into = shelves.iter().position(|s| *s == self.files.into);
        let any = !self.library.on(self.files.into).is_empty();
        let mut out = vec![
            field("f_matw_into_head", FieldValue::Heading),
            field(
                "f_matw_into",
                FieldValue::List {
                    rows: shelves.len(),
                    selected: into,
                },
            ),
            button("f_matw_project_open", true),
            button(
                "f_matw_project_close",
                matches!(self.files.into, Shelf::Project(_)),
            ),
            choice("f_matw_duplicates", ON_DUPLICATE, self.files.on_duplicate),
            button("f_matw_import", true),
            button("f_matw_export", any),
            button("f_matw_export_one", self.draft.is_some()),
            button("f_matw_export_rows", any),
        ];
        if !self.files.report.is_empty() {
            out.push(field("f_matw_report", FieldValue::Text));
        }
        out
    }

    fn right(&self) -> Vec<Field> {
        let chosen = self.draft.is_some();
        let mut out = vec![field(RIGHT, FieldValue::Heading)];
        if self.files.others.are_settled().is_err() {
            out.push(field("f_matw_other", FieldValue::Text));
            out.push(button("f_matw_other_take", true));
            out.push(button("f_matw_other_keep", true));
        }
        match self.on {
            On::Part => {
                out.push(field(
                    "f_matw_target",
                    FieldValue::Slot {
                        filled: self.body.map(Pick::Feature),
                        active: true,
                    },
                ));
                out.push(button("f_matw_apply", chosen));
            }
            On::Analysis => out.push(button("f_matw_apply_study", chosen)),
            On::Other => {}
        }
        out.push(field(
            "f_matw_temperature",
            FieldValue::Number(self.celsius),
        ));
        if chosen {
            let rows = suitability::sheet(&self.shown(), self.celsius).rows.len();
            out.push(table("f_matw_needs", rows, self.study));
            if !self.row_text("f_matw_needs_note").is_empty() {
                out.push(field("f_matw_needs_note", FieldValue::Text));
            }
        }
        out
    }

    /// The rows about the chosen material that a built-in one does not take.
    pub(super) fn is_enabled(&self, key: &str) -> bool {
        let edits = [
            "f_mat_name",
            "f_matw_description",
            "f_mat_family",
            "f_matw_group",
            "f_mat_colour",
            "f_matw_unit",
            "f_matw_curve_temperature",
            "f_matw_between",
            "f_matw_outside",
            "f_matw_stress",
            "f_matw_after",
            "f_matw_measure",
            "f_matw_strain",
            "f_matw_end",
            super::special::LAW,
            super::special::BREAKS,
        ];
        match key {
            "f_matw_axes_elastic" => self.can_edit() && self.has(Property::Elasticity),
            "f_matw_axes_expansion" => self.can_edit() && self.has(Property::Expansion),
            "f_matw_axes_conductivity" => self.can_edit() && self.has(Property::Conductivity),
            _ => self.can_edit() || !(edits.contains(&key) || NUMBERS.contains(&key)),
        }
    }

    fn has(&self, property: Property) -> bool {
        self.draft.as_ref().is_some_and(|m| m.has(property))
    }

    pub(super) fn row_text(&self, key: &str) -> String {
        let m = self.shown();
        match key {
            "f_matw_search" => self.tree.search.clone(),
            "f_mat_name" => m.name,
            "f_matw_description" => m.description,
            "f_matw_group" => m.group,
            "f_matw_remarks" => match self.draft {
                Some(_) => remarks(&m),
                None => String::new(),
            },
            "f_matw_unit" => self.points.unit(&m).text().into(),
            "f_matw_curve_temperature" => self.points.temperature_text(&m),
            "f_matw_other" => self.files.others.text(&self.library),
            chart::MISSING => self.map.missing_text(&self.library, self.celsius),
            "f_matw_report" => self.files.report.clone(),
            "f_matw_needs_note" => suitability::details(&m, self.celsius, self.study),
            _ => {
                let mut numbers = self.points.numbers(&m).into_iter();
                let found = numbers.find(|(k, _)| *k == key);
                found.map_or_else(String::new, |(_, text)| text)
            }
        }
    }
}
