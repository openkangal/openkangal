// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where each item stands (docs/design/study-frame.md, "States"): worked
//! out from the document and from what the host knows now, never stored.

use crate::feeds::Quantity;
use crate::graph;
use crate::items::{Analysis, Condition, Done, ItemId, Mesh, Study};
use crate::kind::{ruled, Kinds};
use crate::stamp;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// The shape of a geometry, as the analysis took it over.
#[derive(Clone, Debug, PartialEq)]
pub struct GeometryNow {
    /// The fingerprint of the shape held, or why there is none (the part is
    /// not found, not updated, has no solid).
    pub shape: Result<String, String>,
    /// The part has changed since: what stands on the shape is out of date
    /// until the change is taken over.
    pub changed: bool,
}

/// The values of a material set, for each body of its geometry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaterialNow {
    /// Body, name of the value ([`crate::property`]), value: a number, or a
    /// table over temperature. A value not known is absent, never zero.
    pub bodies: BTreeMap<String, BTreeMap<String, Value>>,
}

/// What the host knows of the outside, for the document as it is now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub geometries: BTreeMap<ItemId, GeometryNow>,
    pub materials: BTreeMap<ItemId, MaterialNow>,
    /// Per condition or local size, the labels of supports the geometry no
    /// longer has.
    pub lost: BTreeMap<ItemId, Vec<String>>,
}

/// Why a computation failed, and of what input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub stamp: String,
    pub reason: String,
}

/// The last failure of each mesh and study. Of the session, not the file.
pub type Failures = BTreeMap<ItemId, Failure>;

/// Something without which an item cannot be computed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    /// No geometry is chosen.
    Geometry,
    /// The geometry has no shape, and why.
    Shape(String),
    Mesh,
    /// No material is chosen, or a body has none.
    Material,
    /// A body's material lacks a value the study reads.
    Property {
        body: String,
        property: String,
    },
    Restraint,
    /// The condition stands on nothing.
    Support(ItemId),
    /// The geometry no longer has a face the condition stands on.
    Lost {
        condition: ItemId,
        label: String,
    },
    /// The condition lacks this value.
    Value {
        condition: ItemId,
        value: String,
    },
    /// An option of the study is absent or unusable.
    Option(String),
    /// The study that gave this was deleted.
    Input(Quantity),
    /// A feed asks for more steps than its source is asked for.
    Steps {
        from: ItemId,
        given: usize,
    },
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Missing::Geometry => write!(f, "no geometry is chosen"),
            Missing::Shape(why) => write!(f, "the geometry has no shape: {why}"),
            Missing::Mesh => write!(f, "no mesh is chosen"),
            Missing::Material => write!(f, "a body has no material"),
            Missing::Property { body, property } => {
                write!(f, "the material of {body} has no {property}")
            }
            Missing::Restraint => write!(f, "nothing holds the part"),
            Missing::Support(c) => write!(f, "condition {c} stands on nothing"),
            Missing::Lost { condition, label } => {
                write!(f, "condition {condition} stood on {label}, which is gone")
            }
            Missing::Value { condition, value } => {
                write!(f, "condition {condition} has no {value}")
            }
            Missing::Option(name) => write!(f, "the option {name} has no usable value"),
            Missing::Input(what) => write!(f, "the study that gave \"{what}\" is gone"),
            Missing::Steps { from, given } => {
                write!(f, "study {from} gives only {given} steps")
            }
        }
    }
}

/// Why something is out of date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    NeverComputed,
    /// Something it depends on changed since.
    Changed,
    /// The part changed and the change was not taken over.
    PartChanged,
}

/// Where an item stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Cannot be computed: everything that is missing.
    Incomplete(Vec<Missing>),
    /// The last computation of exactly this failed, with the reason.
    Failed(String),
    OutOfDate(Why),
    /// Complete in itself, but these items are not: input studies that are
    /// not up to date, a mesh that is incomplete or failed.
    Waiting(Vec<ItemId>),
    UpToDate,
}

/// The status and stamp of every geometry, material set, mesh, study and
/// solution of a document.
#[derive(Clone, Debug, Default)]
pub struct States {
    status: BTreeMap<ItemId, Status>,
    stamps: BTreeMap<ItemId, String>,
}

