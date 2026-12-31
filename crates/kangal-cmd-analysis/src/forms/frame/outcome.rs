// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the beams gave, as the numbers, tables, charts and pictures of the
//! study.

use super::super::bent_far::{self, with_way};
use super::super::sought::{judge, reactions, with_factors, with_modes};
use crate::analysis::{FormCell, FormValues, ItemId, Line, Values, Weight, FRAME};
use crate::analysis_fields::{Fields, Skin};
use crate::analysis_structure::solved_bodies;
use crate::engines::{BodyOf, Computed, Job, Parts};
use kangal_analysis::structure::BodyRange;
use kangal_analysis::thin::bars::{
    BarPlace, BarResult, BarShape, BarsBuckling, BarsFar, BarsModes, BarsResult, BendResult,
    GroundResult, RopeResult,
};
use std::sync::Arc;

/// N·mm in a N·m.
const METRE: f64 = 1000.0;

pub(super) struct Found<'a> {
    pub(super) job: &'a Job<'a>,
    pub(super) bodies: &'a [BodyOf<'a>],
    pub(super) shapes: &'a [BarShape],
}

fn moment(p: &BarPlace) -> f64 {
    p.moments[0].hypot(p.moments[1]) / METRE
}

impl Found<'_> {
    fn sections(&self) -> Vec<Vec<FormCell>> {
        let row = |(body, shape): (&BodyOf, &BarShape)| {
            let s = &shape.section;
            vec![
                FormCell::from(body.name.to_owned()),
                shape.length().into(),
                s.area.into(),
                s.second[0].max(s.second[1]).into(),
                s.second[0].min(s.second[1]).into(),
                s.twist.into(),
            ]
        };
        self.bodies.iter().zip(self.shapes).map(row).collect()
    }

    /// Each bar at the place of its largest stress.
    fn bars(&self, all: &[BarResult]) -> Vec<Vec<FormCell>> {
        let row = |(body, bar): (&BodyOf, &BarResult)| {
            let p = bar.worst()?;
            Some(vec![
                FormCell::from(body.name.to_owned()),
                p.x.into(),
                p.tension.into(),
                moment(p).into(),
                (p.torque / METRE).into(),
                p.von_mises.into(),
            ])
        };
        self.bodies.iter().zip(all).filter_map(row).collect()
    }

    fn lines(&self, all: &[BarResult], of: impl Fn(&BarPlace) -> f64) -> Vec<Line> {
        let line = |(body, bar): (&BodyOf, &BarResult)| {
            let points = bar.places.iter().map(|p| [p.x, of(p)]).collect();
            (body.name.to_owned(), points)
        };
        self.bodies.iter().zip(all).map(line).collect()
    }

    fn computed(
        &self,
        values: FormValues,
        fields: Fields,
        elements: usize,
        ranges: &[BodyRange],
        notes: Vec<String>,
    ) -> Computed {
        // A single solid is no item of the analysis.
        let ids: Vec<ItemId> = self.bodies.iter().filter_map(|b| b.id).collect();
        Computed {
            values: Values::Form(values.table("sections", self.sections())),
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

    fn ropes(&self, all: &[RopeResult]) -> Vec<Vec<FormCell>> {
        let row = |r: &RopeResult| {
            let mut row = vec![FormCell::from(self.bodies[r.bar].name.to_owned())];
            row.extend([r.length, r.pulls[0], r.pulls[1], r.sag].map(FormCell::from));
            row
        };
        all.iter().map(row).collect()
    }

    fn pipe_bends(&self, r: &BarsResult) -> Vec<Vec<FormCell>> {
        let row = |b: &BendResult| {
            let mut row = vec![FormCell::from(self.bodies[b.bar].name.to_owned())];
            let numbers = [
                b.radius,
                b.angle,
                b.soft,
                b.moment / METRE,
                b.von_mises,
                b.times,
            ];
            row.extend(numbers.map(FormCell::from));
            row
        };
        r.bends.iter().map(row).collect()
    }

    fn in_ground(&self, r: &BarsResult) -> Vec<Vec<FormCell>> {
        let row = |g: &GroundResult| {
            let used = match g.used {
                Some(part) => FormCell::from(100.0 * part),
                None => FormCell::from("-".to_owned()),
            };
            vec![
                FormCell::from(self.bodies[g.bar].name.to_owned()),
                g.way.into(),
                g.push.into(),
                used,
            ]
        };
        r.ground.iter().map(row).collect()
    }

    pub(super) fn stresses(&self, r: BarsResult) -> Computed {
        let elements = r.field.elements;
        let values = self.at_loads(&r);
        let fields = Fields::of_static(r.field, false);
        self.computed(values, fields, elements, &r.bodies, r.notes)
    }

    /// The state reached and the way there.
    pub(super) fn far(&self, r: BarsFar) -> Computed {
        let mut values = with_way(self.at_loads(&r.last), &r.way, &r.kept);
        if !r.ropes.is_empty() {
            values = values.table("ropes", self.ropes(&r.ropes));
        }
        let elements = r.last.field.elements;
        let fields = bent_far::fields(r.kept);
        self.computed(values, fields, elements, &r.last.bodies, r.last.notes)
    }

    fn at_loads(&self, r: &BarsResult) -> FormValues {
        let most = |b: &BarResult| b.worst().map_or(0.0, |p| p.von_mises);
        let each: Vec<f64> = r.bars.iter().map(most).collect();
        let mut out = judge(FormValues::of(&FRAME), self.bodies, &each)
            .number("max_displacement", r.field.max_displacement.value)
            // With the shear, which the picture does not have.
            .number(
                "max_von_mises",
                each.iter().copied().fold(0.0, kangal_field::larger),
            )
            .table("bars", self.bars(&r.bars))
            .table("reactions", reactions(self.job, &r.field.reactions))
            .chart("stress", self.lines(&r.bars, |p| p.von_mises))
            .chart("moment", self.lines(&r.bars, moment));
        if !r.bends.is_empty() {
            out = out.table("pipe_bends", self.pipe_bends(r));
        }
        if !r.ground.is_empty() {
            out = out.table("in_ground", self.in_ground(r));
        }
        match &r.stiff {
            Some(text) => out.say(Weight::Warning, format!("{text}.")),
            None => out,
        }
    }

    pub(super) fn modes(&self, r: BarsModes) -> Computed {
        let field = r.field;
        let values = with_modes(FormValues::of(&FRAME), &field.modes, field.mass);
        let elements = field.elements;
        let fields = Fields::of_modes(field, false);
        self.computed(values, fields, elements, &r.bodies, r.notes)
    }

    /// `asked`: so many were wanted.
    pub(super) fn factors(&self, r: BarsBuckling, asked: usize) -> Computed {
        let values = with_factors(FormValues::of(&FRAME), &r.factors, asked, None);
        let shapes = r.factors.into_iter().map(|f| (f.factor, f.shape));
        let fields = Fields {
            skin: Arc::new(Skin {
                nodes: r.nodes,
                triangles: r.skin,
                ..Skin::default()
            }),
            steps: Fields::shapes(shapes),
        };
        self.computed(values, fields, r.elements, &r.bodies, r.notes)
    }
}
