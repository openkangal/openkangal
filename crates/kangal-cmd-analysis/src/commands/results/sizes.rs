// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lattice from Result (docs/design/geometry-from-results.md): the analysed
//! body gets a pattern whose walls or struts follow a value of a solution,
//! as a feature of its part.

use super::chosen::Chosen;
use super::sizes_read::{AskedSizes, Pattern, Sampled, Shares, Stiffness};
use crate::analysis::{Shown, SystemAxes};
use crate::analysis_bodies::{is_structure, material_of_body};
use crate::analysis_fields::Fields;
use crate::analysis_state::material;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::commands::analysis_cases::text_row;
use crate::commands::into_part;
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::implicit::StoredGrid;
use crate::progress;
use crate::reading::Gauge;
use crate::units::Quantity as Q;
use crate::workspace::given_feature::GivenFeature;
use kangal_voxel::Dense;
use std::sync::Arc;

const BODY: &str = "f_ana_sizes_body";
const PATTERN: &str = "f_ana_sizes_pattern";
const CELL: &str = "f_ana_sizes_cell";
const LOW: &str = "f_ana_sizes_low";
const HIGH: &str = "f_ana_sizes_high";
const SKIN: &str = "f_ana_sizes_skin";
const SMOOTH: &str = "f_ana_sizes_smooth";
const OWN: &str = "f_ana_sizes_range";
const FROM: &str = "f_ana_sizes_from";
const TO: &str = "f_ana_sizes_to";
const FILLED: &str = "f_ana_sizes_filled";
const ASK: &str = "f_ana_sizes_ask";
const STIFF: &str = "f_ana_sizes_stiff";

/// In the order of [`Pattern::all`].
pub(super) const PATTERNS: &[&str] = &[
    "ana_fill_gyroid",
    "ana_fill_schwarz_p",
    "ana_fill_diamond",
    "ana_fill_iwp",
    "ana_fill_neovius",
    "ana_fill_frd",
    "ana_fill_cubic",
    "ana_fill_bcc",
    "ana_fill_fcc",
    "ana_fill_octet",
    "ana_fill_kelvin",
    "ana_fill_lines",
    "ana_fill_grid",
    "ana_fill_triangles",
    "ana_fill_triangles_hexagons",
    "ana_fill_honeycomb",
    "ana_fill_wavy",
    "ana_fill_cross",
    "ana_fill_corner_cubes",
    "ana_fill_quarter_cubes",
    "ana_fill_space_honeycomb",
];

/// What the voxels were read from.
#[derive(Clone)]
struct ReadFrom {
    fields: Arc<Fields>,
    shown: Shown,
    step: usize,
    system: Option<SystemAxes>,
    body: usize,
}

impl ReadFrom {
    fn same(&self, other: &ReadFrom) -> bool {
        Arc::ptr_eq(&self.fields, &other.fields)
            && (self.shown, self.step, self.body) == (other.shown, other.step, other.body)
            && self.system == other.system
    }
}

/// A pattern, its two sizes over the cell and Poisson's ratio of its walls.
type Cells = (usize, [f64; 2], f64);

pub struct Sizes {
    chosen: Chosen,
    /// Which of its bodies.
    body: usize,
    pattern: usize,
    cell: f64,
    skin: f64,
    asked: AskedSizes,
    /// Of the bodies, kg/m³; 0 without a material.
    densities: Vec<f64>,
    /// Young's modulus, MPa, and Poisson's ratio of them; 0 without a material.
    elastic: Vec<[f64; 2]>,
    read: Option<(ReadFrom, Option<Sampled>)>,
    /// The filled share of the pattern, with what it was measured for.
    shares: Option<((usize, [f64; 2]), Option<Shares>)>,
    /// How stiff the pattern is, with what it was found for; only when asked.
    stiff: Option<(Cells, Option<Stiffness>)>,
    /// The size in every voxel, or why there is none.
    sizes: Result<Dense<f32>, &'static str>,
}

