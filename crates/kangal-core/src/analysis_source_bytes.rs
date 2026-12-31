// SPDX-License-Identifier: AGPL-3.0-or-later
//! The analysed part or product as bytes, for a study computed in another
//! process (docs/design/simulation-jobs.md, "A study in the worker"): its
//! solids with where they come from, their materials, layups, mechanisms and
//! reference geometry, the documents other designs are made of, what is
//! missing, and what the stamps are made of. Everything a [`Source`] holds goes
//! along, whatever the kind of study, but bodies that are no solids, which no
//! study reads. A new member of it is written here: [`Source::from_bytes`] does
//! not compile without it.

use crate::absent::Absent;
use crate::analysis_bends::BentWall;
use crate::analysis_detail::MadeSimpler;
use crate::analysis_frames::{FrameJoint, FrameNow};
use crate::analysis_layups::LaidBody;
use crate::analysis_mechanism::{MechanismNow, WrittenMechanism};
use crate::analysis_placed::PlacedBody;
use crate::analysis_reference::ReferenceGeometry;
use crate::analysis_source::Source;
use crate::doc::{Document, FeatureId};
use crate::kept_geometry::{laid, shapes};
use crate::material::MaterialTable;
use crate::product::{ComponentId, Link};
use crate::standard_part::library::Choice;
use glam::{DMat3, DVec3};
use kangal_kernel::stored::{Damaged, Reader, Writer};
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// All but the solids and the plies.
#[derive(Serialize, Deserialize)]
struct Head {
    link: Link,
    members: Vec<(FeatureId, FeatureId)>,
    absorbed: Vec<(FeatureId, FeatureId)>,
    placed: Vec<Placed>,
    /// The names of the features of each part, once however often it is there.
    names: Vec<Vec<(FeatureId, String)>>,
    materials: MaterialTable,
    fingerprint: String,
    not_updated: bool,
    failed: Option<String>,
    absent: Vec<Absent>,
    mechanisms: Vec<WrittenMechanism>,
    reference: ReferenceGeometry,
    layups: Vec<Laying>,
    #[serde(default)]
    welds: Vec<(u32, Option<crate::analysis::WeldForm>)>,
    bent: Vec<BentWall>,
    frames: Vec<FrameHead>,
    simpler: MadeSimpler,
    /// As in their files.
    designs: Vec<String>,
    key: (u64, u64),
}

/// A [`FrameNow`]; the bars of all frames follow the solids.
#[derive(Serialize, Deserialize)]
struct FrameHead {
    name: String,
    bars: usize,
    joints: Vec<FrameJoint>,
}

/// A [`LaidBody`]; its plies follow the solids, unless there is a reason why
/// there are none.
#[derive(Serialize, Deserialize)]
struct Laying {
    body: FeatureId,
    layup: FeatureId,
    name: String,
    why_not: Option<String>,
}

impl Laying {
    fn of(l: &LaidBody) -> Laying {
        Laying {
            body: l.body,
            layup: l.layup,
            name: l.name.clone(),
            why_not: l.laid.as_ref().err().cloned(),
        }
    }

    fn read(self, r: &mut Reader) -> Result<LaidBody, Damaged> {
        Ok(LaidBody {
            body: self.body,
            layup: self.layup,
            name: self.name,
            laid: match self.why_not {
                Some(why) => Err(why),
                None => Ok(Arc::new(laid::read(r)?)),
            },
        })
    }
}

/// A [`PlacedBody`]; `names` is a place in [`Head::names`].
#[derive(Serialize, Deserialize)]
struct Placed {
    shown: FeatureId,
    component: Vec<ComponentId>,
    part: String,
    body: FeatureId,
    name: String,
    turn: [f64; 9],
    shift: [f64; 3],
    hidden: bool,
    fingerprint: String,
    names: usize,
    standard: Option<Choice>,
}

fn placed(p: &PlacedBody, names: usize) -> Placed {
    Placed {
        shown: p.shown,
        component: p.component.clone(),
        part: p.part.clone(),
        body: p.body,
        name: p.name.clone(),
        turn: p.at.rot.to_cols_array(),
        shift: p.at.translation.to_array(),
        hidden: p.hidden,
        fingerprint: p.fingerprint.clone(),
        names,
        standard: p.standard.as_deref().cloned(),
    }
}

