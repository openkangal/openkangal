// SPDX-License-Identifier: AGPL-3.0-or-later
//! The limits of a surface that is made up to an element: a plane, a planar
//! face or a surface (docs/design/surface-options.md §14).

use super::surface_ops::owner_of;
use crate::command::{Cx, Field, FieldValue, Pick, SelItem};
use crate::doc::Reference;
use crate::reference::final_body;
use crate::wireframe as wf;
use kangal_kernel::brep::BodyKind;

/// What a click stands for in a limit box: a curved face of a surface
/// result is the whole surface, a flat one its plane.
pub(super) fn limit_of(cx: &Cx, item: &SelItem) -> Option<Reference> {
    let r = crate::transformation::reference_of(item)?;
    let body = final_body(&cx.build);
    if wf::plane(&cx.doc, &cx.build, &body, &r).is_ok() {
        return Some(r);
    }
    let whole = owner_of(cx, &r, BodyKind::Sheet).map(Reference::Plane);
    Some(whole.unwrap_or(r))
}

/// Is `r` something a surface can be made up to?
pub(super) fn is_limit(cx: &Cx, r: &Reference) -> bool {
    let mut geo = wf::Geo::default();
    let body = final_body(&cx.build);
    wf::gather(&cx.doc, &cx.build, &body, r, &mut geo).is_ok()
        && geo.has_surfaces()
        && geo.curves.is_empty()
        && geo.points.is_empty()
}

/// One limit of a dialog: by a length, or up to the element in its box.
#[derive(Default)]
pub(super) struct LimitBox {
    pub up_to: bool,
    item: Option<Reference>,
    pick: Option<Pick>,
}

impl LimitBox {
    pub fn of(item: &Option<Reference>) -> LimitBox {
        LimitBox {
            up_to: item.is_some(),
            item: item.clone(),
            pick: None,
        }
    }

    /// The element the limit goes up to.
    pub fn element(&self) -> Option<Reference> {
        self.item.clone().filter(|_| self.up_to)
    }

    /// Does the limit wait for its element?
    pub fn waits(&self) -> bool {
        self.up_to && self.item.is_none()
    }

    pub fn clear(&mut self) {
        self.item = None;
        self.pick = None;
    }

    pub fn sync(&mut self, cx: &Cx) {
        let shown = self.item.as_ref();
        self.pick = shown.map(|r| crate::transformation::pick_of(cx, r));
    }

    /// Takes a click; the same element again empties the box.
    pub fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        let r = limit_of(cx, item)
            .filter(|r| is_limit(cx, r))
            .ok_or("err_extrapolate_up_to")?;
        self.item = (self.item.as_ref() != Some(&r)).then_some(r);
        Ok(())
    }

    /// The rows: how the limit is given, then its length or its box.
    pub fn rows(&self, keys: [&'static str; 3], by: f64, active: bool) -> Vec<Field> {
        const BY: &[&str] = &["opt_limit_length", "opt_limit_up_to"];
        self.rows_by(keys, BY, FieldValue::Length(by), active)
    }

    /// [`LimitBox::rows`] of a limit given by an angle.
    pub fn angle_rows(&self, keys: [&'static str; 3], by: f64, active: bool) -> Vec<Field> {
        const BY: &[&str] = &["opt_limit_angle", "opt_limit_up_to"];
        self.rows_by(keys, BY, FieldValue::Angle(by), active)
    }

    fn rows_by(
        &self,
        [kind, length, slot]: [&'static str; 3],
        options: &'static [&'static str],
        by: FieldValue,
        active: bool,
    ) -> Vec<Field> {
        let value = FieldValue::Choice {
            options,
            selected: usize::from(self.up_to),
        };
        let second = if self.up_to {
            Field {
                key: slot,
                value: FieldValue::Slot {
                    filled: self.item.as_ref().and(self.pick),
                    active,
                },
            }
        } else {
            Field {
                key: length,
                value: by,
            }
        };
        vec![Field { key: kind, value }, second]
    }
}
