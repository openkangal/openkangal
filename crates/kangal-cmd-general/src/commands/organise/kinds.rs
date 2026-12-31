// SPDX-License-Identifier: AGPL-3.0-or-later
//! Show by Kind: one box per kind of object, on while any of the kind is
//! shown; OK hides or shows all of the kinds changed, in one undo step.

use super::{dialog, row};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};
use crate::doc::{Document, Feature, FeatureKind};

/// The rows, in the order shown.
const KINDS: [&str; 7] = [
    "f_kind_bodies",
    "f_kind_surfaces",
    "f_kind_sketches",
    "f_kind_points",
    "f_kind_lines",
    "f_kind_planes",
    "f_kind_axes",
];

/// The row a feature belongs to; `None` for one that has no Hide/Show of its
/// own (a pad shows through its body, a consumed sketch with its feature).
fn kind_of(doc: &Document, f: &Feature) -> Option<&'static str> {
    Some(match &f.kind {
        FeatureKind::Body if doc.operated_by(f.id).is_none() => "f_kind_bodies",
        FeatureKind::Sketch(_) => {
            let taken = doc
                .users_of(f.id)
                .into_iter()
                .any(|u| doc.feature(u).and_then(|u| u.kind.profile_sketch()) == Some(f.id));
            if taken {
                return None;
            }
            "f_kind_sketches"
        }
        FeatureKind::RefPoint(_) => "f_kind_points",
        FeatureKind::RefLine(_) => "f_kind_lines",
        FeatureKind::Plane(_) | FeatureKind::RefPlane(_) => "f_kind_planes",
        FeatureKind::AxisSystem(_) => "f_kind_axes",
        k if k.is_container() => return None,
        _ if doc.container_of(f.id).is_some_and(|c| doc.is_set(c)) => "f_kind_surfaces",
        _ => return None,
    })
}

#[derive(Default)]
pub struct ShowByKind {
    /// Each kind the part has: its row, whether any was shown, and the box.
    kinds: Vec<(&'static str, bool, bool)>,
}

impl ShowByKind {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Command for ShowByKind {
    fn id(&self) -> &'static str {
        "show_by_kind"
    }

    fn prompt(&self) -> &'static str {
        "prompt_show_by_kind"
    }

    fn request(&self) -> Request {
        dialog(None)
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.kinds = KINDS
            .into_iter()
            .filter_map(|key| {
                let mut of = cx
                    .doc
                    .state
                    .features
                    .iter()
                    .filter(|f| kind_of(&cx.doc, f) == Some(key))
                    .peekable();
                of.peek()?;
                let shown = of.any(|f| !f.hidden);
                Some((key, shown, shown))
            })
            .collect();
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        self.kinds
            .iter()
            .map(|(key, _, on)| row(key, FieldValue::Bool(*on)))
            .collect()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (Some(kind), FieldValue::Bool(on)) =
            (self.kinds.iter_mut().find(|k| k.0 == key), value)
        {
            kind.2 = on;
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let changes: Vec<_> = cx
            .doc
            .state
            .features
            .iter()
            .filter_map(|f| {
                let kind = kind_of(&cx.doc, f)?;
                let (_, was, on) = self.kinds.iter().find(|k| k.0 == kind)?;
                (was != on && f.hidden == *on).then_some((f.id, !on))
            })
            .collect();
        if !changes.is_empty() {
            cx.doc.checkpoint();
            for (id, hidden) in changes {
                if let Some(f) = cx.doc.feature_mut(id) {
                    f.hidden = hidden;
                }
            }
        }
        Ok(Flow::Finish)
    }
}
