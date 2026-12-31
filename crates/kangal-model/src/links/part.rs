// SPDX-License-Identifier: AGPL-3.0-or-later
//! The links of Part Design's features (see [`crate::links`]): profiles and
//! limits, dress-ups, surface-based features and bodies.

use super::{links_by_references, LinkVisitor, Links};
use crate::doc::{
    BodyOperation, Chamfer, ChamferObject, DraftAngle, EdgeFillet, Extrusion, FaceFillet, Hole,
    Limit, MoveFace, MultiSections, RemoveFace, RemoveLump, ReplaceFace, Revolution, Rib, Shell,
    SolidCombine, SolidConversion, Stiffener, Thickness, ThreadTap, TritangentFillet, UnionTrim,
};
use std::cell::RefCell;

links_by_references!(
    MultiSections,
    crate::sew_surface::SewSurface,
    Box<crate::cable_bundle::CableBundle>,
    Box<crate::pipe_run::PipeRun>,
    Box<crate::hose::Hose>,
    Box<crate::standard_part::StandardPart>
);

impl Links for crate::frame::Frame {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for r in self.references_mut() {
            v.reference(r);
        }
        for sketch in self.sketches_mut() {
            v.feature(sketch);
        }
    }
}

fn limit(limit: &mut Limit, v: &mut dyn LinkVisitor) {
    if let Some(target) = &mut limit.target {
        v.support(target);
    }
}

fn objects(objects: &mut [ChamferObject], v: &mut dyn LinkVisitor) {
    for object in objects {
        match object {
            ChamferObject::Face(face) => v.face(face),
            ChamferObject::Edge(edge) | ChamferObject::Except(edge) => v.edge(edge),
            ChamferObject::All => {}
            ChamferObject::Between(pair) => {
                v.feature(&mut pair.one);
                v.feature(&mut pair.other);
            }
        }
    }
}

impl Links for Extrusion {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.feature(&mut self.sketch);
        limit(&mut self.first, v);
        limit(&mut self.second, v);
        if let Some(r) = &mut self.direction {
            v.reference(r);
        }
        if let Some(r) = self.profile.as_mut().and_then(|p| p.geometry_mut()) {
            v.reference(r);
        }
        for r in self.ends.references_mut() {
            v.reference(r);
        }
    }
}

/// The links of a revolution without its sketch, which a revolved surface
/// has only when it names no curves.
pub(super) fn revolution_axis(x: &mut Revolution, v: &mut dyn LinkVisitor) {
    if let Some(line) = &mut x.axis_line {
        v.feature(line);
    }
    if let Some(system) = x.axis_frame.as_mut().and_then(|f| f.system.as_mut()) {
        v.feature(system);
    }
    if let Some(r) = &mut x.axis_ref {
        v.reference(r);
    }
    if let Some(r) = x.profile.as_mut().and_then(|p| p.geometry_mut()) {
        v.reference(r);
    }
}

impl Links for Revolution {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.feature(&mut self.sketch);
        revolution_axis(self, v);
        for stop in [&mut self.first_stop, &mut self.second_stop] {
            if let Some(target) = stop.as_mut().and_then(|s| s.target_mut()) {
                v.support(target);
            }
        }
    }
}

impl Links for Hole {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.feature(&mut self.sketch);
        limit(&mut self.limit, v);
        if let Some(r) = &mut self.direction {
            v.reference(r);
        }
    }
}

impl Links for Stiffener {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.feature(&mut self.sketch);
    }
}

impl Links for Rib {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        // A section given by numbers has no sketch.
        if self.more.section.is_none() {
            v.feature(&mut self.sketch);
        }
        let profile = self.profile.as_mut().and_then(|p| p.geometry_mut());
        let guide = self.more.guide.as_mut();
        let elements = [
            self.center.as_mut(),
            self.reference.as_mut(),
            guide,
            profile,
        ];
        for r in elements.into_iter().flatten() {
            v.reference(r);
        }
    }
}

impl Links for Chamfer {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        objects(&mut self.objects, v);
        objects(&mut self.flipped, v);
        let v = RefCell::new(v);
        for l in &mut self.limits {
            l.each_name(&mut |face| v.borrow_mut().face(face), &mut |r| {
                v.borrow_mut().reference(r)
            });
        }
    }
}

impl Links for EdgeFillet {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        objects(&mut self.objects, v);
        for point in self.variable.iter_mut().flat_map(|x| x.points.iter_mut()) {
            v.vertex(&mut point.vertex);
        }
        let v = RefCell::new(v);
        self.options
            .each_name(&mut |face| v.borrow_mut().face(face), &mut |r| {
                v.borrow_mut().reference(r)
            });
    }
}

