// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow through a Part and Flow around a Part (docs/design/flow-case.md):
//! `input.rs` makes a case of `kangal_analysis::flow` of what the document says,
//! `values.rs` numbers and fields of its result, `moved.rs` is for parts that move in it.

pub(super) mod adjoint;
mod air;
mod grains;
mod ice;
mod input;
mod matter;
mod moved;
mod pushed_part;
mod sizes;
mod values;
mod wheels;
mod zones;

pub(super) use input::case;
pub(crate) use input::{faces, more_of, passes};
pub(crate) use sizes::{not_from_mesh, unused as unused_sizes, Sizes};
pub(crate) use values::step;
pub(super) use zones::parted_as_drawn;

use super::{BodyOf, Computed, Fed, Job, OnBodies, Outcome, Parts};
use crate::analysis::{FlowZone, Load, Study};
use kangal_analysis::flow::{compute_flow, compute_positions, FlowCase};
use kangal_analysis::Watch;

pub(super) struct FlowEngine;

impl OnBodies for FlowEngine {
    fn stages(&self, study: &Study) -> usize {
        let positions = study.loads.iter().map(|l| match l.what {
            Load::Zone(FlowZone::Rotor { positions, .. }) => positions as usize,
            _ => 1,
        });
        moved::steps(study).unwrap_or(2 * positions.max().unwrap_or(1))
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let (kept, zones) = zones::parted(job, bodies)?;
        let walls: Vec<BodyOf> = kept.iter().map(|b| bodies[*b].clone()).collect();
        let case: FlowCase = input::case(job, &walls, zones)?;
        let movers = moved::movers(job, &walls, case.fluid.density)?;
        let asked = wheels::positions(job, bodies)?;
        if !movers.is_empty() {
            return moved::computed(job, &walls, case, movers, watch);
        }
        let (mut out, about) = match &asked {
            Some(a) => {
                let count = (a.positions, a.blades);
                let (out, all) = compute_positions(&case, a.zone, count, watch)?;
                (out, wheels::of_positions(a, &all))
            }
            None => (compute_flow(&case, watch)?, Vec::new()),
        };
        // Others know the bodies by their place in the study.
        for piece in &mut out.walls.pieces {
            piece.body = kept[piece.body as usize] as u32;
        }
        let mut notes = about;
        notes.extend(wheels::of_discs(job, bodies, &case, &out));
        notes.extend(out.notes.iter().cloned());
        notes.extend(input::remarks(job, &case));
        notes.extend(out.quality.doubts.iter().cloned());
        Ok(Computed {
            values: values::values(job, &case, &out),
            elements: out.cells,
            meshes: Vec::new(),
            parts: Parts {
                bodies: values::ranges(&walls, &out),
                joints: Vec::new(),
                notes,
            },
            fields: values::fields(out),
        })
    }
}
