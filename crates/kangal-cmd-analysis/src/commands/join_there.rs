// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a mesh failed: the faces there are joined for the mesh, the rule for
//! slivers is switched on, or a mesh is made in any case, with one click
//! (docs/design/mesh-joined-faces.md, "In the window", mesh-in-any-case.md).

use super::analysis_setup::{write, NO_ANALYSIS};
use crate::analysis::{Item, ItemId, Join, LocalSize, MeshPart, Support};
use crate::command::{Cx, Field, FieldValue};

pub(super) const HERE: &str = "f_ana_join_here";
pub(super) const SLIVERS: &str = "f_ana_join_rule";
pub(super) const ANY_CASE: &str = "f_ana_any_case_now";

/// What can still be tried after a failure.
#[derive(Clone, Default)]
pub(super) struct JoinThere {
    mesh: ItemId,
    /// The faces at the failure, unless they are joined already.
    faces: Vec<Support>,
    /// The rule is off.
    rule: bool,
    /// So is the mesh in any case.
    exact: bool,
}

impl JoinThere {
    pub(super) fn of(mesh: &MeshPart, faces: Vec<Support>) -> JoinThere {
        let joined = mesh.local_sizes.iter().any(|i| {
            let on = |f: &Support| i.supports.iter().any(|s| s.is_same(f));
            i.what.joined == Some(Join::Together) && faces.iter().all(on)
        });
        JoinThere {
            mesh: mesh.id,
            faces: if joined { Vec::new() } else { faces },
            rule: !mesh.detail.join_slivers,
            exact: !mesh.detail.in_any_case,
        }
    }

    pub(super) fn push_fields(&self, out: &mut Vec<Field>) {
        let offered = [
            (HERE, !self.faces.is_empty()),
            (SLIVERS, self.rule),
            (ANY_CASE, self.exact),
        ];
        for (key, _) in offered.into_iter().filter(|o| o.1) {
            out.push(Field {
                key,
                value: FieldValue::Button { enabled: true },
            });
        }
    }

    /// Changes the mesh settings as button `key` says; false when it is not one of
    /// these.
    pub(super) fn press(&self, cx: &mut Cx, key: &str) -> Result<bool, &'static str> {
        if ![HERE, SLIVERS, ANY_CASE].contains(&key) {
            return Ok(false);
        }
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let what = LocalSize {
            joined: Some(Join::Together),
            ..LocalSize::of(1.0)
        };
        if key != HERE {
            let detail = &mut next.mesh_mut(self.mesh).ok_or(NO_ANALYSIS)?.detail;
            match key {
                SLIVERS => detail.join_slivers = true,
                _ => detail.in_any_case = true,
            }
        } else {
            let (id, name) = next.name_new(what.base());
            let mesh = next.mesh_mut(self.mesh).ok_or(NO_ANALYSIS)?;
            mesh.local_sizes.push(Item {
                id,
                name,
                supports: self.faces.clone(),
                groups: Vec::new(),
                what,
                over_time: Vec::new(),
                rows: Vec::new(),
                varies: None,
            });
        }
        write(cx, next);
        Ok(true)
    }
}
