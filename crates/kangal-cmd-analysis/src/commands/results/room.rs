// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room a swinging part needs, in words for Results and the report
//! (docs/design/response-cases.md, "Room it needs").

use crate::analysis::Room;
use crate::units::{NumberFormat, Quantity as Q};

/// One row for each axis.
pub(crate) const ROOM: [&str; 3] = ["f_ana_room_x", "f_ana_room_y", "f_ana_room_z"];

/// From where to where it reaches along `axis`, and in brackets how much more
/// that is than at rest, below and above.
pub(crate) fn room_words(f: &NumberFormat, room: &Room, axis: usize) -> String {
    let [low, high] = room.swinging.map(|p| p[axis]);
    let [below, above] = room.more(axis);
    let said = |v| f.result(Q::Length, v);
    format!(
        "{} ... {} (-{}, +{})",
        said(low),
        said(high),
        said(below),
        said(above)
    )
}
