// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room around the bodies and its mesh with theirs.

use crate::compute::options;
use crate::field_finer::{
    limits, limits_of_room, settle, Elements, FieldRounds, FieldStudy, InRoom, OnMesh,
};
use crate::refine::Refine;
use crate::{bounds, AnalysisError, MeshSpec, Stage, Watch, MAX_CORNER_NODES};
use glam::DVec3;
use kangal_electro::{ElectroMesh, OuterFace, Outside, RoundEdge, WallEdge, ROUND};
use kangal_geom::brep::Solid;
use kangal_volmesh::space::{
    mesh_space, OuterSide, Room, SkinTriangle, SpaceBody, SpaceMesh, SpaceOptions,
};
use kangal_volmesh::SizePoint;

/// Where the room ends flat along an axis: at the end of the bodies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cut {
    #[default]
    Not,
    /// At their lowest place.
    Low,
    /// At their highest place.
    High,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpaceRoom {
    /// The radius of the room over that of the bodies.
    pub times: f64,
    /// Along X, Y and Z.
    pub cuts: [Cut; 3],
    /// What the field does at the flat ends.
    pub flat: WallEdge,
    pub round: RoundEdge,
}

impl Default for SpaceRoom {
    fn default() -> Self {
        SpaceRoom {
            times: 2.0,
            cuts: [Cut::Not; 3],
            flat: WallEdge::Along,
            round: RoundEdge::Open,
        }
    }
}

/// Elements grow by this part of their distance from a body.
const GROWTH: f64 = 0.5;
/// The largest element over the radius of the room.
const LARGEST: f64 = 0.25;
/// Faces nearer than this part of the smallest element touch.
const TOUCH: f64 = 1e-3;

/// Said of a current in a room with such a side.
const MIRRORED: &str = "the field runs along all flat sides of the room, so in one that a current \
                        runs beside its mirror image runs the other way: half of a conductor \
                        there does not stand for the whole one";

impl SpaceRoom {
    /// What to say when a current comes in: a slice of something long, flat
    /// on a side too, where the current is not mirrored as it is.
    pub(super) fn said_of_currents(&self) -> Option<String> {
        let flat = self.cuts.iter().filter(|c| **c != Cut::Not).count();
        let is_so = flat > 1 && self.cuts.contains(&Cut::Both) && self.flat == WallEdge::Along;
        is_so.then(|| MIRRORED.into())
    }

    /// The room around a box, and what is at its outside.
    fn around(&self, [low, high]: [DVec3; 2]) -> (Room, Outside) {
        let mut centre = 0.5 * (low + high);
        let mut walls = [None; 6];
        let mut free = [true; 3];
        for (axis, cut) in self.cuts.into_iter().enumerate() {
            let (from, to) = (low[axis], high[axis]);
            // A half room goes on as a mirror image: its middle is there.
            match cut {
                Cut::Not => {}
                Cut::Low => (walls[2 * axis], centre[axis]) = (Some(from), from),
                Cut::High => (walls[2 * axis + 1], centre[axis]) = (Some(to), to),
                Cut::Both => {
                    (walls[2 * axis], walls[2 * axis + 1]) = (Some(from), Some(to));
                    free[axis] = false;
                }
            }
        }
        let reach = |axis: usize| match free[axis] {
            true => (high[axis] - centre[axis]).max(centre[axis] - low[axis]),
            false => 0.0,
        };
        let far = DVec3::new(reach(0), reach(1), reach(2)).length();
        // Nothing is round when all sides are flat.
        let radius = if far > 0.0 {
            self.times * far
        } else {
            (high - low).length()
        };
        let room = Room {
            centre,
            radius,
            walls,
        };
        let outside = Outside {
            radius,
            free,
            walls: [self.flat; 6],
            round: self.round,
        };
        (room, outside)
    }
}

/// A body as it is meshed: name, solid, what its mesh asks for.
pub(super) type Body<'a> = (&'a str, &'a Solid, &'a MeshSpec);

/// The mesh as the solver takes it, and the skins of the bodies in it.
pub(crate) struct Space {
    pub mesh: ElectroMesh,
    pub outside: Outside,
    pub skins: Vec<Vec<SkinTriangle>>,
    pub notes: Vec<String>,
}

impl InRoom for Space {
    fn elements(&self) -> Elements<'_> {
        Elements {
            nodes: &self.mesh.nodes,
            tets: &self.mesh.tets,
            region: &self.mesh.region,
        }
    }
}

fn laid(bodies: &[Body], room: &SpaceRoom) -> Result<(Room, Outside), AnalysisError> {
    if !(room.times > 1.0 && room.times.is_finite()) {
        return Err(AnalysisError::BadInput("the size of the room"));
    }
    let boxes = bodies.iter().map(|b| bounds(b.1));
    let whole = boxes.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]);
    let whole = whole.ok_or(AnalysisError::BadInput("no body"))?;
    Ok(room.around(whole))
}

/// What is computed on a mesh; `true`: its mistakes are asked for too.
pub(super) type OnSpace<'a, R> =
    dyn FnMut(&Space, bool, &mut Watch) -> Result<OnMesh<R>, AnalysisError> + 'a;

