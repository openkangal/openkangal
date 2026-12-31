// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a flow with bodies that bend in it means: how far they bend, what that does to the
//! flow, and what was not reached.

use super::asked::LITRES;
use crate::analysis::{FormCell, FormValues, ItemId, Settings, Values, Weight, FLOW_STRUCTURE};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Job, Parts};
use crate::units::{NumberFormat, Quantity};
use kangal_analysis::flow_structure::{Against, Bent};
use std::sync::Arc;

/// Angles from which the straight way a part bends in is off by about a percent, rad.
const WIDE: f64 = 0.15;
/// The part of a force that may get lost between flow and bodies before it is said.
const LOST: f64 = 1e-3;
/// Strain of a skin held at its edges beyond which it would stand much stiffer, against
/// the square of its slope.
const TAUT: f64 = 1e-3;
/// An error of the stresses, %, from which it is said.
const ROUGH: f64 = 15.0;

pub(super) struct Found {
    /// Of the fluid, kg/m³.
    pub(super) density: f64,
    pub(super) bent: Bent,
}

/// By how much `now` differs from `before`, %; `None` where nothing was.
fn change(before: f64, now: f64) -> Option<f64> {
    (before.abs() > 1e-12).then(|| 100.0 * (now / before - 1.0))
}

/// A number in a sentence.
pub(super) fn short(v: f64) -> String {
    NumberFormat::default().result(Quantity::Real, v)
}

fn percent(v: Option<f64>) -> String {
    v.map_or("-".to_owned(), |v| format!("{v:+.2} %"))
}

