// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body of plies as the walls of a thin part (docs/design/composites.md, "A
//! study takes over a layup"): the elements lie on the surface of the layup,
//! each with the plies over it and the directions their fibres have there.

use super::wound::wind;
use crate::analysis::Settings;
use crate::build::Shape;
pub(super) use crate::engines::plies::left_out;
use crate::engines::plies::{criterion, Laying};
use crate::engines::Job;
use crate::layup::Laid;
use glam::DVec3;
use kangal_analysis::laid::{mesh_laid, middles, LaidShell, Weakest};
use kangal_analysis::structure::BodyRange;
use kangal_analysis::thin::{ThinMesh, ThinResult, Wall};
use kangal_analysis::{AnalysisError, MeshSpec, Watch};
use kangal_composite::failure::Criterion;
use kangal_composite::Surroundings;
use std::sync::Arc;

/// The largest reserve that is told: beyond it a ply is as good as unloaded.
pub(super) const MOST: f64 = 100.0;

/// The ply that gives way first.
pub(super) struct FirstPly {
    /// The factor on the loads.
    pub(super) reserve: f64,
    /// In the middle of the element it is in, mm.
    pub(super) at: DVec3,
    /// Its name in the layup; empty for the faces of a sandwich as a whole.
    pub(super) ply: String,
    /// What gives way, in words.
    pub(super) by: String,
}

/// The plies on the elements of a body.
pub(in crate::forms) struct Plies {
    shell: LaidShell,
    laid: Arc<Laid>,
    /// The middle of each element.
    middles: Vec<DVec3>,
    criterion: Criterion,
    /// Heat or the cure leaves stresses in them without any load.
    pub(super) strained: bool,
    /// What the user should know, in words.
    pub(super) notes: Vec<String>,
}

const NO_LAYUP: &str = "the body has no Layup with a solid: its walls cannot be taken from plies";
const MORE: &str = "the body holds more than the plies of one Layup: put the Layup into a body of \
                    its own";

fn refused(e: impl std::fmt::Display) -> AnalysisError {
    AnalysisError::Condition(e.to_string())
}

impl Plies {
    /// Whether `solid` has a layup the walls can come from.
    pub(super) fn are_on(job: &Job, solid: &Shape) -> bool {
        job.source.layup(solid.feature).is_some()
    }

    /// The walls of `solid`, on elements as large as `sizes` says.
    pub(super) fn on(
        job: &Job,
        solid: &Shape,
        sizes: &MeshSpec,
        asked: &Settings,
        watch: &mut Watch,
    ) -> Result<(ThinMesh, Plies), AnalysisError> {
        let body = job.source.layup(solid.feature);
        let body = body.ok_or_else(|| refused(NO_LAYUP))?;
        let [under, over] = body.faces(solid).ok_or_else(|| refused(MORE))?;
        // What is wound follows the winding, not a cloth.
        let is_wound = asked.is_on("wound");
        let laying = match asked.with("draped", 0.0).filter(|_| is_wound) {
            Some(flat) => Laying::new(body, &flat)?,
            None => Laying::new(body, asked)?,
        };
        let mut mesh = mesh_laid(&solid.solid, &under, sizes, watch)?;
        let centres: Vec<_> = middles(&mesh).into_iter().map(|m| m.0).collect();
        let (mut cells, mut notes) = laying.on(&centres)?;
        let Laying { laid, around, .. } = laying;
        let mut reach = 0.0;
        if is_wound {
            // The faces over the plies are where the plies as drawn end.
            let thick = (laid.plies.iter())
                .map(|p| (p.layer.thickness).unwrap_or(laid.materials[p.layer.material].thickness));
            reach = thick.sum();
            notes.extend(wind(
                &mut cells,
                &centres,
                (solid, &under[..]),
                &laid.materials,
                asked,
            )?);
        }
        let shell = LaidShell::lay(
            &mut mesh,
            &solid.solid,
            (&over[..], reach),
            cells,
            &laid.materials,
            &around,
        )?;
        let plies = Plies {
            shell,
            laid,
            middles: centres,
            criterion: criterion(asked),
            strained: around != Surroundings::default(),
            notes,
        };
        Ok((mesh, plies))
    }

