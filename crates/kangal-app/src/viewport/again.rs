// SPDX-License-Identifier: AGPL-3.0-or-later
//! The vertices of the last scene taken over into the next one.
//!
//! Decision: the buffers of a scene are built as one, and a click, a hidden
//! part or one finer mesh changes hardly any of them. A body whose looks are
//! the same is copied as it lies, which costs a tenth of making it.

use super::*;
use kangal_core::graphics::LineLook;
use kangal_core::view_settings::RenderStyle;
use std::collections::HashMap;

/// The settings that change the vertices of every body: the style, the
/// colour of the selection, light or dark colours, stripes.
pub(super) type Settings = (RenderStyle, [u8; 3], bool, bool);

/// What the vertices of a body follow from, beside the settings.
#[derive(Clone)]
pub(super) struct Looks {
    pub lit: LitShape,
    pub whole: bool,
    pub selected: Vec<usize>,
    pub faces: Vec<FaceLook>,
    pub line: LineLook,
    pub layer: u8,
}

impl PartialEq for Looks {
    fn eq(&self, other: &Looks) -> bool {
        let (a, b) = (&self.lit, &other.lit);
        let placed = match (&a.placed, &b.placed) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        placed
            && Built::ptr_eq(&a.shape, &b.shape)
            && Arc::ptr_eq(&a.normals, &b.normals)
            && Arc::ptr_eq(&a.isos.1, &b.isos.1)
            && self.whole == other.whole
            && self.layer == other.layer
            && self.line == other.line
            && self.selected == other.selected
            && self.faces == other.faces
    }
}

/// The bodies of a scene: what they looked like, and where they lie in it.
#[derive(Default)]
pub(super) struct Again {
    settings: Option<Settings>,
    bodies: HashMap<FeatureId, (Looks, small::Lengths, small::Lengths)>,
}

impl Again {
    pub fn new(settings: Settings) -> Again {
        Again {
            settings: Some(settings),
            bodies: HashMap::new(),
        }
    }

    pub fn put(&mut self, looks: Looks, from: small::Lengths, to: small::Lengths) {
        let feature = looks.lit.shape.feature;
        self.bodies.insert(feature, (looks, from, to));
    }

    /// Copies the body with these `looks` from the scene `last`, of which
    /// `self` tells. False: it has to be made.
    pub fn copy(
        &self,
        settings: &Settings,
        looks: &Looks,
        last: &GpuCache,
        scene: &mut SceneBuffers,
        points: &mut Vec<gpu::LineVertex>,
    ) -> bool {
        let found = self.bodies.get(&looks.lit.shape.feature);
        let Some((old, from, to)) = found.filter(|_| self.settings.as_ref() == Some(settings))
        else {
            return false;
        };
        if old != looks {
            return false;
        }
        scene.faces.extend_from_slice(&last.faces[from[0]..to[0]]);
        scene.sheets.extend_from_slice(&last.sheets[from[1]..to[1]]);
        scene.clear.extend_from_slice(&last.clear[from[2]..to[2]]);
        scene.edges.extend_from_slice(&last.edges[from[3]..to[3]]);
        scene.curves.extend_from_slice(&last.curves[from[4]..to[4]]);
        points.extend_from_slice(&last.points[from[5]..to[5]]);
        true
    }
}
