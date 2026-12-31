// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of blades whose walls are as warm as another computation finds them, again and
//! again until both agree (docs/design/heat.md, "With a flow").

use super::super::PER_MM;
use super::joined::Joining;
use super::march::{Duty, March};
use super::rows::{line_up, whole};
use super::{check, Passage, RingCase};
use crate::structure::BodyFace;
use crate::{AnalysisError, Watch};
use kangal_field::{WallMap, WallState};
use kangal_flow::{ByPlace, WallHeat};
use kangal_geom::brep::Solid;
use std::collections::BTreeMap;
use std::sync::Arc;

/// How warm the walls are, by the numbers the bodies have for who tells it.
pub(super) struct Told {
    map: Arc<WallMap>,
    /// Faces of one temperature, K.
    given: BTreeMap<(u32, u32), f64>,
    /// Of each row the numbers of its bodies.
    names: Vec<Vec<u32>>,
}

/// The same for one row.
#[derive(Clone)]
pub(super) struct WarmRow {
    pub told: Arc<Told>,
    pub row: usize,
}

impl WarmRow {
    /// Of a face of a body of this row; `None`: nothing is told of it.
    pub fn heat(&self, (body, face): (u32, u32)) -> Option<WallHeat> {
        let told = &self.told;
        let body = *told.names.get(self.row)?.get(body as usize)?;
        if let Some(t) = told.given.get(&(body, face)) {
            return Some(WallHeat::Temperature(*t));
        }
        told.map.at(body, face, [0.0; 3])?;
        let map = told.map.clone();
        Some(WallHeat::TemperatureBy(ByPlace(Arc::new(move |p| {
            let found = map.at(body, face, (p / PER_MM).to_array());
            found.map_or(f64::NAN, |v| v.temperature)
        }))))
    }
}

/// Computes the flow for a temperature of the walls.
pub type OfWalls<'f> = dyn FnMut(&WallState) -> Result<WallState, AnalysisError> + 'f;

/// Hands `run` the flow through `cases` at their last pressure behind, to be computed for
/// as many states of the walls as it takes; each begins from the one before. `bodies`:
/// all bodies of the rows, whose places in this list are their numbers in the states and
/// in `given`: faces that keep one temperature, K. What neither tells stays as the cases
/// have it.
pub fn rows_in_turns<T>(
    cases: &[RingCase],
    bodies: &[&Solid],
    given: &[(BodyFace, f64)],
    stopped: fn() -> bool,
    run: &mut dyn FnMut(&mut OfWalls) -> Result<T, AnalysisError>,
) -> Result<T, AnalysisError> {
    // The rounds have no end that could be told: only stopping counts.
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped,
    };
    cases.iter().try_for_each(check)?;
    let first = cases
        .first()
        .ok_or(AnalysisError::BadInput("the rows of blades"))?;
    let gas = first.pressed.as_ref().filter(|p| p.walls.is_some());
    let gas = gas.ok_or_else(|| {
        AnalysisError::Condition("the flow was computed without heat at its walls".into())
    })?;
    let own = line_up(cases)?;
    let mut passages = Vec::with_capacity(own.len());
    for (_, case) in &own {
        passages.push(Passage::new(case, &mut watch)?);
    }
    let number = |solid: &Solid| {
        let place = bodies.iter().position(|b| std::ptr::eq(*b, solid));
        place
            .map(|n| n as u32)
            .ok_or(AnalysisError::BadInput("the bodies of the rows"))
    };
    let names: Vec<Vec<u32>> = (own.iter())
        .map(|(_, c)| c.bodies.iter().map(|b| number(b)).collect())
        .collect::<Result<_, _>>()?;
    let joining = Joining::new(&passages);
    let given: BTreeMap<(u32, u32), f64> = (given.iter())
        .map(|(f, t)| ((f.body as u32, f.face as u32), *t))
        .collect();
    let behind = gas.behind.last().copied();
    let duty = Duty::Against(gas, behind.ok_or(AnalysisError::BadInput("the pressure"))?);
    let mut march = March::new(&passages, &duty);
    let mut flow = |walls: &WallState| {
        march.walls = Some(Arc::new(Told {
            map: Arc::new(WallMap::new(walls)),
            given: given.clone(),
            names: names.clone(),
        }));
        let agreed = march.point(&duty, &mut watch)?;
        let point = whole(first, 1.0, agreed, &passages, &joining);
        let mut out = point
            .walls
            .ok_or(AnalysisError::BadInput("the walls of the rows"))?;
        for piece in &mut out.pieces {
            let (row, body) = joining.bodies[piece.body as usize];
            piece.body = names[row][body];
        }
        Ok(out)
    };
    run(&mut flow)
}