    /// What is not judged since a strength is missing.
    pub(super) fn left_out(&self) -> Vec<(String, &'static str)> {
        left_out(&self.laid)
    }

    /// Where the elements of `body`, which are these plies, begin among the
    /// shells.
    fn first(r: &ThinResult, body: &BodyRange) -> Result<usize, AnalysisError> {
        let under = r.under.get(body.skin.clone());
        let first = under.and_then(|u| u.iter().min().copied());
        first
            .map(|n| n as usize)
            .ok_or(AnalysisError::BadInput("the skin of the plies"))
    }

    fn name(&self, ply: Option<usize>) -> String {
        ply.and_then(|n| self.laid.names.get(n).cloned())
            .unwrap_or_default()
    }

    /// The weakest place by every criterion: its name, the reserve (`None`: not
    /// judged), the ply and what gives way, or why it was not judged.
    pub(super) fn by_all(
        &self,
        r: &ThinResult,
        body: &BodyRange,
        still: Option<&ThinResult>,
    ) -> Result<Vec<(String, Option<f64>, String, String)>, AnalysisError> {
        let first = Plies::first(r, body)?;
        let all = (self.shell).by_all(&r.model, &r.rest, still.map(|s| &s.rest), first);
        let row = |own: kangal_analysis::laid::ByCriterion| {
            let name = own
                .criterion
                .map_or("Between the layers, cores", |c| c.name());
            let (reserve, ply, by) = match own.found {
                Ok(Some((_, w))) => (
                    Some(w.reserve.factor.min(MOST)),
                    self.name(w.ply),
                    w.reserve.mode.to_string(),
                ),
                Ok(None) => (None, String::new(), "not judged".to_owned()),
                Err(why) => (None, String::new(), format!("not judged: {why}")),
            };
            (name.to_owned(), reserve, ply, by)
        };
        Ok(all.into_iter().map(row).collect())
    }

    pub(super) fn wall(&self) -> Wall {
        self.shell.wall()
    }

    /// The reserve on each node of `body`, which are these plies in `r`: that
    /// of the weakest element around it, and the least of all. `still`: the
    /// state without the loads that grow, where heat leaves stresses.
    pub(super) fn reserves(
        &self,
        r: &ThinResult,
        body: &BodyRange,
        still: Option<&ThinResult>,
    ) -> Result<(Vec<f64>, FirstPly), AnalysisError> {
        let still = still.map(|s| &s.rest);
        let gone = AnalysisError::BadInput("the skin of the plies");
        let under = r.under.get(body.skin.clone()).ok_or(gone)?;
        let first = Plies::first(r, body)?;
        let found = (self.shell).reserves(&r.model, &r.rest, still, first, self.criterion)?;
        let mut on_nodes = vec![MOST; body.nodes.len()];
        for (corners, element) in r.field.skin[body.skin.clone()].iter().zip(under) {
            let own = found[*element as usize - first].reserve.factor;
            for c in corners {
                let node = &mut on_nodes[*c as usize - body.nodes.start];
                *node = node.min(own);
            }
        }
        let by = |a: &(usize, &Weakest), b: &(usize, &Weakest)| {
            a.1.reserve.factor.total_cmp(&b.1.reserve.factor)
        };
        let (element, least) = (found.iter().enumerate())
            .min_by(by)
            .ok_or(AnalysisError::BadInput("the elements"))?;
        Ok((
            on_nodes,
            FirstPly {
                reserve: least.reserve.factor.min(MOST),
                at: self.middles[element],
                ply: self.name(least.ply),
                by: least.reserve.mode.to_string(),
            },
        ))
    }
}
