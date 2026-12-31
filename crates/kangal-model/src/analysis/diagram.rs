// SPDX-License-Identifier: AGPL-3.0-or-later
//! The drawing of a study that is drawn with blocks. Here it is only kept;
//! which blocks there are says `kangal-blocks`.

use super::forms::BLOCKS;
use super::{Study, StudyKind};
use std::collections::BTreeSet;

/// More are not drawn by hand.
const MOST_BLOCKS: usize = 1000;
const MOST_WIRES: usize = 10_000;

impl StudyKind {
    /// Is it drawn as blocks and wires?
    pub fn is_drawn(self) -> bool {
        self.form().is_some_and(|f| f.of.id == BLOCKS.id)
    }
}

impl Study {
    /// Can what a file has as its drawing be drawn?
    pub(super) fn diagram_is_usable(&self) -> bool {
        let Some(drawn) = &self.diagram else {
            return true;
        };
        let g = &drawn.graph;
        let ids: BTreeSet<_> = g.nodes.iter().map(|n| n.id).collect();
        let mut ends = g.wires.iter().flat_map(|w| [w.from.node, w.to.node]);
        self.kind.is_drawn()
            && g.nodes.len() <= MOST_BLOCKS
            && g.wires.len() <= MOST_WIRES
            && ids.len() == g.nodes.len()
            && ends.all(|n| ids.contains(&n))
            && !drawn.layout.is_off_canvas()
    }
}
