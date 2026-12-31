// SPDX-License-Identifier: AGPL-3.0-or-later
//! A load that is a closed room: faces of one or more bodies go round it, and
//! the gas or liquid in it presses on them by the volume that is left
//! (docs/design/closed-rooms.md). A nonlinear case and a blow know it.

use super::check::{known, refuse};
use super::loose::by_body;
use super::{BodyFace, Structure};
use crate::supports::sides;
use crate::AnalysisError;
use kangal_fe::nonlinear::{Room, RoomState};
use kangal_fe::rooms::Sides;
pub use kangal_fe::rooms::{Filling, Hole, AIR};
use kangal_field::Mesh;
use kangal_impact::RoomMost;

/// A gas or a liquid closed in by faces.
#[derive(Clone, Debug, PartialEq)]
pub struct ClosedRoom {
    /// What it is called in messages.
    pub name: String,
    /// All the faces round it, also of several bodies.
    pub faces: Vec<BodyFace>,
    pub filling: Filling,
    /// MPa above the pressure outside when it is full, and that one, absolute.
    pub over: f64,
    pub outside: f64,
    /// Its volume counts from where the filling ended, not as drawn.
    pub in_place: bool,
    /// Planes of symmetry square to the axes cut it.
    pub cut: bool,
    /// The gas leaves through it: only in a blow.
    pub hole: Option<Hole>,
}

impl ClosedRoom {
    pub(super) fn check(&self, structure: &Structure) -> Result<(), AnalysisError> {
        let bad = |why: &str| Err(refuse(format!("{}: {why}", self.name)));
        known(structure, &self.name, &self.faces)?;
        if let Err(why) = self.filling.check() {
            return bad(why);
        }
        if !(self.over.is_finite() && self.outside >= 0.0 && self.outside.is_finite()) {
            return bad("the pressure in it or outside is not usable");
        }
        if self.filling.is_gaseous() && self.outside + self.over < 0.0 {
            return bad("the pressure in it falls below that of nothing at all");
        }
        match self.hole.as_ref().map(Hole::check) {
            Some(Err(why)) => bad(why),
            _ => Ok(()),
        }
    }

    /// Refuses what a nonlinear case cannot follow.
    pub(super) fn check_at_rest(&self, large: bool) -> Result<(), AnalysisError> {
        if self.hole.is_some() {
            return Err(refuse(format!(
                "{}: its hole empties it over the time, which only a blow follows; set the area \
                 of the hole to 0",
                self.name
            )));
        }
        if !large {
            return Err(refuse(format!(
                "{}: a closed room presses by the volume that is left, so its faces have to move: \
                 switch large displacements on",
                self.name
            )));
        }
        Ok(())
    }

    /// The sides of the elements on its faces.
    fn sides(&self, meshes: &[Mesh]) -> Result<Vec<Sides>, AnalysisError> {
        let mut out = Vec::new();
        for (body, faces) in by_body(&self.faces) {
            let mut own = Vec::new();
            for face in faces {
                let on = sides(&meshes[body], face).map_err(crate::compute::solve_error)?;
                own.extend_from_slice(on);
            }
            out.push((body, own));
        }
        Ok(out)
    }

    /// For a nonlinear case, filled by the factor of load `set`.
    pub(super) fn at_rest(&self, set: usize, meshes: &[Mesh]) -> Result<Room, AnalysisError> {
        Ok(Room {
            name: self.name.clone(),
            sides: self.sides(meshes)?,
            set,
            filling: self.filling,
            over: self.over,
            outside: self.outside,
            in_place: self.in_place,
            cut: self.cut,
        })
    }

    /// For a blow, `curve` being the number of its course.
    pub(super) fn in_blow(
        &self,
        curve: Option<usize>,
        meshes: &[Mesh],
    ) -> Result<kangal_impact::Room, AnalysisError> {
        Ok(kangal_impact::Room {
            name: self.name.clone(),
            sides: self.sides(meshes)?,
            filling: self.filling,
            over: self.over,
            outside: self.outside,
            curve,
            hole: self.hole,
            cut: self.cut,
        })
    }
}

/// The pressure in a room along the history of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomPath {
    pub name: String,
    /// Above that outside, MPa, one for each point of the history.
    pub over: Vec<f64>,
}

/// `rooms`: name and pressure outside of each. `history`: their states at each
/// of its points.
pub(super) fn paths<'a>(
    rooms: impl Iterator<Item = (&'a str, f64)>,
    history: &[&[RoomState]],
) -> Vec<RoomPath> {
    let one = |(i, (name, outside)): (usize, (&str, f64))| RoomPath {
        name: name.to_owned(),
        over: (history.iter())
            .map(|h| h.get(i).map_or(0.0, |r| r.pressure - outside))
            .collect(),
    };
    rooms.enumerate().map(one).collect()
}

/// Below nothing at all a liquid is pulled, which a real one bears hardly ever.
fn pulled(filling: Filling, lowest: f64) -> &'static str {
    match !filling.is_gaseous() && lowest < 0.0 {
        true => {
            "; the liquid is pulled there, where a real one would tear and boil: fill it with \
             gas and liquid"
        }
        false => "",
    }
}

/// Pressure and volume in words.
fn state(outside: f64, now: &RoomState) -> String {
    let over = now.pressure - outside;
    format!(
        "{over:.5} MPa above the pressure outside ({:.5} MPa absolute) at {:.6e} mm³",
        now.pressure, now.volume
    )
}

/// What became of the rooms of a nonlinear case, whose states are `history`.
pub(super) fn told_at_rest(rooms: &[Room], history: &[&[RoomState]]) -> Vec<String> {
    let (Some(first), Some(last)) = (history.first(), history.last()) else {
        return Vec::new();
    };
    let one = |(i, room): (usize, &Room)| {
        let (begins, ends) = (first.get(i)?, last.get(i)?);
        let all = || history.iter().filter_map(move |h| h.get(i));
        let highest = all().max_by(|a, b| a.pressure.total_cmp(&b.pressure))?;
        let lowest = all().map(|r| r.pressure).fold(f64::INFINITY, f64::min);
        let part = 100.0 * ends.volume / begins.volume;
        Some(format!(
            "{}: at the end {}, {part:.2} % of the volume as drawn; the highest on the way was \
             {}{}",
            room.name,
            state(room.outside, ends),
            state(room.outside, highest),
            pulled(room.filling, lowest)
        ))
    };
    rooms.iter().enumerate().filter_map(one).collect()
}

/// The same of a blow.
pub(super) fn told_in_blow(
    rooms: &[kangal_impact::Room],
    most: &[RoomMost],
    last: &[RoomState],
) -> Vec<String> {
    let each = rooms.iter().zip(most).zip(last);
    let one = |((room, most), last): ((&kangal_impact::Room, &RoomMost), &RoomState)| {
        let [high, low] = [most.highest, most.lowest];
        let mut out = format!(
            "{}: the highest pressure in it is {:.5} MPa above that outside, after {:.4} ms, the \
             lowest {:.5} MPa, after {:.4} ms; at the end {}{}",
            room.name,
            high[0] - room.outside,
            1e3 * high[1],
            low[0] - room.outside,
            1e3 * low[1],
            state(room.outside, last),
            pulled(room.filling, low[0])
        );
        if room.hole.is_some() {
            let lost = 100.0 * most.lost;
            out += &format!("; {lost:.2} % of its gas left through the hole");
        }
        if let Some(time) = most.torn {
            out += &format!(
                "; its skin broke after {:.4} ms, and from then on it stands under the pressure \
                 outside",
                1e3 * time
            );
        }
        out
    };
    each.map(one).collect()
}
