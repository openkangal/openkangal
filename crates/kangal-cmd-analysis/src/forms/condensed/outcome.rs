// SPDX-License-Identifier: AGPL-3.0-or-later
//! The condensed part as the numbers, tables, pictures and the file of its
//! study.

use super::{refuse, BEYOND};
use crate::analysis::{FormCell, FormValues, ItemId, Settings, Values, Weight, CONDENSED};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Job, Parts};
use kangal_analysis::structure::{skin_of, CondensedPart};
use kangal_analysis::{AnalysisError, Meshed};
use kangal_condensed::{damping, CondenseError, StateForm, Stored};
use std::sync::Arc;

/// A frequency further off than this is said, %.
const OFF: f64 = 1.0;
/// The ending of the file.
const ENDING: &str = "mtx";

pub(super) struct Found<'a> {
    pub settings: &'a Settings,
    /// Of the kept places.
    pub names: Vec<String>,
    pub notes: Vec<String>,
    pub part: CondensedPart,
}

impl Found<'_> {
    fn stored(&self) -> Result<Stored, CondenseError> {
        let p = &self.part;
        let ratio = 0.01 * self.settings.get("damping");
        let damping = damping(&p.stiffness, &p.mass, ratio)?;
        let state = match self.settings.is_on("state") {
            true => {
                let on: Vec<usize> = (0..6 * p.places.len()).collect();
                Some(StateForm::of(&p.stiffness, &p.mass, &damping, &on, &on)?)
            }
            false => None,
        };
        let at = p.places.iter().map(|at| at.to_array());
        Ok(Stored {
            places: self.names.iter().cloned().zip(at).collect(),
            stiffness: p.stiffness.clone(),
            mass: p.mass.clone(),
            damping,
            ratio,
            bending: p.bending.clone(),
            state,
        })
    }

    /// The largest part a shown frequency is too high, %.
    fn off(&self) -> Option<f64> {
        let all = self.part.motions.iter().map(|m| 100.0 * m.too_high);
        all.reduce(f64::max)
    }

    fn values(&self) -> Result<FormValues, AnalysisError> {
        let p = &self.part;
        let stored = self.stored().map_err(|e| refuse(e.to_string()))?;
        let motions = p.motions.iter();
        let motions = motions.map(|m| vec![m.frequency.into(), (100.0 * m.too_high).into()]);
        let places = self.names.iter().zip(&p.places);
        let places = places.map(|(name, at)| {
            let at = at.to_array().map(FormCell::from);
            std::iter::once(name.clone().into()).chain(at).collect()
        });
        let mut out = FormValues::of(&CONDENSED)
            .number("kept", p.mass.size as f64)
            .number("before", p.unknowns as f64)
            .table("motions", motions.collect())
            .table("places", places.collect())
            .with_file(ENDING, stored.text());
        if let Some(first) = p.motions.first() {
            out = out.number("lowest", first.frequency);
        }
        if let Some(off) = self.off() {
            out = out.number("too_high", off);
        }
        if let Some(next) = p.left_out {
            out = out.number("left_out", next);
        }
        for (weight, text) in self.said() {
            out = out.say(weight, text);
        }
        Ok(out)
    }

    fn said(&self) -> Vec<(Weight, String)> {
        let p = &self.part;
        let mut out = vec![(
            Weight::Good,
            format!(
                "{} of {} unknowns are left: three ways and three turns of each kept place, {} \
                 motions, and a shape for each load.",
                p.mass.size,
                p.unknowns,
                p.kept.len()
            ),
        )];
        if let Some(off) = self.off().filter(|off| *off > OFF) {
            out.push((
                Weight::Warning,
                format!(
                    "Its frequencies are up to {off:.1} % too high: keep more motions or raise \
                     the highest frequency."
                ),
            ));
        }
        if let Some(next) = p.left_out {
            out.push((
                Weight::Note,
                format!(
                    "The first motion left out is at {next:.0} Hz: trust it up to about {:.0} Hz.",
                    next / BEYOND
                ),
            ));
        }
        out
    }

    /// `bodies`: the one body, when the analysis lists its bodies.
    pub(super) fn computed(
        self,
        job: &Job,
        meshed: &Meshed,
        bodies: &[ItemId],
    ) -> Result<Computed, AnalysisError> {
        let values = Values::Form(self.values()?);
        let drawn = skin_of(&[meshed]);
        let mut notes = self.notes;
        notes.extend(self.part.notes);
        let step = |m: kangal_analysis::structure::OwnMotion| Step {
            at: m.frequency,
            displacement: m.shape,
            ..Step::default()
        };
        Ok(Computed {
            values,
            elements: meshed.elements(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved_bodies(bodies, &drawn.bodies),
                joints: Vec::new(),
                notes,
            },
            fields: Fields {
                skin: Arc::new(Skin {
                    nodes: drawn.nodes,
                    triangles: drawn.triangles,
                    parabolic: job.parabolic(),
                    faces: Vec::new(),
                }),
                steps: self.part.motions.into_iter().map(step).collect(),
            },
        })
    }
}
