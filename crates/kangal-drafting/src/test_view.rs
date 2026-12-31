// SPDX-License-Identifier: AGPL-3.0-or-later
//! A view for tests: from the front at 1:1, with the edges given.

use crate::drawing::{CachedEdge, CachedKind, CachedPrim, Frame, View, ViewCache, ViewKind};
use glam::DVec2;

pub(crate) fn view(cache: ViewCache) -> View {
    View {
        id: 2,
        name: "Front view".into(),
        kind: ViewKind::Front,
        source: Some("part".into()),
        frame: Frame {
            origin: [0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
        },
        scale: 1.0,
        position: [0.0, 0.0],
        ident: String::new(),
        hidden_lines: false,
        axes: false,
        center_marks: false,
        threads: false,
        look: Default::default(),
        shape: Default::default(),
        cache,
        dimensions: Vec::new(),
        gdt: Vec::new(),
        annotations: Vec::new(),
        units: None,
        drawn: None,
        house: Default::default(),
        extra: Default::default(),
    }
}

/// Edge `n` of the model, seen as `prim`.
pub(crate) fn edge(n: usize, prim: CachedPrim) -> CachedEdge {
    CachedEdge {
        prim,
        visible: true,
        kind: CachedKind::Sharp,
        source: Some([0, n]),
        pen: Default::default(),
    }
}

pub(crate) fn line(a: (f64, f64), b: (f64, f64)) -> CachedPrim {
    CachedPrim::Line {
        a: DVec2::from(a).to_array(),
        b: DVec2::from(b).to_array(),
    }
}