impl Default for Sizes {
    fn default() -> Sizes {
        Sizes {
            chosen: Chosen::default(),
            body: 0,
            pattern: 0,
            cell: 8.0,
            skin: 1.0,
            asked: AskedSizes {
                sizes: [0.6, 2.0],
                range: None,
                smooth: 4.0,
            },
            densities: Vec::new(),
            elastic: Vec::new(),
            read: None,
            shares: None,
            stiff: None,
            sizes: Err("err_ana_no_result"),
        }
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

impl Sizes {
    fn pattern(&self) -> Pattern {
        let mut all = Pattern::all();
        all.nth(self.pattern)
            .unwrap_or(Pattern::Sheet(Default::default()))
    }

    /// The solution as it is now, and what its bodies are made of.
    fn look(&mut self, cx: &Cx) {
        self.chosen.read(cx);
        let own = self.materials(cx).unwrap_or_default();
        self.densities = own.iter().map(|m| m[0]).collect();
        self.elastic = own.iter().map(|m| [m[1], m[2]]).collect();
        self.update();
    }

    /// The density, Young's modulus and Poisson's ratio of every body.
    fn materials(&self, cx: &Cx) -> Option<Vec<[f64; 3]>> {
        let (a, source) = (cx.doc.analysis()?, cx.analysis.source.as_ref()?);
        let study = a.study(self.chosen.study()?)?;
        let parts = &self.chosen.solved.as_ref()?.parts;
        let of = |p: &crate::picture::Part| {
            let own = match p.body {
                Some(id) => material_of_body(a, study, source, a.body(id)?),
                None => material(a, study, source),
            };
            own.map(|m| [m.density, m.young_modulus, m.poisson_ratio])
        };
        Some(parts.iter().map(|p| of(p).unwrap_or_default()).collect())
    }

    fn update(&mut self) {
        let bodies = self.chosen.solved.as_ref().map_or(1, |s| s.parts.len());
        self.body = self.body.min(bodies.saturating_sub(1));
        self.sizes = self.sized();
    }

    fn from(&self) -> Option<ReadFrom> {
        Some(ReadFrom {
            fields: self.chosen.solved.as_ref()?.fields.clone(),
            shown: self.chosen.shown,
            step: self.chosen.step,
            system: self.chosen.system,
            body: self.body,
        })
    }

    /// Are the voxels at hand those of `from`?
    fn is_read(&self, from: &ReadFrom) -> bool {
        self.read.as_ref().is_some_and(|(of, _)| of.same(from))
    }

    /// Reads the value on voxels when something else is asked for than last
    /// time.
    fn sample(&mut self) -> Result<&Sampled, &'static str> {
        let from = self.from().ok_or("err_ana_no_result")?;
        if !self.is_read(&from) {
            let solved = self.chosen.solved.as_ref().ok_or("err_ana_no_result")?;
            let gauge = Gauge::of(solved, from.shown, from.step, from.system);
            let nodes = solved.parts.get(self.body).map(|p| p.nodes);
            let nodes = nodes.and_then(|[a, b]| from.fields.skin.nodes.get(a..b));
            let own = gauge.zip(nodes);
            let own = own.and_then(|(g, nodes)| Sampled::of(&g, self.body, nodes));
            self.read = Some((from, own));
        }
        let own = self.read.as_ref().and_then(|(_, own)| own.as_ref());
        own.ok_or("err_ana_sizes_mesh")
    }

    fn sized(&mut self) -> Result<Dense<f32>, &'static str> {
        let largest = self.asked.sizes[0].max(self.asked.sizes[1]);
        if largest > self.pattern().most() * self.cell {
            return Err("err_ana_sizes_wall");
        }
        let asked = self.asked;
        let own = self.sample()?;
        let sizing = asked.sizing(&own.field);
        let sizes = sizing.and_then(|s| s.apply(&own.field));
        let sizes = sizes.map_err(|_| "err_ana_sizes_none")?;
        self.measure();
        Ok(sizes)
    }

    /// The least and the largest size, mm.
    fn ends(&self) -> [f64; 2] {
        let [a, b] = self.asked.sizes;
        [a.min(b), a.max(b)]
    }

    /// How much the pattern fills, measured once for its sizes.
    fn measure(&mut self) {
        let of = (self.pattern, self.ends().map(|s| s / self.cell));
        if self.shares.as_ref().is_none_or(|s| s.0 != of) {
            self.shares = Some((of, self.pattern().shares(of.1)));
        }
    }

