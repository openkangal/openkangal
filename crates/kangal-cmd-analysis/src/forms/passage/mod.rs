// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blade Passage study (docs/design/blade-passage.md): the flow through a fan or a
//! pump wheel in one of its passages, or through several rows of blades one behind the
//! other. What it asks for and gives is `kangal_model::analysis::PASSAGE`.

mod asked;
mod groups;
mod outcome;
mod read;
mod stage;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{SolvedBody, PASSAGE};
use crate::engines::{not_from_mesh, BodyOf, Job, OnBodies, Outcome};
use kangal_analysis::flow::{compute_ring, compute_rows, rows_in_turns, OfWalls};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Watch};
use kangal_kernel::brep::Solid;

struct PassageEngine;

/// m³/h in a m³/s.
const HOURS: f64 = 3600.0;

/// Where the body `b` stands in the fields; none for a single solid.
fn solved(b: &BodyOf, [nodes, skin]: &[[usize; 2]; 2]) -> Option<SolvedBody> {
    Some(SolvedBody {
        body: b.id?,
        nodes: *nodes,
        skin: *skin,
    })
}

/// Hands `run` the flow of the study at its own point, to be computed for any temperature
/// of the walls. `given`: faces of the bodies of the study that keep one, K.
pub(crate) fn in_turns<T>(
    job: &Job,
    given: &[(BodyFace, f64)],
    stopped: fn() -> bool,
    run: &mut dyn FnMut(&mut OfWalls) -> Result<T, AnalysisError>,
) -> Result<T, AnalysisError> {
    let own = job.study.kind.form().filter(|f| f.of.id == PASSAGE.id);
    let own = own.ok_or(AnalysisError::BadInput("the flow"))?;
    let bodies = job.bodies()?;
    let groups = groups::groups(job, &own.settings, &bodies)?;
    let cases = groups::cases(job, &own.settings, &bodies, &groups)?;
    let solids: Vec<&Solid> = bodies.iter().map(|b| &b.solid.solid).collect();
    rows_in_turns(&cases, &solids, given, stopped, run)
}

impl OnBodies for PassageEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let own = job.study.kind.form().filter(|f| f.of.id == PASSAGE.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the passage"))?;
        let s = &own.settings;
        let groups = groups::groups(job, s, bodies)?;
        let cases = groups::cases(job, s, bodies, &groups)?;
        let speeds = asked::speeds(s);
        // Of a gas the last pressure, else the flow of the study.
        let flow = s.get("flow") / HOURS;
        if let ([case], [_]) = (&cases[..], &speeds[..]) {
            let found = compute_ring(case, watch)?;
            let own = groups[0].bodies.iter().zip(&found.skins.of_bodies);
            let parts = own.filter_map(|(b, r)| solved(&bodies[*b], r)).collect();
            let flow = match (&case.pressed, found.points.last()) {
                (Some(_), Some(last)) => last.flow,
                _ => flow,
            };
            let mut out = outcome::computed(case, flow, found, parts);
            out.parts.notes.extend(not_from_mesh(job));
            return Ok(out);
        }
        let mut found = compute_rows(&cases, &speeds, watch)?;
        // The rows know the bodies in an order of their own.
        let which = |solid: &&Solid| {
            let own = bodies
                .iter()
                .position(|b| std::ptr::eq(&b.solid.solid, *solid));
            own.ok_or(AnalysisError::BadInput("the bodies of the rows"))
        };
        let order: Vec<usize> = found.bodies.iter().map(which).collect::<Result<_, _>>()?;
        let ranges = order.iter().zip(&found.skins.of_bodies);
        let parts = ranges.filter_map(|(b, r)| solved(&bodies[*b], r)).collect();
        for p in &mut found.points {
            for piece in p.walls.iter_mut().flat_map(|w| &mut w.pieces) {
                piece.body = order[piece.body as usize] as u32;
            }
        }
        let mut out = stage::computed(&cases[0], s.get("speed"), flow, found, parts);
        out.parts.notes.extend(not_from_mesh(job));
        Ok(out)
    }
}
