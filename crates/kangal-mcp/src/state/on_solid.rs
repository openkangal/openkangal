// SPDX-License-Identifier: AGPL-3.0-or-later
//! The names of what lies on one shown solid, as every tool writes and
//! takes them (docs/design/mcp.md §4, "Names of faces, edges and vertices").
//! Made once for a solid: the names of a bladed wheel asked for one by one
//! take a minute.

use super::*;
use kangal_core::body::AllNames;
use kangal_core::session::NamesOn;

pub struct OnSolid<'a> {
    pub shape: &'a Shape,
    pub names: NamesOn<'a>,
    all: AllNames,
}

impl<'a> OnSolid<'a> {
    pub fn new(s: &'a Session, shape: &'a Shape) -> OnSolid<'a> {
        OnSolid {
            shape,
            names: s.names_on(shape.feature),
            all: shape.all_names(),
        }
    }

    /// What `sub` is called inside the program.
    pub fn name(&self, sub: SubRef) -> &SubName {
        self.all.of(sub)
    }

    /// The name of a feature of the solid's part.
    pub fn feature(&self, id: FeatureId) -> String {
        let name = self.names.feature(id).map(str::to_owned);
        name.unwrap_or_else(|| numbered(id))
    }

    /// The topological name: `Face(Pad.1:Side.2)`.
    pub fn text(&self, sub: SubRef) -> String {
        self.text_of(sub, None, &|id| self.feature(id))
    }

    fn text_of(
        &self,
        sub: SubRef,
        owner: Option<FeatureId>,
        name: &dyn Fn(FeatureId) -> String,
    ) -> String {
        kangal_core::naming::sub_text(self.name(sub), owner, name)
    }

    /// As the dialogs show it: `Pad.1 Edge.2`, in a product
    /// `Plate.1\Pad.1 Edge.2`.
    pub fn display(&self, sub: SubRef) -> String {
        self.names.sub(self.shape.owner(self.name(sub)), sub)
    }

    /// The label of a face, as selection boxes and messages show it.
    pub fn label(&self, sub: SubRef) -> Option<String> {
        match self.name(sub) {
            SubName::Face(face) => Some(self.names.face(face)),
            _ => None,
        }
    }

    /// Is `sub` called `name` when it is asked for on `feature`: by its
    /// topological name (the faces `feature` made without their feature
    /// too), the name the dialogs show or a face's label, on a solid of
    /// another document with or without its component?
    pub fn is_called(&self, feature: FeatureId, sub: SubRef, name: &str) -> bool {
        let own = |id| self.feature(id);
        if crate::names::same_faces(&self.text(sub), name)
            || crate::names::same_faces(&self.text_of(sub, Some(feature), &own), name)
            || self.display(sub) == name
            || self.label(sub).is_some_and(|l| l == name)
        {
            return true;
        }
        if !self.names.of_another() {
            return false;
        }
        let owner = self.shape.owner(self.name(sub));
        let in_part = match self.name(sub) {
            SubName::Face(face) => self.names.face_in_part(face),
            _ => String::new(),
        };
        in_part == name || self.names.sub_in_part(owner, sub) == name || self.was(sub, name)
    }

    /// Was `sub` called `name` before the names of its part were known here:
    /// `Face(#10:Side.1)` or `\Side.1`?
    fn was(&self, sub: SubRef, name: &str) -> bool {
        if !is_old(name) {
            return false;
        }
        let label = match self.name(sub) {
            SubName::Face(face) if name.starts_with('\\') => {
                let whole = self.names.face_in_part(face);
                whole.find('\\').map(|at| whole[at..].to_owned())
            }
            _ => None,
        };
        label.as_deref() == Some(name)
            || crate::names::same_faces(&self.text_of(sub, None, &numbered), name)
    }
}

/// Is `name` written with the numbers of features, or without its feature,
/// as names of solids of other documents once were?
pub fn is_old(name: &str) -> bool {
    name.starts_with('\\') || name.contains("(#") || name.contains(",#")
}

/// A feature nothing names.
pub fn numbered(id: FeatureId) -> String {
    format!("#{}", id.0)
}