/// The input of a mesh or study as it is now.
struct InputNow {
    missing: Vec<Missing>,
    stamp: Option<String>,
    part_changed: bool,
    waiting: Vec<ItemId>,
}

impl States {
    pub fn work_out(doc: &Analysis, kinds: &Kinds, known: &Known, failures: &Failures) -> States {
        let mut out = States::default();
        for g in &doc.geometries {
            let now = known.geometries.get(&g.id);
            let status = match now.map(|n| (&n.shape, n.changed)) {
                Some((Ok(shape), changed)) => {
                    out.stamps.insert(g.id, stamp::of_geometry(g, shape));
                    if changed {
                        Status::OutOfDate(Why::PartChanged)
                    } else {
                        Status::UpToDate
                    }
                }
                Some((Err(why), _)) => Status::Incomplete(vec![Missing::Shape(why.clone())]),
                None => Status::Incomplete(vec![Missing::Geometry]),
            };
            out.status.insert(g.id, status);
        }
        for m in &doc.materials {
            let there = materials(doc, known, Some(m.id)).is_some();
            let status = if there {
                Status::UpToDate
            } else {
                Status::Incomplete(vec![Missing::Material])
            };
            out.status.insert(m.id, status);
        }
        for m in &doc.meshes {
            out.mesh(m, known, failures);
        }
        // Studies in a circle come last: what feeds them has no status then,
        // so they wait.
        let (order, circle) = graph::order(doc);
        for id in order.into_iter().chain(circle) {
            if let Some(s) = doc.study(id) {
                out.study(doc, kinds, s, known, failures);
            }
        }
        out
    }

    /// The status of `id`; `None` for a condition, a view or an unknown id.
    pub fn status(&self, id: ItemId) -> Option<&Status> {
        self.status.get(&id)
    }

    pub fn is_up_to_date(&self, id: ItemId) -> bool {
        self.status(id) == Some(&Status::UpToDate)
    }

    /// The stamp of the input of `id` now; `None` while it is not complete.
    pub fn stamp(&self, id: ItemId) -> Option<&str> {
        self.stamps.get(&id).map(String::as_str)
    }

    /// What geometry `id` lacks.
    fn shape_missing(&self, id: Option<ItemId>) -> Vec<Missing> {
        match id.and_then(|g| self.status.get(&g)) {
            Some(Status::Incomplete(missing)) => missing.clone(),
            Some(_) => Vec::new(),
            None => vec![Missing::Geometry],
        }
    }

    fn part_changed(&self, geometry: Option<ItemId>) -> bool {
        geometry.and_then(|g| self.status(g)) == Some(&Status::OutOfDate(Why::PartChanged))
    }

    fn mesh(&mut self, m: &Mesh, known: &Known, failures: &Failures) {
        let mut missing = self.shape_missing(m.geometry);
        for c in m.local.iter().filter(|c| c.active) {
            supports_missing(c, true, known, &mut missing);
        }
        let stamp = (m.geometry.and_then(|g| self.stamp(g)))
            .filter(|_| missing.is_empty())
            .map(|g| stamp::of_mesh(m, g));
        let changed = self.part_changed(m.geometry);
        let input = InputNow {
            missing,
            stamp,
            part_changed: changed,
            waiting: Vec::new(),
        };
        self.decide(m.id, input, m.done.as_ref(), failures);
    }

