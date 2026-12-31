// SPDX-License-Identifier: AGPL-3.0-or-later
//! The areas of the blocks as groups of the ribbon.

use crate::artisan_blocks::{Size, AREAS};
use crate::ribbon::{MAX_LARGE, MAX_SMALL};

#[test]
fn an_area_shows_no_more_items_than_a_group_has_room_for() {
    for a in AREAS {
        let count = |s| a.blocks.iter().filter(|b| b.size == s).count();
        assert!(count(Size::Large) <= MAX_LARGE, "{}", a.group);
        assert!(count(Size::Small) <= MAX_SMALL, "{}", a.group);
    }
}
