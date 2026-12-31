// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of a Frame (docs/design/frame.md): the size of its profile as a
//! number, how the profile stands, the gap and the sizes of its plates.

use super::standard_part::SIZE;
use super::{d, FieldDesc, Slot};
use crate::frame::{Frame, PlateKind, Profile};
use crate::params::ParamKind::{self, Angle, Length};
use crate::standard_part::library;
use library::size_number;

pub(super) fn rows(x: &mut Frame) -> Vec<(FieldDesc, Slot<'_>)> {
    let known = match &x.section.profile {
        Profile::Library(choice) => library::catalogue::family(&choice.family)
            .and_then(|f| size_number::of(f, &choice.size)),
        Profile::Drawn(_) => None,
    };
    let size = known.map(|n| (d(SIZE, Length, "f_frame_size"), Slot::Size(n)));
    let [across, up] = &mut x.section.offset;
    let own = [
        (d("Turn", Angle, "f_frame_turn"), &mut x.section.turn),
        (d("Offset\\Width", Length, "f_frame_offset_x"), across),
        (d("Offset\\Height", Length, "f_frame_offset_y"), up),
        (d("Gap", Length, "f_frame_gap"), &mut x.gap),
    ];
    let own = own.into_iter().map(|(desc, v)| (desc, Slot::Real(v)));
    size.into_iter().chain(own).collect()
}

/// The sizes of the plates, `Plate.<number>\Thickness`: the dialog edits those of the
/// plate chosen there.
pub(super) fn plates(x: &mut Frame) -> Vec<(String, ParamKind, &'static str, Slot<'_>)> {
    let mut out = Vec::new();
    for plate in &mut x.plates {
        let mut sizes = vec![("Thickness", "f_frame_plate_thickness", &mut plate.thickness)];
        match &mut plate.kind {
            PlateKind::Cap => {}
            PlateKind::Inside { room } => sizes.push(("Room", "f_frame_plate_room", room)),
            PlateKind::Foot { border, hole, edge } => sizes.extend([
                ("Border", "f_frame_plate_border", border),
                ("Hole", "f_frame_plate_hole", hole),
                ("Edge", "f_frame_plate_edge", edge),
            ]),
            PlateKind::Gusset { legs, clear, .. } => {
                let [one, two] = legs;
                sizes.extend([
                    ("FirstLeg", "f_frame_plate_leg1", one),
                    ("SecondLeg", "f_frame_plate_leg2", two),
                    ("Clear", "f_frame_plate_clear", clear),
                ]);
            }
        }
        let id = plate.id;
        out.extend(
            sizes
                .into_iter()
                .map(|(what, key, v)| (format!("Plate.{id}\\{what}"), Length, key, Slot::Real(v))),
        );
    }
    out
}