impl Links for TritangentFillet {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in self.faces.iter_mut().chain(&mut self.removed) {
            v.face(face);
        }
    }
}

impl Links for FaceFillet {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in &mut self.faces {
            v.face(face);
        }
        for edge in &mut self.hold {
            v.edge(edge);
        }
    }
}

impl Links for Shell {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        let others = self.others.iter_mut().map(|o| &mut o.face);
        for face in self
            .removed
            .iter_mut()
            .chain(others)
            .chain(&mut self.ignored)
        {
            v.face(face);
        }
    }
}

impl Links for Thickness {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        let others = self.others.iter_mut().map(|o| &mut o.face);
        for face in self.faces.iter_mut().chain(others).chain(&mut self.ignored) {
            v.face(face);
        }
    }
}

impl Links for DraftAngle {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in &mut self.faces {
            v.face(face);
        }
        for point in &mut self.points {
            v.vertex(&mut point.vertex);
        }
        let elements = [
            &mut self.neutral,
            &mut self.pulling,
            &mut self.parting,
            &mut self.second_limit,
            &mut self.limit,
        ];
        for r in elements.into_iter().flatten() {
            v.reference(r);
        }
    }
}

impl Links for ThreadTap {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        let elements = [&mut self.lateral, &mut self.limit, &mut self.bottom_limit];
        for r in elements.into_iter().flatten().chain(&mut self.more) {
            v.reference(r);
        }
    }
}

impl Links for crate::cutting::Split {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(r) = &mut self.cutter {
            v.reference(r);
        }
        for t in &mut self.more {
            v.reference(&mut t.cutter);
        }
    }
}

impl Links for crate::cutting::ThickSurface {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(r) = &mut self.surface {
            v.reference(r);
        }
        for o in &mut self.others {
            v.face(&mut o.face);
        }
    }
}

impl Links for crate::layup::Layup {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for r in self.references_mut() {
            v.reference(r);
        }
        if let Some(id) = self.out_of.as_mut().and_then(|o| o.solid.as_mut()) {
            v.feature(id);
        }
        if let Some(m) = &mut self.mirrored {
            v.feature(&mut m.layup);
        }
    }
}

impl Links for crate::cutting::CloseSurface {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(r) = &mut self.surface {
            v.reference(r);
        }
    }
}

impl Links for RemoveFace {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in self.faces.iter_mut().chain(&mut self.keep) {
            v.face(face);
        }
    }
}

impl Links for MoveFace {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in &mut self.faces {
            v.face(face);
        }
        if let Some(r) = self.along_mut() {
            v.reference(r);
        }
    }
}

impl Links for ReplaceFace {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in &mut self.faces {
            v.face(face);
        }
        if let Some(r) = &mut self.surface {
            v.reference(r);
        }
    }
}

impl Links for RemoveLump {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in self.faces.iter_mut().chain(&mut self.keep) {
            v.face(face);
        }
    }
}

impl Links for BodyOperation {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.feature(&mut self.body);
    }
}

impl Links for UnionTrim {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.feature(&mut self.body);
        for face in self.remove.iter_mut().chain(&mut self.keep) {
            v.face(face);
        }
    }
}

impl Links for SolidCombine {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for id in [&mut self.first, &mut self.second].into_iter().flatten() {
            v.feature(id);
        }
        let profiles = [&mut self.first_profile, &mut self.second_profile];
        let faces = profiles.into_iter().flatten();
        for r in faces.filter_map(|p| p.geometry_mut()) {
            v.reference(r);
        }
        let directions = [&mut self.first_direction, &mut self.second_direction];
        for r in directions.into_iter().flatten() {
            v.reference(r);
        }
    }
}

impl Links for SolidConversion {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(id) = &mut self.source {
            v.feature(id);
        }
    }
}

impl Links for crate::implicit::MeshConversion {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for id in self.references_mut() {
            v.feature(id);
        }
    }
}

impl Links for Box<crate::bladed_wheel::BladedWheel> {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(id) = &mut self.of {
            v.feature(id);
        }
        for r in self.references_mut() {
            v.reference(r);
        }
    }
}

impl Links for Box<crate::lens::Lens> {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(id) = &mut self.of {
            v.feature(id);
        }
        for r in self.references_mut() {
            v.reference(r);
        }
    }
}

// new-tool: links

impl Links for Box<crate::volute::Volute> {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(id) = &mut self.of {
            v.feature(id);
        }
        for r in self.references_mut() {
            v.reference(r);
        }
    }
}
