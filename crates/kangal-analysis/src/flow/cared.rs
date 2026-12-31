// SPDX-License-Identifier: AGPL-3.0-or-later
//! Smaller cells where one result cares for them: rounds of the flow, the weights of its
//! balances, and cells halved where these say that the result is still in doubt
//! (docs/design/adjoint-flow.md, "Cells for one number").

use super::begins::short;
use super::case::FlowCase;
use super::compute::{told, FlowRoom};
use super::follow::Follows;
use super::RoomError;
use crate::told_stages::flow_rounds;
use crate::{AnalysisError, Stage, Watch};
use glam::DVec3;
use kangal_flow::{
    Change, Fineness, FlowError, Goal, Marks, Mesh, Movable, Options, Start, Weighed,
};

/// Cells the flow is only looked at in may be so many times as many as it is computed in.
const LOOKED_AT: usize = 4;
/// Neighbours of halved cells are halved too: they get the rest of what there may be.
const FOR_ITSELF: f64 = 0.8;

/// The cells of a case whose walls can be thought to move, and where they are asked for the
/// same cells halved; `None`: they would be too many or could not be made.
pub(super) struct Made<'a> {
    pub room: FlowRoom<'a>,
    pub movable: Movable,
    halved: Option<Mesh>,
    /// Why there are none though they were asked for.
    why: Option<FlowError>,
}

impl<'a> Made<'a> {
    pub fn new(
        case: &'a FlowCase<'a>,
        marks: &[(DVec3, f64)],
        weighed: bool,
        watch: &mut Watch,
    ) -> Result<Made<'a>, AnalysisError> {
        let marks = Marks::new(marks.to_vec());
        let (mut found, mut why) = (None, None);
        let room = FlowRoom::with(case, watch, |walls, room, fine, stopped| {
            let fine = Fineness {
                layers: None,
                marks: marks.clone(),
                ..fine.clone()
            };
            let movable = Movable::build(walls, room, &fine, stopped)?;
            let region = movable.region.clone();
            let halved = match weighed {
                true => {
                    let most = LOOKED_AT.saturating_mul(fine.allowed);
                    match movable.halved(walls, room, &fine, most, stopped) {
                        Err(FlowError::Stopped) => return Err(FlowError::Stopped),
                        halved => halved.map_err(|e| why = Some(e)).ok(),
                    }
                }
                false => None,
            };
            found = Some((movable, halved));
            Ok(region)
        })?;
        let (movable, halved) = found.ok_or(AnalysisError::BadInput("the cells"))?;
        Ok(Made {
            room,
            movable,
            halved,
            why,
        })
    }

    /// Computes the flow and how the result behind `goal` changes with its walls.
    pub fn change(
        &self,
        goal: &Goal,
        start: Option<Start>,
        watch: &mut Watch,
    ) -> Result<(Change, Option<Weighed>), AnalysisError> {
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let own = self.room.solver_case(None)?;
        let options = Options {
            rounds: self.room.case.rounds,
            start,
            ..Options::default()
        };
        let stopped = watch.stopped;
        let mut inner = kangal_flow::Watch {
            stopped: &stopped,
            round: &mut flow_rounds(options.tolerance),
        };
        let walls = &*self.room.walls;
        let done = match &self.halved {
            Some(new) => (self.movable)
                .weighed((walls, new), &own, &options, goal, &mut inner)
                .map(|(change, weighed)| (change, Some(weighed))),
            None => (self.movable)
                .change(walls, &own, &options, goal, &mut inner)
                .map(|change| (change, None)),
        };
        done.map_err(|e| told(RoomError::Flow(e)))
    }
}

/// What came out of one set of cells.
#[derive(Clone, Copy, Debug)]
struct Seen {
    cells: usize,
    value: f64,
    /// As it would be in cells half as large, and the doubt of that.
    mended: Option<(f64, f64)>,
}

impl Seen {
    fn of(made: &Made, change: &Change, weighed: Option<&Weighed>) -> Seen {
        Seen {
            cells: made.movable.region.mesh.fluid,
            value: change.value,
            mended: weighed.map(|w| (w.mended, w.doubt())),
        }
    }

    /// Is the result known to this part of it?
    fn stands(&self, within: f64) -> bool {
        let band = within * self.value.abs();
        (self.mended).is_some_and(|(m, doubt)| (m - self.value).abs() < band && doubt < band)
    }
}