    /// The part of the body that will be filled, without its skin.
    fn filled(&self) -> Option<f64> {
        let sampled = self.read.as_ref()?.1.as_ref()?;
        let shares = self.shares.as_ref()?.1.as_ref()?;
        Some(sampled.filled(self.sizes.as_ref().ok()?, self.cell, shares))
    }

    /// The filled part and what it weighs, in words.
    fn filled_text(&self) -> String {
        let Some(part) = self.filled() else {
            return String::new();
        };
        let sampled = self.read.as_ref().and_then(|(_, own)| own.as_ref());
        let volume = sampled.map(Sampled::volume);
        let density = self.densities.get(self.body).copied().unwrap_or(0.0);
        match volume.filter(|_| density > 0.0) {
            Some(v) => format!(
                "about {:.0} %, {:.3} kg of {:.3}",
                100.0 * part,
                1e-9 * density * v * part,
                1e-9 * density * v
            ),
            None => format!("about {:.0} %", 100.0 * part),
        }
    }

    /// The cells whose stiffness can be told, and Young's modulus of their
    /// walls.
    fn cells(&self) -> Option<(Cells, f64)> {
        let [young, poisson] = *self.elastic.get(self.body)?;
        let sizes = self.ends().map(|s| s / self.cell);
        (young > 0.0).then_some(((self.pattern, sizes, poisson), young))
    }

    /// How stiff the filling is, in words, when it was asked for as it is now.
    fn stiff_text(&self) -> Option<String> {
        let (cells, young) = self.cells()?;
        let (_, found) = self.stiff.as_ref().filter(|s| s.0 == cells)?;
        let Some(own) = found else {
            return Some("not known for walls or struts like these".to_owned());
        };
        let [low, high] = own.along.map(|v| v * young);
        Some(format!(
            "{low:.0} to {high:.0} MPa along the cells, of {young:.0} (to about {:.0} %)",
            (100.0 * own.change).max(1.0)
        ))
    }

    fn given(&self, cx: &Cx) -> Result<GivenFeature, &'static str> {
        let sizes = self.sizes.as_ref().map_err(|e| *e)?;
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let source = into_part::part(cx)?;
        let study = self.chosen.study().and_then(|id| a.study(id));
        let study = study.ok_or("err_ana_no_result")?;
        let solved = self.chosen.solved.as_ref().ok_or("err_ana_no_result")?;
        let part = solved.parts.get(self.body).ok_or("err_ana_no_result")?;
        let body: Option<FeatureId> = match part.body.filter(|_| is_structure(a)) {
            Some(id) => a.body(id).map(|b| b.body),
            None => part.solid.as_ref().map(|s| s.feature),
        };
        let [least, most] = self.ends();
        let body = body.ok_or("err_ana_design_closed")?;
        let mut own = self.pattern().fill(body, self.cell, least, self.skin);
        let grid = StoredGrid::field(sizes).map_err(|_| "err_ana_sizes_none")?;
        own.size_by_field(grid, most, Some(into_part::origin(cx, study)));
        let base = own.base_name();
        Ok(GivenFeature {
            document: source.link.id.clone(),
            base,
            kind: FeatureKind::Implicit(own),
            beside: Vec::new(),
        })
    }

    /// Changes one end of the range the user set.
    fn set_range(&mut self, end: usize, v: f64) {
        if let Some(range) = &mut self.asked.range {
            let mut new = *range;
            new[end] = v;
            if new[0] < new[1] {
                *range = new;
            }
        }
    }
}