impl Found {
    fn against(&self) -> Vec<Vec<FormCell>> {
        let (a, b) = (&self.bent.stiff, &self.bent.bends);
        let mut out = Vec::new();
        let mut row = |what: String, stiff: f64, bends: f64| {
            out.push(vec![
                what.into(),
                stiff.into(),
                bends.into(),
                percent(change(stiff, bends)).into(),
            ]);
        };
        if let (Some(a), Some(b)) = (a.passes, b.passes) {
            row("Loss of total pressure, Pa".into(), a.0, b.0);
            row("Flow, l/min".into(), a.1 / LITRES, b.1 / LITRES);
        }
        for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
            row(format!("Force along {axis}, N"), a.force[k], b.force[k]);
        }
        for (n, (a, b)) in a.ends.iter().zip(&b.ends).enumerate() {
            let n = n + 1;
            row(format!("Opening {n}: pressure, Pa"), a.pressure, b.pressure);
            row(
                format!("Opening {n}: flow in, l/min"),
                a.volume / LITRES,
                b.volume / LITRES,
            );
        }
        out
    }

    fn values(&self, asked: &Settings) -> FormValues {
        let r = &self.bent;
        let field = &r.structure.field;
        let last = r.rounds.last().copied().unwrap_or_default();
        let mut out = FormValues::of(&FLOW_STRUCTURE)
            .number("max_displacement", field.max_displacement.value)
            .number("one_way", r.one_way)
            .number("max_von_mises", field.max_von_mises.value)
            .number("force", r.bends.force.length())
            .number("force_stiff", r.stiff.force.length())
            .number("left", last.left);
        let passes = |of: &Against| of.passes.map_or((f64::NAN, f64::NAN), |p| p);
        let (loss, flow) = passes(&r.bends);
        let (loss_stiff, flow_stiff) = passes(&r.stiff);
        out = out
            .number("loss", loss)
            .number("loss_stiff", loss_stiff)
            .number("flow", flow / LITRES)
            .number("flow_stiff", flow_stiff / LITRES)
            .table("against", self.against());
        let numbered = || (1..).zip(&r.rounds);
        let rows = numbered().map(|(n, r)| {
            let all = [f64::from(n), r.displacement, r.left, r.force.length()];
            all.map(FormCell::from).to_vec()
        });
        out = out.table("rounds", rows.collect());
        if r.rounds.len() > 1 {
            let left = numbered().map(|(n, r)| [f64::from(n), r.left]);
            out = out.chart(
                "settling",
                vec![("not agreed yet".to_owned(), left.collect())],
            );
        }
        self.said(asked, out)
    }

    fn said(&self, asked: &Settings, mut out: FormValues) -> FormValues {
        let r = &self.bent;
        let last = r.rounds.last().copied().unwrap_or_default();
        let bends = format!(
            "The flow bends the part by {} mm; past the stiff part it would ask for {} mm",
            short(last.displacement),
            short(r.one_way)
        );
        out = match r.settled {
            true => out.say(
                Weight::Good,
                match r.rounds.len() {
                    1 => format!("{bends}. Both stand still after one round."),
                    n => format!("{bends}. Both stand still after {n} rounds."),
                },
            ),
            false => out.say(
                Weight::Critical,
                format!(
                    "Not reached: after {} rounds flow and part still differ by {} mm of \
                     {} mm. Allow more rounds; if it goes up and down for ever, the part \
                     flutters or snaps over in this flow and has no state at rest.",
                    asked.count("rounds"),
                    short(last.left),
                    short(last.displacement)
                ),
            ),
        };
        if let (Some(a), Some(b)) = (r.stiff.passes, r.bends.passes) {
            out = out.say(
                Weight::Note,
                format!(
                    "Against the stiff part the loss changes by {} and the flow by {}.",
                    percent(change(a.0, b.0)),
                    percent(change(a.1, b.1))
                ),
            );
        }
        let [pushed, arrived] = r.pushed;
        let lost = (pushed - arrived).length() / pushed.length().max(f64::MIN_POSITIVE);
        out = out.say(
            if lost > LOST {
                Weight::Warning
            } else {
                Weight::Note
            },
            format!(
                "The flow pushes with ({}, {}, {}) N, and {:.3} % of it does not arrive \
                 at the parts.",
                short(pushed.x),
                short(pushed.y),
                short(pushed.z),
                100.0 * lost
            ),
        );
        if !r.flow.quality.settled {
            out = out.say(
                Weight::Warning,
                "The flow itself did not come to rest in the last round: see the notes.",
            );
        }
        let [angle, stretch] = r.turned;
        if angle > WIDE {
            out = out.say(
                Weight::Warning,
                format!(
                    "Parts of the surface turn by {:.0}°. The parts are computed as if they bent \
                     little: beyond about {:.0}° take the numbers as a direction only.",
                    angle.to_degrees(),
                    WIDE.to_degrees()
                ),
            );
        } else if stretch > TAUT {
            out = out.say(
                Weight::Warning,
                "A thin wall held all around would be stretched at this displacement and stand \
                 stiffer than computed: the displacement is too large then.",
            );
        }
        let error = r.structure.field.error.unwrap_or(0.0);
        if error > ROUGH {
            out = out.say(
                Weight::Note,
                format!("The stresses are up to {error:.0} % unsure: a finer mesh tells."),
            );
        }
        out.say(
            Weight::Note,
            "It is a state at rest of elastic parts, with the pressure around taken on every side \
             no fluid touches. Flutter, swinging and a fluid that is pressed together are not in \
             it.",
        )
    }

    pub(super) fn computed(self, asked: &Settings, job: &Job, bodies: &[ItemId]) -> Computed {
        let values = Values::Form(self.values(asked));
        let r = self.bent;
        let mut notes = r.notes;
        notes.extend(r.flow.notes);
        notes.extend(r.flow.quality.doubts);
        notes.push(format!(
            "Flow: {} cells, density {} kg/m³, Reynolds number {:.0}, {}",
            r.flow.cells,
            self.density,
            r.flow.reynolds,
            match r.flow.stirred {
                true => "turbulent",
                false => "laminar",
            }
        ));
        let field = r.structure.field;
        Computed {
            values,
            elements: field.elements,
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved_bodies(bodies, &r.structure.bodies),
                joints: Vec::new(),
                notes,
            },
            fields: Fields {
                skin: Arc::new(Skin {
                    nodes: field.nodes,
                    triangles: field.skin,
                    parabolic: job.parabolic(),
                    faces: Vec::new(),
                }),
                steps: vec![Step {
                    displacement: field.displacement,
                    von_mises: field.von_mises,
                    stress: field.stress,
                    pressure: r.pressure,
                    shear: r.shear,
                    room: Some(Arc::new(r.flow.room)),
                    ..Step::default()
                }],
            },
        }
    }
}
