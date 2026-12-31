// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Import Mesh dialog (docs/design/import.md): the unit the file's
//! numbers are read in (such a file has none; mm by default), with the
//! number of triangles, whether the mesh is closed and its size as
//! information. OK adds the mesh as a feature `Mesh.n`; the same dialog
//! edits it (double-click in the tree) to change the unit.
//!
//! The dialog is opened by the import itself (`Session::import_file`), never
//! from a button: the command `mesh_import` only names its title and help.

use super::feature;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::import::{bounds::too_large, LengthUnit, MeshBody, UNIT_KEYS};
use kangal_kernel::geom::Mesh;

const UNIT: &str = "f_mesh_unit";
const TRIANGLES: &str = "f_mesh_triangles";
const STATE: &str = "f_mesh_state";
const SIZE: &str = "f_mesh_size";

/// The Import Mesh dialog; also used to redefine a `Mesh.n`.
pub struct MeshImportCommand {
    editing: Option<FeatureId>,
    data: MeshBody,
    /// Closed or not: computed once (the triangles never change here).
    closed: bool,
}

impl MeshImportCommand {
    /// The dialog with no mesh (run by name): it refuses to start.
    pub fn empty() -> Self {
        MeshImportCommand::new(MeshBody {
            unit: LengthUnit::Mm,
            source: String::new(),
            mesh: Default::default(),
        })
    }

    /// A new mesh read from a file.
    pub fn new(data: MeshBody) -> Self {
        let closed = data.mesh.is_closed();
        MeshImportCommand {
            editing: None,
            data,
            closed,
        }
    }

    pub fn edit(id: FeatureId, data: &MeshBody) -> Self {
        MeshImportCommand {
            editing: Some(id),
            ..MeshImportCommand::new(data.clone())
        }
    }

    /// The size of the box around the mesh in the chosen unit, in mm.
    fn size(&self) -> String {
        match self.data.mesh.bounds() {
            Some((lo, hi)) => {
                let d = (hi - lo) * self.data.scale();
                format!("{:.3} x {:.3} x {:.3} mm", d.x, d.y, d.z)
            }
            None => String::new(),
        }
    }
}

impl Command for MeshImportCommand {
    fn id(&self) -> &'static str {
        "mesh_import"
    }

    fn prompt(&self) -> &'static str {
        "prompt_mesh_import"
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    /// Run by name with no file read: File > Import is the way in.
    fn begin(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.editing.is_none() && self.data.mesh.triangles.is_empty() {
            return Err("err_mesh_import_no_file");
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let selected = LengthUnit::ALL
            .iter()
            .position(|u| *u == self.data.unit)
            .unwrap_or(0);
        vec![
            Field {
                key: UNIT,
                value: FieldValue::Choice {
                    options: &UNIT_KEYS,
                    selected,
                },
            },
            Field {
                key: TRIANGLES,
                value: FieldValue::Count(self.data.mesh.triangles.len()),
            },
            Field {
                key: STATE,
                value: FieldValue::Info(if self.closed {
                    "mesh_closed"
                } else {
                    "mesh_open"
                }),
            },
            Field {
                key: SIZE,
                value: FieldValue::Text,
            },
        ]
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            SIZE => self.size(),
            _ => String::new(),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (UNIT, FieldValue::Choice { selected, .. }) = (key, value) {
            if let Some(u) = LengthUnit::ALL.get(selected) {
                self.data.unit = *u;
            }
        }
    }

    fn pick(&mut self, _cx: &mut Cx, _item: &SelItem) -> Flow {
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        Some(self.data.display())
    }

    /// Editing: the preview is drawn instead of the mesh as it was.
    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.editing
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let corners = self.data.mesh.bounds();
        let corners = corners.map(|(a, b)| [a, b].map(|p| p * self.data.scale()));
        if too_large(corners.iter().flatten()).is_some() {
            return Err("err_mesh_too_large");
        }
        feature::commit(
            cx,
            self.editing,
            "Mesh",
            FeatureKind::Mesh(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