impl Command for Sizes {
    fn id(&self) -> &'static str {
        "ana_lattice_from_result"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_lattice_from_result"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.chosen.begin(cx)?;
        into_part::part(cx)?;
        self.look(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.chosen.read(cx);
        // Nothing has changed most of the time.
        if !self.from().is_some_and(|from| self.is_read(&from)) {
            self.look(cx);
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.chosen.push_rows(&mut out);
        let bodies = self.chosen.solved.as_ref().map_or(0, |s| s.parts.len());
        if bodies > 1 {
            let list = FieldValue::List {
                rows: bodies,
                selected: Some(self.body),
            };
            out.push(row(BODY, list));
        }
        let pattern = FieldValue::Choice {
            options: PATTERNS,
            selected: self.pattern,
        };
        out.push(row(PATTERN, pattern));
        out.push(row(CELL, FieldValue::Length(self.cell)));
        out.push(row(LOW, FieldValue::Length(self.asked.sizes[0])));
        out.push(row(HIGH, FieldValue::Length(self.asked.sizes[1])));
        out.push(row(SKIN, FieldValue::Length(self.skin)));
        out.push(row(SMOOTH, FieldValue::Length(self.asked.smooth)));
        out.push(row(OWN, FieldValue::Bool(self.asked.range.is_some())));
        if let Some([from, to]) = self.asked.range {
            out.push(row(FROM, FieldValue::Number(from)));
            out.push(row(TO, FieldValue::Number(to)));
        }
        match &self.sizes {
            Ok(_) => {
                out.push(row(FILLED, FieldValue::Text));
                let enabled = self.cells().is_some();
                match self.stiff_text() {
                    Some(_) => out.push(row(STIFF, FieldValue::Text)),
                    None => out.push(row(ASK, FieldValue::Button { enabled })),
                }
            }
            Err(why) => out.push(row("f_ana_status", FieldValue::Info(why))),
        }
        out
    }

    /// The range is of the value that is read.
    fn field_quantity(&self, key: &str) -> Option<Q> {
        if !matches!(key, FROM | TO) {
            return None;
        }
        let step = self
            .chosen
            .solved
            .as_ref()?
            .fields
            .steps
            .get(self.chosen.step)?;
        let shown = self.chosen.shown.quantity();
        Some(shown.map_or(Q::Real, |q| q.measures(step)))
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != BODY {
            return self.chosen.rows(key);
        }
        let solved = self.chosen.solved.iter();
        let parts = solved.flat_map(|s| &s.parts);
        parts.map(|p| text_row(p.name.clone())).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == BODY {
            self.body = row.unwrap_or(self.body);
            self.update();
        } else if self.chosen.select(cx, key, row) {
            self.look(cx);
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (PATTERN, FieldValue::Choice { selected, .. }) if selected < PATTERNS.len() => {
                self.pattern = selected;
            }
            (CELL, FieldValue::Length(v)) if v > 0.0 => self.cell = v,
            (LOW, FieldValue::Length(v)) if v > 0.0 => self.asked.sizes[0] = v,
            (HIGH, FieldValue::Length(v)) if v > 0.0 => self.asked.sizes[1] = v,
            (SKIN, FieldValue::Length(v)) if v >= 0.0 => self.skin = v,
            (SMOOTH, FieldValue::Length(v)) if v >= 0.0 => self.asked.smooth = v,
            (OWN, FieldValue::Bool(on)) => {
                let field = self.sample().ok().map(|s| s.field.clone());
                let found = field.and_then(|f| self.asked.sizing(&f).ok());
                self.asked.range = found.filter(|_| on).map(|s| s.field);
            }
            (FROM, FieldValue::Number(v)) if v.is_finite() => self.set_range(0, v),
            (TO, FieldValue::Number(v)) if v.is_finite() => self.set_range(1, v),
            (key, value) => {
                // Another value has another range.
                if self.chosen.set(key, value) {
                    self.asked.range = None;
                }
            }
        }
        self.update();
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            FILLED => self.filled_text(),
            STIFF => self.stiff_text().unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == ASK {
            let (cells, _) = self.cells().ok_or("err_ana_sizes_material")?;
            let named = tr(cx.options.language, ASK);
            progress::computing(&cx.doc.state.name, named);
            self.stiff = Some((cells, self.pattern().stiffness(cells.1, cells.2)));
        }
        Ok(Flow::Continue)
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.sizes.as_ref().map(|_| ()).map_err(|e| *e))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.analysis.given_feature = Some(self.given(cx)?);
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_has_a_name() {
        assert_eq!(Pattern::all().count(), PATTERNS.len());
    }
}
