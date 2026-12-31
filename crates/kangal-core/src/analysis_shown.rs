// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the view of an analysis draws otherwise than the parts look
//! (docs/design/analysis-bodies.md, "In the window"): the two sides of a
//! connection in two colours with everything else translucent, and no
//! bodies that are left out.

use crate::analysis::{item_of, Support};
use crate::analysis_session::item_of_support;
use crate::build::Shape;
use crate::command::SelItem;
use crate::doc::FeatureId;
use crate::graphics::FaceLook;
use crate::naming::{SubName, SubRef};
use crate::session::Session;

/// The colours of the first and the second side.
pub const SIDE_COLOURS: [[u8; 3]; 2] = [[232, 93, 48], [38, 132, 232]];
/// How opaque the rest is, percent.
const REST: u8 = 25;

/// The faces of the two sides, as the view picks them.
pub type Sides = [Vec<SelItem>; 2];

impl Session {
    /// The sides to draw: those of the running dialog, else those of the
    /// connections selected in the tree.
    pub(crate) fn shown_sides(&self) -> Option<Sides> {
        if let Some(command) = &self.active {
            return command.two_sides();
        }
        let a = self.cx.doc.analysis()?;
        let ids = self.cx.selected_features().filter_map(item_of);
        let mut out: Option<Sides> = None;
        for c in ids.filter_map(|id| a.connection(id)) {
            let sides = out.get_or_insert_with(Sides::default);
            for (side, own) in sides.iter_mut().zip([&c.first, &c.second]) {
                let faces: Vec<Support> = a.faces_of_side(own);
                side.extend(faces.iter().map(item_of_support));
            }
        }
        out
    }

    /// Is the solid shown under `id` left out of the analysis? Its dialog
    /// shows all of them.
    pub(crate) fn is_left_out(&self, id: FeatureId) -> bool {
        self.active_id() != Some("ana_bodies")
            && (self.cx.doc.analysis())
                .and_then(|a| a.body_shown(id))
                .is_some_and(|b| !b.on)
    }

    /// `looks` of the faces of `shape` while `sides` are shown.
    pub(crate) fn look_of_sides(&self, shape: &Shape, sides: &Sides, looks: &mut [FaceLook]) {
        for look in looks.iter_mut() {
            look.opacity = REST;
        }
        for (items, colour) in sides.iter().zip(SIDE_COLOURS) {
            for item in items {
                let SelItem::Sub { feature, name } = item else {
                    continue;
                };
                if !matches!(name, SubName::Face(_))
                    || self.cx.build.home(*feature) != shape.feature
                {
                    continue;
                }
                if let Ok(SubRef::Face(f)) = shape.resolve(name) {
                    if let Some(look) = looks.get_mut(f) {
                        *look = FaceLook {
                            color: Some(colour),
                            ..FaceLook::DEFAULT
                        };
                    }
                }
            }
        }
    }
}
