// SPDX-License-Identifier: AGPL-3.0-or-later
//! When the analysed document changed: does it matter to its studies
//! (docs/design/analysis-document.md, "The part")? A part that was only looked
//! at in another way, painted or hidden, keeps all that was read of it.

use crate::analysis::Analysis;
use crate::analysis_layups::LaidBody;
use crate::analysis_placed::names_of;
use crate::analysis_source::Source;
use crate::analysis_stamp::stamp;
use crate::build::ShapeMark;
use crate::drawing::{fingerprint, source_text};
use crate::product::LinkKind;
use crate::session::Session;
use crate::shape_text::shape_text;

/// The part as it was read: its shape as text and its solids.
#[derive(Clone, Debug, Default)]
pub(crate) struct Read {
    print: String,
    shapes: Vec<ShapeMark>,
}

impl Read {
    pub(crate) fn of(s: &Session) -> Read {
        Read {
            print: shape_print(s),
            shapes: s.cx.build.shapes.iter().map(|x| x.mark()).collect(),
        }
    }

    /// Is the part `s` holds still that one?
    fn holds(&self, s: &Session) -> bool {
        let now = &s.cx.build.shapes;
        self.shapes.len() == now.len()
            && self.shapes.iter().zip(now).all(|(a, b)| a.is_of(b))
            && self.print == shape_print(s)
    }
}

/// The print of the shape of the part `s` holds.
///
/// Decision: sheet metal that is shown flat (Fold/Unfold) is another shape,
/// though the document is the same: a study reads the solids as they are shown.
pub(crate) fn shape_print(s: &Session) -> String {
    let flat = if s.built_unfolded { " flat" } else { "" };
    fingerprint(&(shape_text(&s.cx.doc) + flat))
}

impl Source {
    /// Has the part `s` holds, read before as this one, only another look now?
    /// Then nothing of it has to be read again; that takes seconds for each layup.
    ///
    /// Decision: a product is read anew: its components have no layups.
    pub(crate) fn is_only_looked_at(&self, s: &Session) -> bool {
        self.link.kind == LinkKind::Part
            && self.link.name == s.cx.doc.state.name
            && self.materials == s.cx.doc.state.materials
            && self.not_updated == (s.needs_update() || s.cx.build.any_failed())
            && self.failed == s.first_failure()
            && self.read.holds(s)
            && self.placed.first().is_none_or(|p| p.names == names_of(s))
    }

    /// The layups of the part `s` holds, from `known` where its shape is the same.
    pub(crate) fn layups_of(s: &Session, known: Option<&Source>) -> Vec<LaidBody> {
        let Some(known) = known.filter(|k| k.read.holds(s)) else {
            return LaidBody::of(s);
        };
        let named = known.layups.iter().map(|l| {
            let now = s.cx.doc.feature(l.layup).map(|f| f.name.clone());
            LaidBody {
                name: now.unwrap_or_default(),
                ..l.clone()
            }
        });
        named.collect()
    }

    /// With the print of each part from `of`, by its permanent id.
    fn printed(mut self, of: impl Fn(&str) -> Option<String>) -> Source {
        let is_product = self.is_product();
        for p in &mut self.placed {
            let Some(print) = of(&p.part) else { continue };
            p.fingerprint = match is_product {
                true => placed_print(&print, &p.at),
                false => print,
            };
        }
        self.fingerprint = match is_product {
            true => together(&self.placed),
            false => of(&self.link.id).unwrap_or(self.fingerprint),
        };
        self
    }

    /// Do the results `a` keeps belong to this document as it is?
    fn has_results_of(&self, a: &Analysis) -> bool {
        let is = |s: &crate::analysis::Study| {
            let kept = s.solution.as_ref();
            kept.is_some_and(|k| k.stamp == stamp(a, s, self))
        };
        a.studies.iter().any(is)
    }

    /// This document with the solids `a` wants in a simpler shape, printed so
    /// that the results `a` keeps still hold if they did.
    ///
    /// Decision: results kept before names and what is hidden were left out of
    /// the print hold under the longer one, and are not computed again for that.
    pub(crate) fn ready_for<'s>(
        self,
        a: &Analysis,
        part: impl Fn(&str) -> Option<&'s Session>,
    ) -> Source {
        let solved = a.studies.iter().any(|s| s.solution.is_some());
        let other = solved.then(|| self.clone());
        let own = self.made_simpler(&a.simpler);
        let Some(other) = other.filter(|_| !own.has_results_of(a)) else {
            return own;
        };
        // It never said that a part is shown flat.
        let folded = |id: &str| part(id).filter(|s| !s.built_unfolded);
        let longer = |id: &str| Some(fingerprint(&source_text(&folded(id)?.cx.doc)));
        let other = other.printed(longer).made_simpler(&a.simpler);
        match other.has_results_of(a) {
            true => other,
            false => own,
        }
    }
}

/// The print of a part at its place in a product.
pub(crate) fn placed_print(part: &str, at: &kangal_kernel::transform::Transform) -> String {
    fingerprint(&format!("{part} {at:?}"))
}

/// The print of a product with these solids.
pub(crate) fn together(placed: &[crate::analysis_placed::PlacedBody]) -> String {
    let prints: Vec<&str> = placed.iter().map(|p| p.fingerprint.as_str()).collect();
    fingerprint(&prints.join(" "))
}
