// SPDX-License-Identifier: AGPL-3.0-or-later
//! The links of curves and surfaces (see [`crate::links`]).

use super::{links_by_references, LinkVisitor, Links};
use crate::cutting::{SurfaceSplit, Trim};
use crate::extract::Extract;
use crate::operations::{Disassemble, Healing, Invert, Join, Moved};
use crate::surface_sweep::{SurfaceExtrude, SurfaceRevolve};
use crate::wireframe::{Boundary, Intersection, Polyline, Projection, WireCircle};
use crate::{freeform, gsd_curve, gsd_primitive, gsd_surface, gsd_wire, law, surface_ops};

links_by_references!(
    WireCircle,
    Boundary,
    Join,
    Trim,
    Healing,
    gsd_primitive::GsdSphere,
    gsd_primitive::GsdCylinder,
    gsd_curve::GsdHelix,
    gsd_curve::GsdSpline,
    gsd_curve::GsdParallel,
    gsd_surface::GsdSweep,
    gsd_surface::GsdMultiSections,
    gsd_surface::GsdFill,
    gsd_wire::CurveOffset3D,
    gsd_wire::Combine,
    gsd_wire::ReflectLine,
    gsd_wire::Spine,
    gsd_wire::IsoCurve,
    gsd_wire::Spiral,
    gsd_wire::Extremum,
    gsd_wire::ExtremumPolar,
    law::PointRepetition,
    law::ConnectCurve,
    law::Law,
    freeform::Rebuild,
    freeform::ControlPoints,
    freeform::MatchCurve,
    freeform::MatchSurface,
    surface_ops::GsdOffset,
    surface_ops::GsdExtrapolate,
    surface_ops::GsdBlend,
    crate::surface_fillet::GsdFillet,
    crate::develop::GsdDevelop,
    crate::curve_smooth::GsdSmooth,
    crate::table_curve::TableCurve,
    crate::form_finding::FormFinding,
);

impl Links for crate::skin_fillet::SkinFillet {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(r) = &mut self.surface {
            v.reference(r);
        }
        self.fillet.visit(v);
    }
}

impl Links for SurfaceExtrude {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(sketch) = &mut self.sketch {
            v.feature(sketch);
        }
        for r in self.references_mut() {
            v.reference(r);
        }
    }
}

impl Links for SurfaceRevolve {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        self.curves.iter_mut().for_each(|r| v.reference(r));
        if self.curves.is_empty() {
            v.feature(&mut self.revolution.sketch);
        }
        super::part::revolution_axis(&mut self.revolution, v);
        for r in [&mut self.up_to, &mut self.up_to_second] {
            r.iter_mut().for_each(|r| v.reference(r));
        }
    }
}

impl Links for Extract {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        self.elements.iter_mut().for_each(|r| v.reference(r));
    }
}

impl Links for Polyline {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        self.points.iter_mut().for_each(|r| v.reference(r));
    }
}

impl Links for Intersection {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.reference(&mut self.first);
        v.reference(&mut self.second);
    }
}

impl Links for Projection {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        self.projected.iter_mut().for_each(|r| v.reference(r));
        v.reference(&mut self.support);
        if let Some(r) = &mut self.direction {
            v.reference(r);
        }
    }
}

impl Links for Invert {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.reference(&mut self.element);
    }
}

impl Links for Disassemble {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.reference(&mut self.element);
    }
}

impl Links for Moved {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.reference(&mut self.element);
        for r in self.motion.references_mut() {
            v.reference(r);
        }
    }
}

impl Links for SurfaceSplit {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for r in [&mut self.element, &mut self.cutter].into_iter().flatten() {
            v.reference(r);
        }
        self.more
            .iter_mut()
            .for_each(|c| v.reference(&mut c.cutter));
    }
}
