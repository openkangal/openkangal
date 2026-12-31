// SPDX-License-Identifier: AGPL-3.0-or-later
//! The layups of an analysed part: a study can take its walls from the plies
//! of a body (docs/design/composites.md, "A study takes over a layup").

use crate::analysis_source::Source;
use crate::build::Shape;
use crate::doc::{FeatureId, FeatureKind};
use crate::layup::{resolve, Laid};
use crate::naming::Role;
use crate::session::Session;
use std::sync::Arc;

/// The plies of a body and the faces they gave it.
#[derive(Clone, Debug)]
pub struct LaidBody {
    /// The body its solid is shown under.
    pub body: FeatureId,
    pub layup: FeatureId,
    /// The layup's name in the tree.
    pub name: String,
    /// The plies on their surface, or why there are none.
    pub laid: Result<Arc<Laid>, String>,
}

impl LaidBody {
    /// Of the part session `s` holds; bodies with several layups have several.
    pub fn of(s: &Session) -> Vec<LaidBody> {
        let (doc, build) = (&s.cx.doc, &s.cx.build);
        let body_of = |f: FeatureId| build.body(build.home(f));
        let mut out = Vec::new();
        for f in &doc.state.features {
            let FeatureKind::Layup(def) = &f.kind else {
                continue;
            };
            // Plies without a solid have no body to study, a core has no plies.
            let body = build.home(f.id);
            let made = |shape: &Shape| shape.faces.iter().any(|n| n.feature == f.id);
            let solid = build.shapes.iter().find(|x| x.feature == body);
            if !def.solid || def.makes_core() || !solid.is_some_and(made) {
                continue;
            }
            let laid = resolve(doc, build, def, f.id, &body_of);
            out.push(LaidBody {
                body,
                layup: f.id,
                name: f.name.clone(),
                laid: laid
                    .map(Arc::new)
                    .map_err(|why| why.text(s.cx.options.language)),
            });
        }
        out
    }

    /// The faces of `solid` on the surface the plies are laid on, and those
    /// over the plies. `None` when the body has faces of anything else: then it
    /// is more than its plies.
    pub fn faces(&self, solid: &Shape) -> Option<[Vec<usize>; 2]> {
        if solid.faces.iter().any(|n| n.feature != self.layup) {
            return None;
        }
        let of = |role: Role| -> Vec<usize> {
            let own = solid.faces.iter().enumerate();
            own.filter(|(_, n)| n.role == role).map(|n| n.0).collect()
        };
        Some([of(Role::StartCap), of(Role::EndCap)])
    }
}

impl Source {
    /// The layup of the solid shown under `body`; the first one of several.
    pub fn layup(&self, body: FeatureId) -> Option<&LaidBody> {
        self.layups.iter().find(|l| l.body == body)
    }
}
