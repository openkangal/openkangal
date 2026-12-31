// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Multi-sections Surface Definition dialog's boxes and rows
//! (docs/design/gsd-depth.md §1).

use super::form::{choice, chosen, one, place, row, toggle, toggle_one, which, BoxDef, Form, Want};
use crate::command::{Field, FieldValue};
use crate::doc::{FeatureKind, Reference, SectionCoupling};
use crate::gsd_surface::{Folds, GsdMultiSections, GsdSection, Unrolls};
use kangal_kernel::gsd_surface::Lightened;
use kangal_kernel::unroll::MOST_PIECES;

const SECTIONS: &str = "f_gsd_ms_sections";
const GUIDES: &str = "f_gsd_ms_guides";
const SPINE: &str = "f_gsd_ms_spine";
const START_TANGENT: &str = "f_gsd_ms_start_tangent";
const END_TANGENT: &str = "f_gsd_ms_end_tangent";
const COUPLING: &str = "f_gsd_ms_coupling_points";
const GUIDE_SUPPORTS: &str = "f_gsd_ms_guide_supports";
const CLOSING: &str = "f_gsd_ms_closing_point";
const FLAT: &str = "f_gsd_ms_unrolls";
const PIECES: &str = "f_gsd_ms_pieces";
const PIECE_COUNT: &str = "f_gsd_ms_piece_count";

/// The dialog's values.
#[derive(Clone, Debug, Default)]
pub(super) struct SectionsForm {
    pub data: GsdMultiSections,
    /// The section whose closing point and direction are shown.
    pub section: usize,
    /// The coupling by hand whose points are shown; one past the last starts
    /// a new one.
    pub coupling: usize,
    /// What having fewer control points did to the surface shown.
    pub reading: Option<Lightened>,
    /// The folds of the sheet shown, made of flat pieces.
    pub folds: Option<Folds>,
}

impl SectionsForm {
    fn slot(&mut self, key: &str) -> Option<&mut Option<Reference>> {
        match key {
            SPINE => Some(&mut self.data.spine),
            START_TANGENT => self.data.sections.first_mut().map(|s| &mut s.tangent),
            END_TANGENT => self.data.sections.last_mut().map(|s| &mut s.tangent),
            CLOSING => (self.data.sections.get_mut(self.section)).map(|s| &mut s.closing_at),
            _ => None,
        }
    }
}

impl Form for SectionsForm {
    fn boxes(&self) -> Vec<BoxDef> {
        if self.data.unrolls.is_some() {
            return vec![(SECTIONS, true)];
        }
        vec![
            (SECTIONS, true),
            (GUIDES, true),
            (SPINE, false),
            (START_TANGENT, false),
            (END_TANGENT, false),
            (COUPLING, true),
            (GUIDE_SUPPORTS, true),
            (CLOSING, false),
        ]
    }

    fn want(&self, key: &str) -> Want {
        match key {
            START_TANGENT | END_TANGENT | GUIDE_SUPPORTS => Want::Surface,
            COUPLING | CLOSING => Want::Point,
            _ => Want::Curve,
        }
    }

    fn optional(&self, key: &str) -> bool {
        key != SECTIONS
    }

