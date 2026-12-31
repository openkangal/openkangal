// SPDX-License-Identifier: AGPL-3.0-or-later
//! Align Mesh (docs/design/mesh-fit.md, *Align*): an imported mesh turned and
//! moved until its datums lie on the axes and planes of the part, or until it
//! lies on the body it is a scan of (align_fit.rs).

use super::align_fit::OnBody;
use super::{mesh_at, mesh_to_begin, row, slot};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::mesh_tools::align::{companions, motion, move_mesh, WAYS};
use crate::transformation::{item_geometry, item_of, pick_of, reference_of, Geometry};
use kangal_kernel::geom::Mesh;
use kangal_kernel::transform::Transform;

const MESH: &str = "f_align_mesh";
const WAY: &str = "f_align_way";
const DATUM_OR_BODY: &[&str] = &["opt_align_datums", "opt_align_body"];
const DATUMS: [&str; 3] = ["f_align_first", "f_align_second", "f_align_third"];
const TO: [&str; 2] = ["f_align_first_to", "f_align_second_to"];
const ALONG: &str = "f_align_along";
const TURN: &str = "f_align_turn";
const SHIFT: &str = "f_align_shift";

/// Named as [`WAYS`].
const NAMES: &[&str] = &[
    "opt_align_x",
    "opt_align_y",
    "opt_align_z",
    "opt_align_minus_x",
    "opt_align_minus_y",
    "opt_align_minus_z",
];

pub struct AlignMesh {
    mesh: Option<FeatureId>,
    datums: [Option<Reference>; 3],
    /// What the boxes show.
    picks: [Option<Pick>; 3],
    /// Indices into [`WAYS`].
    to: [usize; 2],
    /// The datums beside the mesh go with it.
    along: bool,
    /// The box the next click fills: the mesh, then the datums.
    active: usize,
    /// Laid on a body, not on the axes.
    is_on_body: bool,
    on_body: OnBody,
    motion: Result<Transform, &'static str>,
    refused: Option<&'static str>,
}

impl Default for AlignMesh {
    fn default() -> AlignMesh {
        AlignMesh {
            mesh: None,
            datums: [None, None, None],
            picks: [None; 3],
            to: [2, 0],
            along: true,
            active: 0,
            is_on_body: false,
            on_body: OnBody::default(),
            motion: Err("err_align_missing"),
            refused: None,
        }
    }
}

fn imported(cx: &Cx, id: FeatureId) -> bool {
    (cx.doc.feature(id)).is_some_and(|f| matches!(f.kind, FeatureKind::Mesh(_)))
}

fn geometry(cx: &Cx, r: &Reference) -> Option<Geometry> {
    item_geometry(cx, &item_of(r)?)
}

impl AlignMesh {
    fn ready(&self) -> Result<(FeatureId, Transform), &'static str> {
        let mesh = self.mesh.ok_or("err_align_no_mesh")?;
        Ok((mesh, self.motion?))
    }
}

