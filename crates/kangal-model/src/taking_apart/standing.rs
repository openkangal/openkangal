// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts of the view where a product has them (docs/design/taking-apart.md,
//! "The window").

use crate::asm_flexible::AsBuilt;
use crate::build::Shape;
use crate::clash::Threads;
use crate::doc::FeatureId;
use crate::product::{component_of, ComponentId, Product};
use crate::shape_compare::moved;
use glam::DVec3;
use kangal_kernel::hlr::ThreadCylinder;
use kangal_kernel::transform::Transform;
use std::collections::HashMap;

/// The shapes and the threads on them, moved together: a screw is known by
/// standing in its hole.
pub struct Standing {
    pub shapes: Vec<Shape>,
    pub threads: Threads,
}

impl Standing {
    /// All of the view `built` where `p` has it. The view is made after an
    /// event, not in it: while a window plays the steps it shows the parts
    /// where the event before left them, whatever the document says now.
    pub fn of(built: &AsBuilt, p: &Product) -> Standing {
        let by = |id: FeatureId| -> Option<Transform> {
            let c = component_of(id);
            let (from, to) = (built.placed.world(c)?, p.world(c)?);
            (from != to).then(|| from.inverse().then(&to))
        };
        let shape = |s: &Shape| by(s.feature).map_or_else(|| s.clone(), |t| moved(s, &t));
        let thread = |(part, own): &(u64, ThreadCylinder)| {
            let at = by(FeatureId(*part)).map_or(*own, |t| ThreadCylinder {
                origin: t.point(own.origin),
                axis: t.direction(own.axis),
                ..*own
            });
            (*part, at)
        };
        Standing {
            shapes: built.shapes.iter().map(shape).collect(),
            threads: built.threads.iter().map(thread).collect(),
        }
    }

    /// The triangles of each component.
    pub fn bodies(&self) -> HashMap<ComponentId, Vec<[DVec3; 3]>> {
        let mut out: HashMap<ComponentId, Vec<[DVec3; 3]>> = HashMap::new();
        for s in &self.shapes {
            let own = out.entry(component_of(s.feature)).or_default();
            own.extend(s.mesh.tris.iter().map(|t| t.p));
        }
        out
    }
}