    fn prompt(&self, key: &str) -> &'static str {
        match key {
            GUIDES => "prompt_gsd_ms_guides",
            SPINE => "prompt_gsd_ms_spine",
            START_TANGENT | END_TANGENT => "prompt_gsd_ms_tangent",
            COUPLING => "prompt_gsd_ms_coupling",
            GUIDE_SUPPORTS => "prompt_gsd_ms_guide_supports",
            CLOSING => "prompt_gsd_ms_closing",
            _ => "prompt_gsd_ms_sections",
        }
    }

    fn holds(&self, key: &str) -> Vec<Reference> {
        match key {
            SECTIONS => self.data.sections.iter().map(|s| s.curve.clone()).collect(),
            GUIDES => self.data.guides.clone(),
            GUIDE_SUPPORTS => self.data.guide_supports.clone(),
            COUPLING => self
                .data
                .couplings
                .get(self.coupling)
                .cloned()
                .unwrap_or_default(),
            _ => self.clone().slot(key).map_or_else(Vec::new, |r| one(r)),
        }
    }

    fn clear(&mut self, key: &str) {
        match key {
            SECTIONS => {
                self.data.sections.clear();
                self.section = 0;
            }
            GUIDES => self.data.guides.clear(),
            GUIDE_SUPPORTS => self.data.guide_supports.clear(),
            COUPLING => {
                if self.coupling < self.data.couplings.len() {
                    self.data.couplings.remove(self.coupling);
                }
            }
            _ => {
                if let Some(r) = self.slot(key) {
                    *r = None;
                }
            }
        }
    }

    fn put(&mut self, key: &str, r: Reference) {
        match key {
            SECTIONS => {
                let list = &mut self.data.sections;
                match list.iter().position(|s| s.curve == r) {
                    Some(i) => {
                        list.remove(i);
                    }
                    None => list.push(GsdSection::new(r)),
                }
                self.section = list.len().saturating_sub(1);
            }
            GUIDES => toggle(&mut self.data.guides, r),
            GUIDE_SUPPORTS => toggle(&mut self.data.guide_supports, r),
            COUPLING => {
                if self.coupling >= self.data.couplings.len() {
                    self.coupling = self.data.couplings.len();
                    self.data.couplings.push(Vec::new());
                }
                let line = &mut self.data.couplings[self.coupling];
                toggle(line, r);
                // A point on every section: the next pick starts another.
                if line.is_empty() {
                    self.data.couplings.remove(self.coupling);
                } else if line.len() == self.data.sections.len() {
                    self.coupling += 1;
                }
            }
            _ => {
                if let Some(slot) = self.slot(key) {
                    toggle_one(slot, r);
                }
            }
        }
    }

    fn rows(&self) -> Vec<Field> {
        let x = &self.data;
        let flat = row(FLAT, FieldValue::Bool(x.unrolls.is_some()));
        if let Some(u) = x.unrolls {
            let mut rows = vec![flat, row(PIECES, FieldValue::Bool(u.pieces.is_some()))];
            if let Some(n) = u.pieces {
                let value = FieldValue::Integer {
                    value: i64::from(n),
                    min: 1,
                    max: MOST_PIECES as i64,
                };
                rows.push(row(PIECE_COUNT, value));
                rows.extend((self.folds.iter()).flat_map(super::readings::bent));
            }
            return rows;
        }
        let mut rows = vec![
            which(
                "f_gsd_ms_coupling_line",
                self.coupling,
                x.couplings.len() + 1,
            ),
            choice(
                "f_gsd_ms_coupling",
                super::super::choices::MS_COUPLINGS,
                place(&SectionCoupling::ALL, &x.coupling),
            ),
            row("f_gsd_ms_cut_start", FieldValue::Bool(!x.past_start)),
            row("f_gsd_ms_cut_end", FieldValue::Bool(!x.past_end)),
        ];
        for (keys, end) in [
            (
                ["f_gsd_ms_start_curvature", "f_gsd_ms_start_tension"],
                x.sections.first(),
            ),
            (
                ["f_gsd_ms_end_curvature", "f_gsd_ms_end_tension"],
                x.sections.last(),
            ),
        ] {
            if let Some(s) = end.filter(|s| s.tangent.is_some()) {
                rows.push(row(keys[0], FieldValue::Bool(s.curvature)));
                rows.push(row(keys[1], FieldValue::Number(s.tension)));
            }
        }
        if !x.guide_supports.is_empty() {
            rows.push(row(
                "f_gsd_ms_guides_curved",
                FieldValue::Bool(x.guides_curved),
            ));
        }
        if !x.guides.is_empty() || x.spine.is_some() {
            rows.push(row("f_gsd_path_smooth", FieldValue::Length(x.smooth)));
        }
        rows.push(row("f_gsd_lighter", FieldValue::Length(x.lighter)));
        if let Some(l) = &self.reading {
            rows.extend(super::readings::light(l));
        }
        if let Some(s) = x.sections.get(self.section) {
            rows.push(which("f_gsd_ms_section", self.section, x.sections.len()));
            // A picked point says it already.
            if s.closing_at.is_none() {
                rows.push(row(
                    "f_gsd_ms_closing",
                    FieldValue::Integer {
                        value: s.closing.map_or(0, |i| i64::from(i) + 1),
                        min: 0,
                        max: 999,
                    },
                ));
            }
            rows.push(row("f_gsd_ms_reverse", FieldValue::Bool(s.reversed)));
        }
        rows.push(flat);
        rows
    }

    fn set(&mut self, key: &str, value: FieldValue) -> bool {
        let x = &mut self.data;
        match (key, value) {
            (FLAT, FieldValue::Bool(b)) => {
                x.unrolls = b.then(Unrolls::default);
                return true;
            }
            (PIECES, FieldValue::Bool(b)) => {
                x.unrolls = Some(Unrolls {
                    pieces: b.then_some(12),
                });
            }
            (PIECE_COUNT, FieldValue::Integer { value, .. }) => {
                x.unrolls = Some(Unrolls {
                    pieces: Some(value.clamp(1, MOST_PIECES as i64) as u32),
                });
            }
            ("f_gsd_ms_coupling", FieldValue::Choice { selected, .. }) => {
                if let Some(c) = SectionCoupling::ALL.get(selected) {
                    x.coupling = *c;
                }
            }
            ("f_gsd_ms_cut_start", FieldValue::Bool(b)) => x.past_start = !b,
            ("f_gsd_ms_cut_end", FieldValue::Bool(b)) => x.past_end = !b,
            ("f_gsd_ms_start_curvature", FieldValue::Bool(b)) => {
                if let Some(s) = x.sections.first_mut() {
                    s.curvature = b;
                }
            }
            ("f_gsd_ms_end_curvature", FieldValue::Bool(b)) => {
                if let Some(s) = x.sections.last_mut() {
                    s.curvature = b;
                }
            }
            ("f_gsd_ms_start_tension", FieldValue::Number(v)) => {
                if let Some(s) = x.sections.first_mut() {
                    s.tension = v;
                }
            }
            ("f_gsd_ms_end_tension", FieldValue::Number(v)) => {
                if let Some(s) = x.sections.last_mut() {
                    s.tension = v;
                }
            }
            ("f_gsd_ms_guides_curved", FieldValue::Bool(b)) => x.guides_curved = b,
            ("f_gsd_path_smooth", FieldValue::Length(v)) => x.smooth = v,
            ("f_gsd_lighter", FieldValue::Length(v)) => x.lighter = v,
            ("f_gsd_ms_coupling_line", FieldValue::Integer { value, .. }) => {
                self.coupling = chosen(value, x.couplings.len() + 1);
            }
            ("f_gsd_ms_section", FieldValue::Integer { value, .. }) => {
                self.section = chosen(value, x.sections.len());
            }
            ("f_gsd_ms_closing", FieldValue::Integer { value, .. }) => {
                if let Some(s) = x.sections.get_mut(self.section) {
                    s.closing = (value > 0).then(|| value as u32 - 1);
                }
            }
            ("f_gsd_ms_reverse", FieldValue::Bool(b)) => {
                if let Some(s) = x.sections.get_mut(self.section) {
                    s.reversed = b;
                }
            }
            _ => {}
        }
        false
    }

    fn data(&self) -> FeatureKind {
        FeatureKind::MultiSectionsSurface(self.data.clone())
    }
}