impl Command for AlignMesh {
    fn id(&self) -> &'static str {
        "gt_mesh_align"
    }

    fn prompt(&self) -> &'static str {
        if self.active == 0 {
            "prompt_gt_mesh_align"
        } else if self.is_on_body {
            self.on_body.prompt()
        } else {
            "prompt_gt_mesh_align_datum"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.mesh = mesh_to_begin(cx).map(|m| m.0).filter(|m| imported(cx, *m));
        if self.mesh.is_none() {
            // The one imported mesh beside others made from it.
            let mut all = cx
                .doc
                .state
                .features
                .iter()
                .map(|f| f.id)
                .filter(|f| imported(cx, *f));
            let first = all.next();
            self.mesh = first.filter(|_| all.next().is_none());
        }
        self.active = usize::from(self.mesh.is_some());
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.mesh = self.mesh.filter(|m| imported(cx, *m));
        let read = |r: &Option<Reference>| r.as_ref().and_then(|r| geometry(cx, r));
        let datums = [0, 1, 2].map(|k| read(&self.datums[k]));
        self.picks = [0, 1, 2].map(|k| self.datums[k].as_ref().map(|r| pick_of(cx, r)));
        self.on_body.sync(cx, self.mesh);
        self.motion = match self.is_on_body {
            true => self.on_body.motion(),
            false => motion(datums, self.to.map(|k| WAYS[k])),
        };
    }

    fn fields(&self) -> Vec<Field> {
        let way = |k: usize| FieldValue::Choice {
            options: NAMES,
            selected: self.to[k],
        };
        let which = FieldValue::Choice {
            options: DATUM_OR_BODY,
            selected: usize::from(self.is_on_body),
        };
        let mut out = vec![
            slot(MESH, self.mesh.map(Pick::Feature), self.active == 0),
            row(WAY, which),
        ];
        if self.is_on_body {
            self.on_body.push_fields(self.active != 0, &mut out);
        } else {
            out.extend([
                slot(DATUMS[0], self.picks[0], self.active == 1),
                row(TO[0], way(0)),
                slot(DATUMS[1], self.picks[1], self.active == 2),
                row(TO[1], way(1)),
                slot(DATUMS[2], self.picks[2], self.active == 3),
            ]);
        }
        out.push(row(ALONG, FieldValue::Bool(self.along)));
        if let Ok(t) = &self.motion {
            let angle = (0.5 * (t.rot.x_axis.x + t.rot.y_axis.y + t.rot.z_axis.z - 1.0))
                .clamp(-1.0, 1.0)
                .acos();
            out.push(row(
                TURN,
                FieldValue::Reading {
                    value: angle,
                    unit: Unit::Angle,
                    approx: false,
                },
            ));
            out.push(row(
                SHIFT,
                FieldValue::ReadingPoint {
                    v: t.translation.to_array(),
                    approx: false,
                },
            ));
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let at = (std::iter::once(MESH).chain(DATUMS)).position(|k| k == key);
        match (value, at) {
            (FieldValue::Slot { filled, active }, Some(k)) => {
                if filled.is_none() {
                    match k.checked_sub(1) {
                        None => self.mesh = None,
                        Some(k) => self.datums[k] = None,
                    }
                }
                if active {
                    self.active = k;
                }
            }
            (FieldValue::Choice { selected, .. }, None) if key == WAY => {
                self.is_on_body = selected == 1;
                self.active = self.active.min(1);
            }
            (value, None) if self.is_on_body && key != ALONG => {
                if self.on_body.set_field(key, value) {
                    self.active = 1;
                }
            }
            (FieldValue::Choice { selected, .. }, None) => {
                if let Some(k) = TO.iter().position(|k| *k == key) {
                    self.to[k] = selected.min(WAYS.len() - 1);
                }
            }
            (FieldValue::Bool(b), None) if key == ALONG => self.along = b,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.active == 0 {
            match mesh_at(cx, item) {
                Some((id, _)) if imported(cx, id) => {
                    self.mesh = Some(id);
                    self.active = 1;
                }
                Some(_) => self.refused = Some("err_align_made"),
                None => self.refused = Some("err_align_no_mesh"),
            }
            return Flow::Continue;
        }
        if self.is_on_body {
            self.refused = self.on_body.pick(cx, self.mesh, item).err();
            return Flow::Continue;
        }
        let k = self.active - 1;
        let what = item_geometry(cx, item).filter(|g| *g != Geometry::Other);
        match (what, reference_of(item)) {
            (Some(Geometry::Point(_)), Some(_)) if k == 0 => {
                self.refused = Some("err_align_direction")
            }
            (Some(_), Some(r)) => {
                self.datums[k] = Some(r);
                if let Some(next) = (0..3).find(|k| self.datums[*k].is_none()) {
                    self.active = next + 1;
                }
            }
            _ => self.refused = Some("err_align_datum"),
        }
        Flow::Continue
    }

    fn text(&self, key: &str, lang: crate::i18n::Lang) -> String {
        self.on_body.text(key, lang)
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.on_body.press(cx, self.mesh, key)?;
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        match self.is_on_body {
            true => self.on_body.held(),
            false => Vec::new(),
        }
    }

    fn overlay(&self) -> Overlay {
        match self.is_on_body {
            true => self.on_body.overlay(),
            false => Overlay::default(),
        }
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn preview(&self, cx: &Cx) -> Option<Mesh> {
        let (mesh, t) = self.ready().ok()?;
        Some(cx.build.shape(mesh)?.mesh.moved(&t))
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.ready().ok().map(|r| r.0)
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.ready().map(|_| ()))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let (mesh, t) = self.ready()?;
        let picked: Vec<FeatureId> = (self.datums.iter().flatten())
            .flat_map(Reference::features)
            .collect();
        let others = match self.along {
            true => companions(&cx.doc, mesh, &picked),
            false => Vec::new(),
        };
        cx.doc.checkpoint();
        move_mesh(&mut cx.doc, mesh, &others, &t);
        cx.select_only(mesh);
        Ok(Flow::Finish)
    }
}
