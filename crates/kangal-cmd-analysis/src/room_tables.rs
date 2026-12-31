// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pressure in closed rooms, drawn for Results and the report
//! (docs/design/closed-rooms.md).

use crate::analysis::RoomCourse;
use crate::command::{Axis, Chart, Series};
use crate::i18n::tr;
use crate::picture::Words;
use crate::table::head;
use crate::units::Quantity as Q;

/// Over the load, or over the time of a blow.
pub(crate) const OVER_LOAD: &str = "f_ana_room_over_load";
pub(crate) const OVER_TIME: &str = "f_ana_room_over_time";

/// `along`: the text of the axis the run goes along. `None`: no rooms.
pub(crate) fn pressures(words: &Words, along: &str, rooms: &[RoomCourse]) -> Option<Chart> {
    let (lang, f) = (words.lang, words.format);
    let axis = |title: String| Axis {
        title,
        logarithmic: false,
    };
    let line = |room: &RoomCourse| Series {
        name: room.name.clone(),
        points: (room.points.iter())
            .map(|[x, p]| [*x, f.to_display(Q::Pressure, *p)])
            .collect(),
    };
    (!rooms.is_empty()).then(|| Chart {
        x: axis(tr(lang, along).to_owned()),
        y: axis(head(tr(lang, "f_ana_closed_pressure"), f, Q::Pressure)),
        series: rooms.iter().map(line).collect(),
    })
}
