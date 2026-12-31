// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the shells gave, as the numbers, tables and pictures of the study.

use super::super::bent_far::{self, with_way};
use super::super::sought::{judge, reactions, settings, with_factors, with_modes};
use super::bends;
use super::bodies::{bar_table, table, Taken};
use super::plies::{FirstPly, MOST};
use super::walls::wall_table;
use crate::analysis::{
    FieldValues, FormCell, FormValues, ItemId, Values, Weight, PLY_RESERVE, THIN, WALL_THICKNESS,
};
use crate::analysis_fields::{Fields, Skin};
use crate::analysis_structure::solved_bodies;
use crate::engines::{BodyOf, Computed, Job, Parts};
use kangal_analysis::structure::BodyRange;
use kangal_analysis::thin::mixed::{BarMost, MixedResult};
use kangal_analysis::thin::{ThinBuckling, ThinFar, ThinModes, ThinResult};
use kangal_analysis::AnalysisError;
use std::sync::Arc;

/// Stresses that are further off than this, in percent, are reported.
const ROUGH: f64 = 10.0;
/// A linear result whose walls move further than this part of their thickness is
/// told: from there they carry by their pull too.
const FAR: f64 = 0.5;
/// N·mm in a N·m.
pub(super) const METRE: f64 = 1000.0;

/// Does a wall move out of itself further than it bears by bending alone?
fn moves_far(r: &ThinResult) -> bool {
    let thin = r.thickness.iter().copied().filter(|t| *t > 0.0);
    let thinnest = thin.fold(f64::INFINITY, f64::min);
    r.field.max_displacement.value > FAR * thinnest
}

pub(super) struct Found<'a> {
    pub(super) job: &'a Job<'a>,
    pub(super) bodies: &'a [BodyOf<'a>],
    pub(super) taken: &'a [Taken],
}

