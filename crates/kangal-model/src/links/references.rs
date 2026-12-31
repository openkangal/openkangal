// SPDX-License-Identifier: AGPL-3.0-or-later
//! The links of sketches, points, lines, planes, axis systems, sets and
//! measures (see [`crate::links`]).

use super::{links_by_references, LinkVisitor, Links};
use crate::reference::{AxisSystemDef, GeometricalSet, LineDef, PlaneDef, PointDef};
use crate::sketch::Sketch;

links_by_references!(PointDef, LineDef, PlaneDef, AxisSystemDef);

/// A nested set names the set it is in.
impl Links for GeometricalSet {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(father) = &mut self.father {
            v.feature(father);
        }
    }
}

impl Links for crate::measure::MeasureDef {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        self.all_references_mut().for_each(|r| v.reference(r));
        if let Some(after) = &mut self.after {
            v.feature(after);
        }
    }
}

impl Links for Sketch {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.support(&mut self.support);
        for r in self.positioning.iter_mut().flat_map(|p| p.references_mut()) {
            v.reference(r);
        }
        for link in &mut self.links {
            v.reference(&mut link.source);
        }
    }
}
