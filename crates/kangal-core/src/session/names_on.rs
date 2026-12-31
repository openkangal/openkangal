// SPDX-License-Identifier: AGPL-3.0-or-later
//! The names of the faces, edges and vertices of a shown solid, in the
//! words of the part it comes from (docs/design/mcp.md, "Names of faces,
//! edges and vertices"). In a product, in an analysis and around a part
//! edited in context the solids are those of other documents: a face is
//! named by its feature there, after the name of its component
//! (`Plate.1\Hole.1\Side.1`), the same in every document that shows it.

use super::Session;
use crate::analysis_placed::Names;
use crate::command::SelItem;
use crate::doc::{Document, FeatureId};
use crate::i18n::{tr, Lang};
use crate::naming::{FaceName, SubName, SubRef};
use crate::product::is_context_item;
use crate::workspace::assembly::View;
use kangal_kernel::brep::BodyKind;

/// Names what lies on one shown solid ([`Session::names_on`]).
pub struct NamesOn<'a> {
    lang: Lang,
    doc: &'a Document,
    /// The names of the features of the part the solid comes from; `None`
    /// for a solid of the open part.
    part: Option<&'a Names>,
    /// What stands before them: the component (`Pump.1\Flange.2`), empty in
    /// a part and in an analysis of one.
    solid: String,
}

impl NamesOn<'_> {
    /// Does the solid come from another document?
    pub fn of_another(&self) -> bool {
        self.part.is_some()
    }

    /// The solid's component, empty in a part.
    pub fn solid(&self) -> &str {
        &self.solid
    }

    /// The name of `feature` in the solid's part.
    pub fn feature(&self, feature: FeatureId) -> Option<&str> {
        match self.part {
            Some(names) => names.get(&feature).map(String::as_str),
            None => self.doc.feature(feature).map(|f| f.name.as_str()),
        }
    }

    /// `name` after the solid's component.
    fn placed(&self, name: String) -> String {
        match self.solid.is_empty() {
            true => name,
            false => format!("{}\\{name}", self.solid),
        }
    }

    /// The label of a face, as selection boxes and messages show it:
    /// `Pad.1\Side.2`, in a product `Plate.1\Pad.1\Side.2`.
    pub fn face(&self, face: &FaceName) -> String {
        self.placed(self.face_in_part(face))
    }

    /// [`NamesOn::face`] without the component.
    pub fn face_in_part(&self, face: &FaceName) -> String {
        let name = |f| self.feature(f).unwrap_or_default();
        crate::body::face_label(
            self.lang,
            name(face.feature),
            face.role,
            face.element.0,
            face.piece,
            face.instance.map(|i| (i.number, name(i.of))),
        )
    }

    /// The name of `sub` by the feature `owner` and its number on the solid:
    /// `Pad.1 Edge.2`, in a product `Plate.1\Pad.1 Edge.2`.
    pub fn sub(&self, owner: FeatureId, sub: SubRef) -> String {
        self.placed(self.sub_in_part(owner, sub))
    }

    /// [`NamesOn::sub`] without the component.
    pub fn sub_in_part(&self, owner: FeatureId, sub: SubRef) -> String {
        let (kind, index) = match sub {
            SubRef::Face(i) => ("name_face", i),
            SubRef::Edge(i) => ("name_edge", i),
            SubRef::Vertex(i) => ("name_vertex", i),
        };
        let owner = self.feature(owner).unwrap_or_default();
        format!("{owner} {}.{}", tr(self.lang, kind), index + 1)
    }
}

impl View {
    /// The name of the `i`-th of `shapes`: its component's, `Pump.1\Flange.2`,
    /// with the body where the part has several solids. An analysis of the
    /// product calls it the same.
    pub fn solid_name(&self, i: usize) -> String {
        let Some(o) = self.origins.get(i) else {
            return String::new();
        };
        let solid = |k: usize| self.shapes[k].solid.kind() == Some(BodyKind::Solid);
        let others = (self.origins.iter().enumerate())
            .any(|(k, other)| k != i && other.path == o.path && (solid(k) || !solid(i)));
        match o.names.get(&o.body).filter(|_| others) {
            Some(body) => format!("{}\\{body}", o.name),
            None => o.name.clone(),
        }
    }
}

impl Session {
    /// The names of what lies on the solid shown under `on` (or that holds
    /// feature `on`).
    pub fn names_on(&self, on: FeatureId) -> NamesOn<'_> {
        let (part, solid) = match self.part_behind(on) {
            Some((names, solid)) => (Some(names), solid),
            None => (None, String::new()),
        };
        NamesOn {
            lang: self.lang,
            doc: &self.cx.doc,
            part,
            solid,
        }
    }

    /// The names of the part of another document a shown solid comes from,
    /// and of the component that holds it.
    fn part_behind(&self, on: FeatureId) -> Option<(&Names, String)> {
        if let Some(source) = self.context.as_ref().and_then(|c| c.source(on)) {
            return Some((&source.names, source.component.clone()));
        }
        if self.cx.doc.is_product() {
            let i = self.assembly.shapes.iter().position(|s| s.feature == on)?;
            let names = &self.assembly.origins.get(i)?.names;
            return Some((names, self.assembly.solid_name(i)));
        }
        let source = self.cx.analysis.source.as_ref()?;
        let placed = source.placed_as(self.cx.build.home(on));
        // The solids of an analysed part share its names.
        let first = || source.placed().first().filter(|_| !source.is_product());
        let placed = placed.or_else(first)?;
        let solid = match placed.component.is_empty() {
            true => String::new(),
            false => placed.name.clone(),
        };
        Some((&placed.names, solid))
    }

    /// The solids of other documents this one shows, with their names: those
    /// of the components of a product or of what an analysis takes.
    pub fn solids_of_others(&self) -> Vec<(FeatureId, String)> {
        if self.cx.doc.is_product() {
            let shapes = self.assembly.shapes.iter().enumerate();
            return shapes
                .map(|(i, s)| (s.feature, self.assembly.solid_name(i)))
                .collect();
        }
        let source = self.cx.analysis.source.as_ref();
        let placed = source.map_or(&[][..], |s| s.placed());
        placed.iter().map(|p| (p.shown, p.name.clone())).collect()
    }

    /// The solid that `face`, named without one, lies on: the one it was
    /// picked on, else the only one that has it.
    pub(super) fn holder_of(&self, face: &FaceName) -> FeatureId {
        let own = !self.cx.doc.is_product();
        if own && self.context.is_none() {
            return face.feature;
        }
        let wanted = SubName::Face(*face);
        let held = self.active.as_ref().map(|c| c.held()).unwrap_or_default();
        let on: Vec<FeatureId> = held
            .iter()
            .filter_map(|i| match i {
                SelItem::Sub { feature, name } if *name == wanted => Some(*feature),
                _ => None,
            })
            .collect();
        if own {
            let other = on.iter().all(|f| is_context_item(*f));
            return *on.first().filter(|_| other).unwrap_or(&face.feature);
        }
        if let Some(on) = on.first() {
            return *on;
        }
        let mut with = (self.cx.build.shapes.iter()).filter(|s| s.faces.contains(face));
        match (with.next(), with.next()) {
            (Some(only), None) => only.feature,
            _ => face.feature,
        }
    }
}