impl Found<'_> {
    /// The walls of each body.
    fn table(&self) -> Vec<Vec<FormCell>> {
        let each = self.bodies.iter().zip(self.taken);
        wall_table(each.filter_map(|(body, own)| Some((body, &own.walls()?.mesh))))
    }

    /// `ranges`, `thickness`: of the skin of the result.
    fn computed(
        &self,
        mut values: FormValues,
        mut fields: Fields,
        elements: usize,
        ranges: &[BodyRange],
        thickness: &[f64],
        mut notes: Vec<String>,
    ) -> Computed {
        for step in &mut fields.steps {
            let own = FieldValues::plain(&WALL_THICKNESS, thickness.to_vec());
            step.forms.push(own);
        }
        // Walls alone are said by their own table.
        if self.taken.iter().any(|t| t.walls().is_none()) {
            values = values.table("taken", table(self.bodies, self.taken));
        }
        let walls = self.taken.iter().filter_map(Taken::walls);
        let own = walls.filter_map(|w| w.plies.as_ref());
        notes.extend(own.flat_map(|p| p.notes.iter().cloned()));
        let asked = settings(self.job, &THIN).ok();
        notes.extend(asked.and_then(|s| bends::said(self.job, self.bodies, &s)));
        // A single solid is no item of the analysis.
        let ids: Vec<ItemId> = self.bodies.iter().filter_map(|b| b.id).collect();
        Computed {
            values: Values::Form(values.table("walls", self.table())),
            fields,
            elements,
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved_bodies(&ids, ranges),
                joints: Vec::new(),
                notes,
            },
        }
    }

    /// The reserves of the plies of each body that has some.
    fn plies(
        &self,
        r: &ThinResult,
        still: Option<&ThinResult>,
    ) -> Result<Vec<(usize, Vec<f64>, FirstPly)>, AnalysisError> {
        let mut out = Vec::new();
        for (n, (own, range)) in self.taken.iter().zip(&r.bodies).enumerate() {
            if let Some(plies) = own.walls().and_then(|w| w.plies.as_ref()) {
                let (on_nodes, first) = plies.reserves(r, range, still)?;
                out.push((n, on_nodes, first));
            }
        }
        Ok(out)
    }

    /// Puts what is known of the plies into numbers, table and words.
    fn with_plies(
        &self,
        mut values: FormValues,
        all: &[(usize, Vec<f64>, FirstPly)],
    ) -> FormValues {
        let least = all
            .iter()
            .min_by(|a, b| a.2.reserve.total_cmp(&b.2.reserve));
        let Some((n, _, first)) = least else {
            return values;
        };
        let rows = all.iter().map(|(n, _, p)| {
            let words =
                [self.bodies[*n].name, p.ply.as_str()].map(|w| FormCell::from(w.to_owned()));
            let mut row = words.to_vec();
            row.extend([p.reserve.into(), p.by.clone().into()]);
            row.extend(p.at.to_array().map(FormCell::from));
            row
        });
        values = values
            .number("ply_reserve", first.reserve)
            .table("plies", rows.collect());
        let what = match first.ply.is_empty() {
            true => first.by.clone(),
            false => format!("{}, {}", first.ply, first.by),
        };
        let open = self.taken.iter().filter_map(Taken::walls);
        let open = open.filter_map(|w| w.plies.as_ref());
        let mut open: Vec<String> = open
            .flat_map(|p| p.left_out())
            .map(|(name, what)| format!("{what} of {name}"))
            .collect();
        open.sort_unstable();
        open.dedup();
        let (weight, text) = match first.reserve {
            f if f < 1.0 => (
                Weight::Critical,
                format!(
                    "Plies of {} give way ({what}) at {f:.2} times the loads.",
                    self.bodies[*n].name
                ),
            ),
            f if !open.is_empty() => (
                Weight::Warning,
                format!(
                    "Of what was judged, nothing gives way before {f:.2} times the loads ({what}). \
                     Not judged, since the strength is missing: {}.",
                    open.join("; ")
                ),
            ),
            f => (
                Weight::Good,
                format!("No ply gives way before {f:.2} times the loads ({what})."),
            ),
        };
        values.say(weight, text)
    }

    /// What every criterion says of the plies of each body.
    fn by_all(
        &self,
        r: &ThinResult,
        still: Option<&ThinResult>,
    ) -> Result<Vec<Vec<FormCell>>, AnalysisError> {
        let mut out = Vec::new();
        for (body, (own, range)) in self.bodies.iter().zip(self.taken.iter().zip(&r.bodies)) {
            let Some(plies) = own.walls().and_then(|w| w.plies.as_ref()) else {
                continue;
            };
            for (criterion, reserve, ply, by) in plies.by_all(r, range, still)? {
                let reserve = reserve.map_or_else(|| FormCell::from("-".to_owned()), Into::into);
                let name = FormCell::from(body.name.to_owned());
                out.push(vec![name, criterion.into(), reserve, ply.into(), by.into()]);
            }
        }
        Ok(out)
    }

    /// `still`: without the loads, where heat leaves stresses in plies.
    /// `every`: with what every criterion says.
    pub(super) fn stresses(
        &self,
        found: MixedResult,
        still: Option<&ThinResult>,
        every: bool,
    ) -> Result<Computed, AnalysisError> {
        let MixedResult { all: r, bars } = found;
        let is_far = moves_far(&r);
        let fields = Fields::of_static(r.field.clone(), false);
        let out = self.at_loads(r, (bars, still, every), fields, |values| match is_far {
            true => values.say(
                Weight::Note,
                "It moves further than half the thickness of its walls: compute it with Bends \
                 Far, which follows that.",
            ),
            false => values,
        })?;
        Ok(out)
    }

    /// The state reached and the way there.
    pub(super) fn far(&self, r: ThinFar, every: bool) -> Result<Computed, AnalysisError> {
        let ThinFar { last, kept, way } = r;
        let said = |values| with_way(values, &way, &kept);
        let fields = bent_far::fields(kept.clone());
        self.at_loads(last, (Vec::new(), None, every), fields, said)
    }

    /// The bars, what is there without the loads, and whether every criterion is
    /// told; `more` adds to the numbers and words.
    fn at_loads(
        &self,
        r: ThinResult,
        (bars, still, every): (Vec<(usize, BarMost)>, Option<&ThinResult>, bool),
        mut fields: Fields,
        more: impl FnOnce(FormValues) -> FormValues,
    ) -> Result<Computed, AnalysisError> {
        let plies = self.plies(&r, still)?;
        let field = &r.field;
        let of_body = |range: &BodyRange| {
            let own = &field.von_mises[range.nodes.clone()];
            own.iter().copied().fold(0.0, kangal_field::larger)
        };
        // One strength says nothing of plies.
        let each = r.bodies.iter().zip(self.taken).map(|(range, own)| {
            match own.walls().and_then(|w| w.plies.as_ref()) {
                Some(_) => 0.0,
                None => of_body(range),
            }
        });
        let mut each: Vec<f64> = each.collect();
        // With the shear, which the picture of a bar does not have.
        for (n, most) in &bars {
            each[*n] = each[*n].max(most.von_mises);
        }
        let most = (bars.iter().map(|b| b.1.von_mises))
            .fold(field.max_von_mises.value, kangal_field::larger);
        let error = field.error.unwrap_or(f64::NAN);
        let mut values = judge(FormValues::of(&THIN), self.bodies, &each)
            .number("max_displacement", field.max_displacement.value)
            .number("max_von_mises", most)
            .number("error", error)
            .table("reactions", reactions(self.job, &field.reactions));
        if !bars.is_empty() {
            values = values.table("bars", bar_table(self.bodies, self.taken, &bars));
        }
        values = more(self.with_plies(values, &plies));
        if every && !plies.is_empty() {
            values = values.table("criteria", self.by_all(&r, still)?);
        }
        if error > ROUGH {
            let text =
                format!("The stresses are about {error:.0} % off: make the elements smaller.");
            values = values.say(Weight::Warning, text);
        }
        let elements = field.elements;
        let count = field.nodes.len();
        if !plies.is_empty() {
            // Beside the plies there is no reserve of one.
            let mut all = vec![MOST; count];
            for (n, own, _) in plies {
                all[r.bodies[n].nodes.clone()].copy_from_slice(&own);
            }
            // They were worked out for the last state.
            if let Some(step) = fields.steps.last_mut() {
                let own = FieldValues::plain(&PLY_RESERVE, all.clone());
                step.forms.push(own);
            }
        }
        Ok(self.computed(values, fields, elements, &r.bodies, &r.thickness, r.notes))
    }

    pub(super) fn modes(&self, r: ThinModes) -> Computed {
        let field = r.field;
        let values = with_modes(FormValues::of(&THIN), &field.modes, field.mass);
        let elements = field.elements;
        let fields = Fields::of_modes(field, false);
        self.computed(values, fields, elements, &r.bodies, &r.thickness, r.notes)
    }

    /// `asked`: so many were wanted.
    pub(super) fn factors(&self, r: ThinBuckling, asked: usize) -> Computed {
        let known = Some((r.stress, self.bodies));
        let values = with_factors(FormValues::of(&THIN), &r.factors, asked, known)
            .number("max_von_mises", r.stress);
        let shapes = r.factors.into_iter().map(|f| (f.factor, f.shape));
        let fields = Fields {
            skin: Arc::new(Skin {
                nodes: r.nodes,
                triangles: r.skin,
                ..Skin::default()
            }),
            steps: Fields::shapes(shapes),
        };
        self.computed(values, fields, r.elements, &r.bodies, &r.thickness, r.notes)
    }
}