impl Source {
    /// `None` when something of it cannot be written.
    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        let mut names: Vec<&Arc<BTreeMap<FeatureId, String>>> = Vec::new();
        let mut bodies = Vec::new();
        for p in &self.placed {
            let known = names.iter().position(|n| Arc::ptr_eq(n, &p.names));
            let at = known.unwrap_or_else(|| {
                names.push(&p.names);
                names.len() - 1
            });
            bodies.push(placed(p, at));
        }
        let listed = |n: &Arc<BTreeMap<FeatureId, String>>| {
            n.iter().map(|(id, name)| (*id, name.clone())).collect()
        };
        let head = Head {
            link: self.link.clone(),
            members: self.members.clone(),
            absorbed: self.absorbed.clone(),
            placed: bodies,
            names: names.into_iter().map(listed).collect(),
            materials: self.materials.clone(),
            fingerprint: self.fingerprint.clone(),
            not_updated: self.not_updated,
            failed: self.failed.clone(),
            absent: self.absent.clone(),
            mechanisms: self.mechanisms.iter().map(MechanismNow::written).collect(),
            reference: (*self.reference).clone(),
            layups: self.layups.iter().map(Laying::of).collect(),
            welds: self.welds.clone(),
            bent: self.bent.clone(),
            frames: (self.frames.iter())
                .map(|f| FrameHead {
                    name: f.name.clone(),
                    bars: f.bars.len(),
                    joints: f.joints.clone(),
                })
                .collect(),
            simpler: (*self.simpler).clone(),
            designs: self.designs.iter().map(|d| d.to_json_at(None)).collect(),
            key: self.key,
        };
        let mut w = Writer::default();
        w.text(&serde_json::to_string(&head).ok()?);
        shapes::write(&mut w, self.solids());
        shapes::write(&mut w, self.frames.iter().flat_map(|f| &f.bars));
        let plies = self.layups.iter().filter_map(|l| l.laid.as_ref().ok());
        plies.for_each(|l| laid::write(&mut w, l));
        w.finish()
    }

    /// What [`Source::to_bytes`] wrote.
    pub fn from_bytes(bytes: &[u8]) -> Result<Source, Damaged> {
        let mut r = Reader::new(bytes);
        let head: Head =
            serde_json::from_str(r.text()?).map_err(|_| Damaged("a part without its head"))?;
        let shapes = shapes::read(&mut r)?;
        let mut bars = shapes::read(&mut r)?.into_iter();
        let frames = (head.frames.into_iter()).map(|f| FrameNow {
            name: f.name,
            bars: bars.by_ref().take(f.bars).collect(),
            joints: f.joints,
        });
        let frames = frames.collect();
        let layups = head.layups.into_iter().map(|l| l.read(&mut r));
        let layups = layups.collect::<Result<_, Damaged>>()?;
        r.end()?;
        let mechanisms = head.mechanisms.into_iter().map(|m| {
            let read = MechanismNow::from_written(m);
            read.ok_or(Damaged("a law that is no formula"))
        });
        let designs = head.designs.iter().map(|text| {
            let read = Document::from_json(text);
            read.map(Arc::new)
                .map_err(|_| Damaged("a design that cannot be read"))
        });
        let names = head
            .names
            .into_iter()
            .map(|n| Arc::new(n.into_iter().collect()));
        let names: Vec<Arc<BTreeMap<FeatureId, String>>> = names.collect();
        let body = |p: Placed| {
            let turn = DMat3::from_cols_array(&p.turn);
            let at = Transform::from_parts(turn, DVec3::from(p.shift));
            Ok(PlacedBody {
                shown: p.shown,
                component: p.component,
                part: p.part,
                body: p.body,
                name: p.name,
                at: at.ok_or(Damaged("not a motion"))?,
                hidden: p.hidden,
                fingerprint: p.fingerprint,
                names: names.get(p.names).ok_or(Damaged("no names"))?.clone(),
                standard: p.standard.map(Arc::new),
            })
        };
        Ok(Source {
            link: head.link,
            shapes,
            members: head.members,
            absorbed: head.absorbed,
            placed: head
                .placed
                .into_iter()
                .map(body)
                .collect::<Result<_, Damaged>>()?,
            materials: head.materials,
            fingerprint: head.fingerprint,
            not_updated: head.not_updated,
            failed: head.failed,
            absent: head.absent,
            designs: designs.collect::<Result<_, _>>()?,
            mechanisms: Arc::new(mechanisms.collect::<Result<_, _>>()?),
            layups,
            welds: head.welds,
            bent: head.bent,
            frames,
            simpler: Arc::new(head.simpler),
            reference: Arc::new(head.reference),
            read: Default::default(),
            key: head.key,
            volumes: OnceLock::new(),
            group_changes: Default::default(),
        })
    }
}