    fn study(
        &mut self,
        doc: &Analysis,
        kinds: &Kinds,
        s: &Study,
        known: &Known,
        failures: &Failures,
    ) {
        // `check` refuses a study of an unknown kind; it has no state.
        let Some(kind) = kinds.get(&s.kind) else {
            return;
        };
        let mut missing = self.shape_missing(s.geometry);
        if s.mesh.and_then(|m| doc.mesh(m)).is_none() {
            missing.push(Missing::Mesh);
        }
        let material = materials(doc, known, s.material);
        match material {
            Some(now) => {
                let read = kind.reads(s).properties;
                for (body, values) in &now.bodies {
                    let absent = |p: &&&str| values.get(**p).is_none_or(Value::is_null);
                    missing.extend(read.iter().filter(absent).map(|p| Missing::Property {
                        body: body.clone(),
                        property: (*p).to_owned(),
                    }));
                }
            }
            None => missing.push(Missing::Material),
        }
        for (c, rule) in ruled(kind, s) {
            supports_missing(c, rule.on_support, known, &mut missing);
            let absent = |v: &&&str| c.values.get(**v).is_none_or(Value::is_null);
            missing.extend(rule.values.iter().filter(absent).map(|v| Missing::Value {
                condition: c.id,
                value: (*v).to_owned(),
            }));
        }
        missing.extend(kind.missing(s));
        for f in &s.feeds {
            let source = f.from.and_then(|id| doc.study(id));
            let Some(source) = source else {
                missing.push(Missing::Input(f.what));
                continue;
            };
            let given = kinds.get(&source.kind).map_or(0, |k| k.steps(source));
            if matches!(f.step, crate::StepChoice::Modes { last, .. } if last > given) {
                missing.push(Missing::Steps {
                    from: source.id,
                    given,
                });
            }
        }

        let mesh_state = s.mesh.and_then(|m| self.status(m));
        let mut waiting: Vec<ItemId> = Vec::new();
        if matches!(mesh_state, Some(Status::Incomplete(_) | Status::Failed(_))) {
            waiting.extend(s.mesh);
        }
        // A source may feed several quantities; it is waited for once.
        let sources: BTreeSet<ItemId> = graph::sources(s).collect();
        waiting.extend(sources.into_iter().filter(|f| !self.is_up_to_date(*f)));

        let feeds: Option<Vec<_>> = (s.feeds.iter())
            .map(|f| Some((*f, self.stamp(f.from?)?.to_owned())))
            .collect();
        let mesh = s.mesh.and_then(|m| self.stamp(m));
        let stamp = match (mesh, material, feeds) {
            (Some(mesh), Some(material), Some(feeds)) if missing.is_empty() => {
                Some(stamp::of_study(kind, s, mesh, material, &feeds))
            }
            _ => None,
        };
        let changed = self.part_changed(s.geometry);
        let input = InputNow {
            missing,
            stamp,
            part_changed: changed,
            waiting,
        };
        self.decide(s.id, input, s.solution.done.as_ref(), failures);
        if let Some(status) = self.status.get(&s.id).cloned() {
            self.status.insert(s.solution.id, status);
        }
        if let Some(stamp) = self.stamps.get(&s.id).cloned() {
            self.stamps.insert(s.solution.id, stamp);
        }
    }

    /// The status of a mesh or study. A result whose stamp fits holds, even
    /// when a solution it was made from is no longer kept: the stamp covers
    /// the whole chain.
    fn decide(&mut self, id: ItemId, input: InputNow, done: Option<&Done>, failures: &Failures) {
        let InputNow {
            missing,
            stamp,
            part_changed,
            waiting,
        } = input;
        let is_now = |s: &str| stamp.as_deref() == Some(s);
        let status = if !missing.is_empty() {
            Status::Incomplete(missing)
        } else if part_changed {
            Status::OutOfDate(Why::PartChanged)
        } else if done.is_some_and(|d| is_now(&d.stamp)) {
            Status::UpToDate
        } else if let Some(f) = failures.get(&id).filter(|f| is_now(&f.stamp)) {
            Status::Failed(f.reason.clone())
        } else if !waiting.is_empty() {
            Status::Waiting(waiting)
        } else if done.is_some() {
            Status::OutOfDate(Why::Changed)
        } else {
            Status::OutOfDate(Why::NeverComputed)
        };
        self.status.insert(id, status);
        if let Some(stamp) = stamp {
            self.stamps.insert(id, stamp);
        }
    }
}

/// The values of material set `id`, when its geometry has bodies.
fn materials<'a>(doc: &Analysis, known: &'a Known, id: Option<ItemId>) -> Option<&'a MaterialNow> {
    let set = doc.material(id?)?;
    set.geometry?;
    known
        .materials
        .get(&set.id)
        .filter(|m| !m.bodies.is_empty())
}

fn supports_missing(c: &Condition, on_support: bool, known: &Known, out: &mut Vec<Missing>) {
    if on_support && c.supports.is_empty() {
        out.push(Missing::Support(c.id));
    }
    let lost = known.lost.get(&c.id).into_iter().flatten();
    out.extend(lost.map(|label| Missing::Lost {
        condition: c.id,
        label: label.clone(),
    }));
}