/// What came out of [`on_spaces`].
pub(super) struct OnSpaces<R> {
    pub result: R,
    /// The last mesh.
    pub space: Space,
    /// `None`: only one mesh was asked for.
    pub finer: Option<FieldRounds>,
}

/// Lets `run` compute a field on the mesh of `bodies` in `room` and, with
/// `refine`, on finer ones until its numbers stand still.
pub(super) fn on_spaces<R>(
    (bodies, room): (&[Body], &SpaceRoom),
    second_order: bool,
    refine: Option<Refine>,
    watch: &mut Watch,
    run: &mut OnSpace<R>,
) -> Result<OnSpaces<R>, AnalysisError> {
    let radius = laid(bodies, room)?.0.radius;
    let own: Vec<_> = bodies.iter().map(|b| limits(b.2)).collect();
    let of_room = limits_of_room(LARGEST * radius, GROWTH, &own);
    let all: Vec<_> = std::iter::once(of_room).chain(own).collect();
    let judging = refine.is_some();
    let mut study = FieldStudy {
        second_order,
        limits: &|_: &R| all.clone(),
        make: &|_: Option<&R>, points, watch: &mut Watch| {
            if !(watch.stage)(Stage::Mesh) {
                return Err(AnalysisError::Stopped);
            }
            space(bodies, room, points, watch)
        },
        run: &mut |space: &Space, watch: &mut Watch| run(space, judging, watch),
    };
    let found = settle(&mut study, refine.unwrap_or(Refine::ONCE), watch)?;
    Ok(OnSpaces {
        result: found.result,
        space: found.mesh,
        finer: refine.map(|_| found.rounds),
    })
}

pub(crate) fn space(
    bodies: &[Body],
    room: &SpaceRoom,
    points: Vec<SizePoint>,
    watch: &Watch,
) -> Result<Space, AnalysisError> {
    let (room, outside) = laid(bodies, room)?;
    let smallest = bodies.iter().map(|b| b.2.size).fold(f64::MAX, f64::min);
    let asked = SpaceOptions {
        growth: GROWTH,
        largest: LARGEST * room.radius,
        touch: TOUCH * smallest,
        points,
        max_nodes: MAX_CORNER_NODES,
        stop: Some(watch.stopped),
    };
    let own: Vec<SpaceBody> = (bodies.iter())
        .map(|b| SpaceBody {
            name: b.0,
            solid: b.1,
            options: options(b.2, watch.stopped),
        })
        .collect();
    let made = mesh_space(&own, &room, &asked);
    let mut made = match made {
        _ if (watch.stopped)() => return Err(AnalysisError::Stopped),
        made => made.map_err(AnalysisError::Mesh)?,
    };
    if bodies.iter().any(|b| !b.2.detail.layers.is_empty()) {
        let text = "thin layers of the mesh settings are not made in a mesh with the room";
        made.notes.push(text.into());
    }
    if bodies.iter().any(|b| b.2.detail.joined.is_set()) {
        let text = "faces joined for the mesh are not joined in a mesh with the room";
        made.notes.push(text.into());
    }
    Ok(taken(made, outside))
}

fn taken(made: SpaceMesh, outside: Outside) -> Space {
    let outer = made.outer.iter().map(|t| OuterFace {
        nodes: t.nodes,
        side: match t.side {
            OuterSide::Wall(w) => w,
            OuterSide::Round => ROUND,
        },
    });
    Space {
        outside,
        mesh: ElectroMesh {
            nodes: made.nodes.iter().map(DVec3::to_array).collect(),
            outer: outer.collect(),
            tets: made.tets,
            region: made.region,
        },
        skins: made.skins,
        notes: made.notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: [DVec3; 2] = [DVec3::new(-3.0, -4.0, 0.0), DVec3::new(3.0, 4.0, 24.0)];

    #[test]
    fn a_mirrored_current_is_said() {
        let mut room = SpaceRoom::default();
        room.cuts[2] = Cut::Both;
        assert_eq!(room.said_of_currents(), None);
        room.cuts[0] = Cut::Low;
        assert!(room.said_of_currents().is_some());
        room.flat = WallEdge::Across;
        assert_eq!(room.said_of_currents(), None);
    }

    #[test]
    fn a_room_is_a_ball_a_column_or_a_half_ball() {
        let mut room = SpaceRoom::default();
        let (ball, outside) = room.around(BOX);
        assert_eq!(ball.centre, DVec3::new(0.0, 0.0, 12.0));
        assert!((ball.radius - 26.0).abs() < 1e-12 && outside.free == [true; 3]);
        // Between both ends only the way across counts.
        room.cuts[2] = Cut::Both;
        let (column, outside) = room.around(BOX);
        assert!((column.radius - 10.0).abs() < 1e-12);
        assert_eq!(outside.free, [true, true, false]);
        assert_eq!(column.walls[4..], [Some(0.0), Some(24.0)]);
        // A mirror: the middle of the room lies in it.
        room.cuts[2] = Cut::Low;
        let (half, outside) = room.around(BOX);
        assert_eq!((half.centre.z, half.walls[5]), (0.0, None));
        assert_eq!(outside.free, [true; 3]);
        assert!((half.radius - 2.0 * 601f64.sqrt()).abs() < 1e-9);
    }
}
