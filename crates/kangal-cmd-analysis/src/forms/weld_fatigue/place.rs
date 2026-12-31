// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a Weld Toe is on the solved mesh: its plate, and the lines along
//! which its other faces meet it.

use super::why;
use crate::analysis::{Item, Load};
use crate::analysis_case::faces;
use crate::engines::{Fed, Job};
use kangal_analysis::fatigue::weld::{Plate, Toe};
use kangal_analysis::AnalysisError;
use std::ops::Range;

pub(super) struct Welded<'a> {
    pub(super) name: String,
    /// The nodes of its body among all; the numbers below count from there.
    pub(super) nodes: Range<usize>,
    pub(super) plate: Plate<'a>,
    pub(super) lines: Vec<Vec<Toe>>,
}

impl<'a> Welded<'a> {
    pub(super) fn of(
        job: &Job,
        fed: &'a Fed,
        load: &Item<Load>,
    ) -> Result<Welded<'a>, AnalysisError> {
        let on = job.a.with_groups(&load.supports, &load.groups);
        let first = on.iter().find(|s| s.edge.is_none());
        let first = first.ok_or_else(|| why(format!("{} is on no face", load.name)))?;
        let bodies = job.bodies()?;
        let own = bodies.iter().find_map(|b| {
            let plate = faces(b.solid, std::slice::from_ref(first));
            Some((b, *plate.first()?))
        });
        let (body, plate) =
            own.ok_or_else(|| why(format!("the first face of {} is gone", load.name)))?;
        let mut others = faces(body.solid, &on);
        others.retain(|f| *f != plate);
        if others.is_empty() {
            return Err(why(format!(
                "{} needs two faces of one body that meet: first the plate, then the weld or what is welded to it",
                load.name
            )));
        }
        let gone = || why("the case with the stresses has none here: compute that one again");
        let skin = &fed.fields.skin;
        let (nodes, triangles) = match body.id {
            None => ([0, skin.nodes.len()], [0, skin.triangles.len()]),
            Some(id) => {
                let solved = fed.solution.bodies.iter().find(|b| b.body == id);
                let solved = solved.ok_or_else(gone)?;
                (solved.nodes, solved.skin)
            }
        };
        let range = triangles[0]..triangles[1];
        let on_skin = skin.triangles.get(range.clone()).ok_or_else(gone)?;
        let of_faces = skin.faces.get(range).ok_or_else(gone)?;
        let start = nodes[0] as u32;
        let pick = |wanted: &dyn Fn(usize) -> bool| -> Vec<[u32; 3]> {
            let all = on_skin.iter().zip(of_faces);
            let own = all.filter(|(_, f)| wanted(**f as usize));
            own.map(|(t, _)| t.map(|n| n - start)).collect()
        };
        let plate = Plate {
            nodes: skin.nodes.get(nodes[0]..nodes[1]).ok_or_else(gone)?,
            triangles: pick(&|f| f == plate),
        };
        let lines = plate.toes(&pick(&|f| others.contains(&f)));
        if lines.is_empty() {
            return Err(why(format!(
                "the faces of {} do not meet the first one of them, the plate",
                load.name
            )));
        }
        Ok(Welded {
            name: load.name.clone(),
            nodes: nodes[0]..nodes[1],
            plate,
            lines,
        })
    }
}
