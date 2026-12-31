// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Profile box of the surface Extrude and Revolve
//! (docs/design/surface-options.md §3): a whole sketch, or any curves of the
//! model: sketch elements, edges, curves and boundaries.

use crate::command::{Cx, Field, FieldValue, Pick, SelFilter, SelItem};
use crate::doc::{FeatureId, Reference};
use crate::reference::final_body;
use crate::wireframe as wf;

/// The row that has the view pick single curves of a sketch.
pub(crate) const SINGLE: &str = "f_gsd_single_curves";

/// The boxed curves a command sweeps.
#[derive(Clone, Default)]
pub(crate) struct ProfileBox {
    pub items: Vec<Reference>,
    /// In the view a click on a sketch takes the curve under the cursor, not
    /// the sketch.
    pub single: bool,
    picks: Vec<Pick>,
}

impl ProfileBox {
    /// What the box of a feature holds: a sketch, or curves.
    pub fn of(sketch: Option<FeatureId>, curves: &[Reference]) -> ProfileBox {
        ProfileBox {
            items: match sketch {
                Some(id) => vec![Reference::Plane(id)],
                None => curves.to_vec(),
            },
            single: (curves.iter()).any(|r| matches!(r, Reference::Element { .. })),
            picks: Vec::new(),
        }
    }

    /// The sketch when the box holds one sketch and nothing else.
    pub fn sketch(&self, cx: &Cx) -> Option<FeatureId> {
        match self.items[..] {
            [Reference::Plane(id)] if cx.doc.sketch(id).is_some() => Some(id),
            _ => None,
        }
    }

    pub fn filter(&self) -> SelFilter {
        if self.single {
            SelFilter::WireframeElement
        } else {
            SelFilter::Wireframe
        }
    }

    pub fn slot(&self, active: bool) -> FieldValue {
        FieldValue::Slot {
            filled: match self.picks[..] {
                [] => None,
                [one] => Some(one),
                _ => Some(Pick::Several(self.picks.len())),
            },
            active,
        }
    }

    /// The row under the box.
    pub fn row(&self) -> Field {
        Field {
            key: SINGLE,
            value: FieldValue::Bool(self.single),
        }
    }

    pub fn sync(&mut self, cx: &Cx) {
        self.picks = (self.items.iter())
            .map(|r| crate::transformation::pick_of(cx, r))
            .collect();
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.picks.clear();
    }

    /// Would the box take this click?
    pub fn wants(&self, cx: &Cx, item: &SelItem) -> bool {
        crate::transformation::reference_of(item)
            .is_some_and(|r| is_sketch(cx, &r) || gives_curves(cx, &r))
    }

    /// Takes a click: a sketch in place of the sketch held; a curve beside
    /// what is held, or out when it is held already. An error says why not.
    pub fn take(
        &mut self,
        cx: &Cx,
        editing: Option<FeatureId>,
        item: &SelItem,
    ) -> Result<(), &'static str> {
        let r = crate::transformation::reference_of(item).ok_or("err_gsd_profile_curve")?;
        let r = whole_curve(cx, r);
        if after(cx, editing, &r) {
            return Err("err_ref_later");
        }
        // A sketch without curves is taken: the note says what it lacks.
        if !is_sketch(cx, &r) && !gives_curves(cx, &r) {
            return Err("err_gsd_profile_curve");
        }
        let held = self.sketch(cx);
        match r {
            Reference::Plane(id) if held.is_some() && cx.doc.sketch(id).is_some() => {
                self.items = vec![r];
            }
            r => match self.items.iter().position(|x| *x == r) {
                Some(i) => {
                    self.items.remove(i);
                }
                None => self.items.push(r),
            },
        }
        self.sync(cx);
        Ok(())
    }
}

fn is_sketch(cx: &Cx, r: &Reference) -> bool {
    matches!(r, Reference::Plane(id) if cx.doc.sketch(*id).is_some())
}

/// Does `r` read the feature `editing`, or one made after it? Such an
/// element cannot be its input.
pub(crate) fn after(cx: &Cx, editing: Option<FeatureId>, r: &Reference) -> bool {
    editing.is_some_and(|me| {
        r.features()
            .iter()
            .any(|&f| f == me || cx.doc.is_downstream(f, me))
    })
}

/// Does `r` stand for curves and nothing else, as the model is now?
pub(crate) fn gives_curves(cx: &Cx, r: &Reference) -> bool {
    let body = final_body(&cx.build);
    let mut geo = wf::Geo::default();
    wf::gather(&cx.doc, &cx.build, &body, r, &mut geo).is_ok()
        && !geo.curves.is_empty()
        && !geo.has_surfaces()
        && (geo.points.is_empty()
            || matches!(r, Reference::Plane(id) if cx.doc.sketch(*id).is_some()))
}

/// An edge of a wire result stands for the whole curve (the whole
/// curve is selected); other picks stay as they are.
pub(crate) fn whole_curve(cx: &Cx, r: Reference) -> Reference {
    if let Reference::Sub(_) = r {
        if let Some(&owner) = r.features().last() {
            let wire =
                cx.doc
                    .feature(owner)
                    .is_some_and(|f| f.kind.is_geometry_feature())
                    && cx.build.body(owner).is_some_and(|b| {
                        b.solid.kind() == Some(kangal_kernel::brep::BodyKind::Wire)
                    });
            if wire {
                return Reference::Plane(owner);
            }
        }
    }
    r
}