/// Goes on from the first cells, `made` with halved ones, to smaller ones where the result
/// behind `goal` cares for them. What it did is told, with the result in `unit`.
pub(super) fn refined<'a>(
    case: &'a FlowCase<'a>,
    follows: &Follows,
    mut made: Made<'a>,
    (goal, unit): (&dyn Fn(&FlowRoom) -> Result<Goal, AnalysisError>, &str),
    watch: &mut Watch,
) -> Result<(Made<'a>, Change, Vec<String>), AnalysisError> {
    let (mut change, mut weighed) = made.change(&goal(&made.room)?, None, watch)?;
    let mut seen = vec![Seen::of(&made, &change, weighed.as_ref())];
    let mut marks: Vec<(DVec3, f64)> = Vec::new();
    let mut notes = Vec::new();
    let halvings = (follows.deep + case.cells.at_walls).min(16);
    let least = made.room.fine.near / f64::from(1u32 << halvings);
    for _ in 0..follows.rounds {
        let Some(w) = &weighed else {
            break;
        };
        if seen[seen.len() - 1].stands(follows.within) {
            break;
        }
        let region = &made.movable.region;
        let more = case.cells.most.saturating_sub(region.mesh.cells());
        let which = w.worst(&region.cubes, least, (FOR_ITSELF * more as f64) as usize);
        if which.is_empty() {
            notes.push(format!(
                "No more cells were made smaller: there may be {} of them, and each is halved up \
                 to {} times",
                case.cells.most, follows.deep
            ));
            break;
        }
        let half = |c: &usize| (region.mesh.centre[*c], 0.5 * region.cubes[*c]);
        marks.extend(which.iter().map(half));
        let next = Made::new(case, &marks, true, watch).and_then(|new| {
            let mesh = &new.movable.region.mesh;
            let start = change
                .flow
                .carried_over(&region.mesh, mesh, &*new.room.walls);
            let goal = goal(&new.room)?;
            let (change, weighed) = new.change(&goal, Some(start), watch)?;
            Ok((new, change, weighed))
        });
        match next {
            Ok(next) => (made, change, weighed) = next,
            Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
            Err(e) => {
                notes.push(format!(
                    "The cells were not made smaller once more, so the result is that of the \
                     cells before: {e}"
                ));
                break;
            }
        }
        seen.push(Seen::of(&made, &change, weighed.as_ref()));
    }
    let mut all = say(&seen, unit);
    // Also after the last round, or nobody learns that the last cells were not judged.
    if weighed.is_none() {
        let why = (made.why.take()).map_or(String::new(), |e| format!(" ({})", told(e.into())));
        all.push(format!(
            "Whether the result wants smaller cells still could not be looked at: these cells \
             could not be halved{why}"
        ));
    }
    all.extend(notes);
    Ok((made, change, all))
}

fn say(seen: &[Seen], unit: &str) -> Vec<String> {
    let list = |of: &dyn Fn(&Seen) -> String| seen.iter().map(of).collect::<Vec<_>>().join(", ");
    let mut out = Vec::new();
    if seen.len() > 1 {
        out.push(format!(
            "The cells were made smaller where this result cares for them: {} of them, with {} \
             {unit}. They are for this one alone: another result, and the picture, can be worse \
             in them than in even cells",
            list(&|s| s.cells.to_string()),
            list(&|s| short(s.value))
        ));
    }
    let last = (seen.iter().rev()).find_map(|s| Some((s.cells, s.value, s.mended?)));
    if let Some((cells, value, (mended, doubt))) = last {
        let mut text = format!(
            "In cells half as large the result would be about {} {unit}, estimated without \
             computing the flow in them",
            short(mended)
        );
        if value != 0.0 {
            text += &format!(
                ": {:.1} % from what it is here; the cells differ by {:.1} % on that",
                100.0 * ((mended - value) / value).abs(),
                100.0 * (doubt / value).abs()
            );
        }
        if seen.last().is_some_and(|s| s.mended.is_none()) {
            text += &format!(
                ". This was told in {cells} cells, before the last were made: \"here\" is {} \
                 {unit}",
                short(value)
            );
        }
        out.push(text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_stands_when_both_doubts_are_small() {
        let of = |mended: f64, doubt: f64| Seen {
            cells: 8,
            value: -100.0,
            mended: Some((mended, doubt)),
        };
        assert!(of(-100.5, 0.5).stands(0.01));
        assert!(!of(-102.0, 0.5).stands(0.01) && !of(-100.5, 2.0).stands(0.01));
        let unknown = Seen {
            mended: None,
            ..of(0.0, 0.0)
        };
        assert!(!unknown.stands(0.01));
    }

    #[test]
    fn what_was_done_is_told_with_numbers() {
        let of = |cells, value, mended| Seen {
            cells,
            value,
            mended: Some((mended, 0.02)),
        };
        let text = say(&[of(100, 12.0, 11.0), of(190, 10.0, 9.9)], "Pa").join(" ");
        for part in ["100, 190", "Pa", "about 9.9", "1.0 %", "0.2 %"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert_eq!(say(&[of(100, 12.0, 11.0)], "Pa").len(), 1);
        // The last cells were not judged: what the ones before said is told as theirs.
        let last = Seen {
            mended: None,
            ..of(190, 10.0, 0.0)
        };
        let text = say(&[of(100, 12.0, 11.0), last], "Pa").join(" ");
        assert!(
            text.contains("about 11") && text.contains("in 100 cells"),
            "{text}"
        );
    }
}
