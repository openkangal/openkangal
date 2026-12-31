// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the pictures of a described kind can show, with the names. The rows
//! of a dialog hold their choices for the life of the program, so the lists
//! are made once.

use super::picture_rows::Choices;
use crate::analysis::{Shown, Shows, STUDIES};
use crate::picture::name_of;
use std::sync::OnceLock;

struct Of {
    shows: Shows,
    shown: Vec<Shown>,
    names: Vec<&'static str>,
    valued: usize,
}

fn made(shows: Shows) -> Of {
    let mut shown = shows.fields().to_vec();
    if shows.moves() {
        shown.extend([0, 1, 2].map(Shown::Along));
    }
    let valued = shown.len();
    shown.extend([Shown::Mesh, Shown::Part]);
    Of {
        shows,
        names: shown.iter().map(|s| name_of(*s, false)).collect(),
        shown,
        valued,
    }
}

/// Of the kind `shows` names.
pub(super) fn of(shows: Shows) -> Choices {
    static ALL: OnceLock<Vec<Of>> = OnceLock::new();
    let all = ALL.get_or_init(|| STUDIES.iter().map(|f| made(f.kind.shows)).collect());
    let own = all.iter().find(|o| o.shows == shows);
    own.map_or((&[], &[], 0), |o| (&o.shown, &o.names, o.valued))
}
