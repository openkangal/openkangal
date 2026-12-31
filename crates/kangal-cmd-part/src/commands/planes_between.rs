// SPDX-License-Identifier: AGPL-3.0-or-later
//! Planes Between (docs/design/gsd-options-3.md): a number of planes spread
//! evenly between two planes, each a Plane of type Between
//! (`PlaneDef::Between`) whose ratio places it, made in one undo step.
//!
//! The dialog opens with its two plane boxes; an empty box waits (the
//! prompt says what to pick, OK says what is missing). The preview shows
//! every plane the values make; the note row says why they make none.

use super::feature::{self, Outcome};
use super::reference::RefCommand;
use crate::body::Failure;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureKind, Reference};
use crate::i18n::Lang;
use crate::reference::{self, PlaneDef};
use kangal_kernel::geom::Mesh;

const NOTE: &str = "f_pb_state";
const BOXES: [&str; 2] = ["f_pb_plane1", "f_pb_plane2"];
const INSTANCES: &str = "f_pb_instances";
/// The most planes one Planes Between makes.
pub const MAX_PLANES: u32 = 1000;

/// The Planes Between dialog.
pub struct PlanesBetween {
    planes: [Option<Reference>; 2],
    shown: [Option<Pick>; 2],
    active: usize,
    /// How many planes go between the two.
    instances: u32,
    result: Outcome<Mesh>,
}

impl Default for PlanesBetween {
    fn default() -> Self {
        PlanesBetween {
            planes: [None, None],
            shown: [None, None],
            active: 0,
            instances: 1,
            result: Outcome::Missing("err_pb_missing"),
        }
    }
}

/// The Between planes `instances` makes between `first` and `second`:
/// ratios 1/(n+1) .. n/(n+1).
pub fn between_planes(first: &Reference, second: &Reference, instances: u32) -> Vec<PlaneDef> {
    let n = instances.clamp(1, MAX_PLANES);
    (1..=n)
        .map(|i| PlaneDef::Between {
            first: first.clone(),
            second: second.clone(),
            ratio: f64::from(i) / f64::from(n + 1),
        })
        .collect()
}

impl PlanesBetween {
    fn definitions(&self) -> Option<Vec<PlaneDef>> {
        let [Some(a), Some(b)] = &self.planes else {
            return None;
        };
        Some(between_planes(a, b, self.instances))
    }

    /// Every plane resolved now, merged into one preview mesh.
    fn compute(&self, cx: &Cx) -> Outcome<Mesh> {
        let Some(defs) = self.definitions() else {
            return Outcome::Missing("err_pb_missing");
        };
        if self.planes[0] == self.planes[1] {
            return Outcome::Failed(Failure::from("err_pb_same_plane"));
        }
        let mut mesh = Mesh::default();
        for def in defs {
            let kind = FeatureKind::RefPlane(def);
            match reference::resolve_now(&cx.doc, &cx.build, &kind) {
                Ok(r) => {
                    if let Some(m) = RefCommand::preview_mesh(cx, &r) {
                        mesh.tris.extend(m.tris);
                        mesh.edges.extend(m.edges);
                        mesh.edge_of.extend(m.edge_of);
                    }
                }
                Err(key) => return Outcome::Failed(Failure::from(key)),
            }
        }
        Outcome::Made(mesh)
    }
}

impl Command for PlanesBetween {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        "gsd_planes_between"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ref_plane"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Plane),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows: Vec<Field> = BOXES
            .iter()
            .enumerate()
            .map(|(k, &key)| Field {
                key,
                value: FieldValue::Slot {
                    filled: self.planes[k].as_ref().and(self.shown[k]),
                    active: self.active == k,
                },
            })
            .collect();
        rows.push(Field {
            key: INSTANCES,
            value: FieldValue::Integer {
                value: i64::from(self.instances),
                min: 1,
                max: i64::from(MAX_PLANES),
            },
        });
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        for k in 0..2 {
            self.shown[k] = self.planes[k]
                .as_ref()
                .map(|r| crate::transformation::pick_of(cx, r));
        }
        self.result = self.compute(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (INSTANCES, FieldValue::Integer { value, .. }) => {
                self.instances = value.clamp(1, i64::from(MAX_PLANES)) as u32
            }
            (key, FieldValue::Slot { filled, active }) => {
                if let Some(k) = BOXES.iter().position(|b| *b == key) {
                    if filled.is_none() {
                        self.planes[k] = None;
                    }
                    if active || filled.is_none() {
                        self.active = k;
                    }
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.active >= 2 || !cx.accepts(SelFilter::Plane, item) {
            return Flow::Continue;
        }
        let Some(r) = crate::transformation::reference_of(item) else {
            return Flow::Continue;
        };
        self.planes[self.active] = Some(r);
        // On to the other box while it is empty.
        if let Some(next) = (0..2).find(|&k| self.planes[k].is_none()) {
            self.active = next;
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().cloned()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.compute(cx).ready()?;
        let mut defs = self.definitions().ok_or("err_pb_missing")?.into_iter();
        let first = defs.next().ok_or("err_pb_missing")?;
        feature::commit_with(cx, None, "Plane", |_| FeatureKind::RefPlane(first));
        for def in defs {
            cx.doc.add("Plane", FeatureKind::RefPlane(def));
        }
        Ok(Flow::Finish)
    }
}
