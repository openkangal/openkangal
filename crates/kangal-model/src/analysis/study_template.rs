// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies kept as a template (docs/design/study-projects.md): one or a
//! chain of them with their meshes, materials and conditions, and the few
//! values whoever uses it is asked for. A template is a copy: a later change
//! of the studies it was made from does not touch it.

use super::{
    leaves, measured, with_leaf, Analysis, Input, Item, ItemId, LeafValue, MeshPart, Study,
    StudyKind,
};
use crate::doc::FeatureId;
use crate::units::Quantity;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Map;
use std::collections::BTreeMap;

const GONE: &str = "err_ana_input_unknown";

/// A value a template asks for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    /// What the form calls it.
    pub name: String,
    /// The study of the chain it belongs to.
    pub study: ItemId,
    /// The restraint or load of that study, or its mesh; absent: a setting
    /// of the study.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemId>,
    /// Where it stands in it ([`super::leaves`]).
    pub path: String,
    /// The least and the most the form takes, as the value is kept; what is
    /// outside is refused. Absent: no limit of the form's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub least: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most: Option<f64>,
}

impl Asked {
    /// Without a name and limits.
    fn plain(study: ItemId, item: Option<ItemId>, path: String) -> Asked {
        Asked {
            name: String::new(),
            study,
            item,
            path,
            least: None,
            most: None,
        }
    }

    /// Is `value` within its limits?
    pub fn takes(&self, value: &LeafValue) -> bool {
        let v = match value {
            LeafValue::Number(v) => *v,
            LeafValue::Count(n) => *n as f64,
            _ => return true,
        };
        self.least.is_none_or(|least| v >= least) && self.most.is_none_or(|most| v <= most)
    }

    fn limits_hold(&self) -> bool {
        let both = [self.least, self.most];
        both.iter().flatten().all(|v| v.is_finite())
            && self.least.zip(self.most).is_none_or(|(a, b)| a <= b)
    }
}

/// What such a value is now.
#[derive(Clone, Debug, PartialEq)]
pub struct AskedValue {
    pub value: LeafValue,
    /// What it measures and how much is added to it for the unit the
    /// quantity is held in ([`super::measured`]).
    pub measures: Option<(Quantity, f64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudyTemplate {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// The permanent id of the part or product whose faces the conditions
    /// stand on; in an analysis of another one they come without faces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// The studies and what they need, with ids of their own.
    pub chain: Analysis,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<Asked>,
}

/// What a template brought into an analysis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brought {
    /// The new studies, in the order of the chain.
    pub studies: Vec<ItemId>,
    /// Conditions that wait for their faces.
    pub open: Vec<String>,
    /// Local sizes left out: they are nothing without their faces.
    pub left_out: Vec<String>,
}

/// Values that are ids, not numbers a person gives.
fn is_id(path: &str) -> bool {
    let mut parts = path.rsplit('.').filter(|p| p.parse::<usize>().is_err());
    let last = parts.next();
    last.is_none_or(|p| matches!(p, "flies" | "shields" | "only"))
}

fn look(of: &impl Serialize, path: &str) -> Option<AskedValue> {
    let value = leaves(of).into_iter().find(|l| l.path == path)?.value;
    let measures = measured(of, path);
    Some(AskedValue { value, measures })
}

/// The lengths of a mesh that can be asked for.
const OF_MESH: [&str; 2] = ["size", "sag"];

fn of_mesh(mesh: &MeshPart, path: &str) -> Option<AskedValue> {
    let v = match path {
        "size" => mesh.size?,
        "sag" => mesh.sag?,
        _ => return None,
    };
    Some(AskedValue {
        value: LeafValue::Number(v),
        measures: Some((Quantity::Length, 0.0)),
    })
}

fn put<T: Serialize + DeserializeOwned>(
    into: &mut T,
    path: &str,
    value: &LeafValue,
) -> Result<(), String> {
    *into = with_leaf(into, path, value)?;
    Ok(())
}

impl StudyTemplate {
    /// Every value of the chain that could be asked for.
    pub fn offered(&self) -> Vec<Asked> {
        let mut out = Vec::new();
        let mut meshes = Vec::new();
        for s in &self.chain.studies {
            let mut add = |item: Option<ItemId>, of: Vec<super::Leaf>| {
                let of = of.into_iter().filter(|l| !is_id(&l.path));
                let given = of.filter(|l| !matches!(l.value, LeafValue::Name(_)));
                out.extend(given.map(|l| Asked::plain(s.id, item, l.path)));
            };
            add(None, leaves(&s.kind));
            for r in &s.restraints {
                add(Some(r.id), leaves(&r.what));
            }
            for l in &s.loads {
                add(Some(l.id), leaves(&l.what));
            }
            let mesh = self.chain.mesh_of(s);
            // One mesh several studies share is asked for once.
            if !meshes.contains(&mesh.id) {
                meshes.push(mesh.id);
                let there = OF_MESH.into_iter();
                let there = there.filter(|p| of_mesh(mesh, p).is_some());
                out.extend(there.map(|path| Asked::plain(s.id, Some(mesh.id), path.to_owned())));
            }
        }
        out
    }

    /// What `asked` is in the chain; none: it has no such value.
    pub fn value(&self, asked: &Asked) -> Option<AskedValue> {
        let s = self.chain.study(asked.study)?;
        let path = &asked.path;
        let Some(id) = asked.item else {
            return look(&s.kind, path);
        };
        if let Some(r) = s.restraints.iter().find(|r| r.id == id) {
            return look(&r.what, path);
        }
        if let Some(l) = s.loads.iter().find(|l| l.id == id) {
            return look(&l.what, path);
        }
        let mesh = self.chain.mesh_of(s);
        (mesh.id == id).then(|| of_mesh(mesh, path)).flatten()
    }

    /// What the item of `asked` is called; empty for a setting of the study.
    pub fn item_name(&self, asked: &Asked) -> &str {
        let study = self.chain.study(asked.study);
        let Some((s, id)) = study.zip(asked.item) else {
            return "";
        };
        let of = s.supported().find(|i| i.id == id).map(|i| i.name);
        of.unwrap_or(&self.chain.mesh_of(s).name)
    }

    /// Sets value `asked`; else in words why it cannot be.
    pub fn set(&mut self, asked: &Asked, value: &LeafValue) -> Result<(), String> {
        if !asked.takes(value) {
            return Err(format!("{} is outside its limits", asked.name));
        }
        let before = self.clone();
        let done = self.set_one(asked, value);
        if done.is_err() {
            *self = before;
        }
        done
    }

    fn set_one(&mut self, asked: &Asked, value: &LeafValue) -> Result<(), String> {
        let gone = || format!("it has no value '{}' now", asked.path);
        let mesh = self.chain.study(asked.study).map(|s| s.mesh);
        let path = &asked.path;
        if let Some(mesh) = mesh.filter(|m| Some(*m) == asked.item) {
            let own = match value {
                LeafValue::Number(v) => *v,
                LeafValue::Count(n) => *n as f64,
                _ => return Err(format!("'{path}' takes a number")),
            };
            if !(own.is_finite() && own > 0.0) {
                return Err(format!("'{path}' takes a length above 0"));
            }
            let mesh = self.chain.mesh_mut(mesh).ok_or_else(gone)?;
            match path.as_str() {
                "size" => mesh.size = Some(own),
                "sag" => mesh.sag = Some(own),
                _ => return Err(gone()),
            }
            return Ok(());
        }
        let s = self.chain.study_mut(asked.study).ok_or_else(gone)?;
        match asked.item {
            None => put(&mut s.kind, path, value)?,
            Some(id) => {
                let restraint = s.restraints.iter_mut().find(|r| r.id == id);
                let load = s.loads.iter_mut().find(|l| l.id == id);
                match (restraint, load) {
                    (Some(r), _) => put(&mut r.what, path, value)?,
                    (_, Some(l)) => put(&mut l.what, path, value)?,
                    _ => return Err(gone()),
                }
            }
        }
        s.values_hold()
            .map_err(|name| format!("{name} cannot be computed with that value"))
    }

    /// The reason when a file has one that cannot be used.
    pub(super) fn fault(&self) -> Option<String> {
        let own = |what: &str| Some(format!("template {}: {what}", self.name));
        if self.name.trim().is_empty() || self.chain.studies.is_empty() {
            return own("no name or no study");
        }
        if !self.chain.templates.is_empty() {
            return own("a template in a template");
        }
        if let Some(a) = self
            .asked
            .iter()
            .find(|a| self.value(a).is_none() || !a.limits_hold())
        {
            return own(&a.name);
        }
        let (_, detail) = self.chain.holds_together().err()?;
        own(&detail)
    }
}

/// Which id something of the template has in the analysis it goes into.
#[derive(Default)]
struct Ids(BTreeMap<ItemId, ItemId>);

impl Ids {
    fn of(&self, old: ItemId) -> Option<ItemId> {
        self.0.get(&old).copied()
    }
}

impl StudyKind {
    /// The bodies and restraints it names, by their new ids; one that is not
    /// there is no longer named.
    fn renamed(mut self, ids: &Ids) -> StudyKind {
        if let StudyKind::Impact(hit) = &mut self {
            hit.flies = hit.flies.and_then(|id| ids.of(id));
            let shields: Vec<ItemId> = hit.shields.ids().filter_map(|id| ids.of(id)).collect();
            // No more than there were.
            hit.shields = super::Shields::try_from(shields).unwrap_or_default();
        }
        if let Some(shaking) = self.shaking_mut() {
            shaking.only = shaking.only.and_then(|id| ids.of(id));
        }
        self
    }
}

impl Analysis {
    /// Studies `ids`, with all that go into them, as a template. The values
    /// asked for are the caller's to choose ([`StudyTemplate::offered`]).
    pub fn template_of(&self, name: &str, ids: &[ItemId]) -> StudyTemplate {
        let ids = self.with_inputs(ids);
        let mut chain = Analysis {
            document: None,
            connections: Vec::new(),
            sources: Vec::new(),
            parameter_studies: Vec::new(),
            hand_checks: Vec::new(),
            // How bodies are computed on and what of a mesh is doubtful is of the document.
            simpler: Vec::new(),
            mesh_limits: Vec::new(),
            report: None,
            templates: Vec::new(),
            extra: Map::new(),
            ..self.clone()
        };
        chain.studies.retain(|s| ids.contains(&s.id));
        for s in &mut chain.studies {
            (s.solution, s.place) = (None, None);
            s.runs.clear();
            s.kept.clear();
            s.off.inputs.retain(|i| ids.contains(&i.from));
        }
        for b in &mut chain.bodies {
            // The mesh and the material of a body are not the study's.
            (b.mesh, b.material) = (None, None);
        }
        chain.drop_unused();
        let used: Vec<ItemId> = chain.supported().flat_map(|i| i.groups.to_vec()).collect();
        chain.groups.retain(|g| used.contains(&g.id));
        StudyTemplate {
            name: name.to_owned(),
            comment: String::new(),
            part: self.document.as_ref().map(|d| d.id.clone()),
            chain,
            asked: Vec::new(),
        }
    }

    /// Are the faces of `t` those of the part analysed here?
    pub fn has_faces_of(&self, t: &StudyTemplate) -> bool {
        let own = self.document.as_ref().map(|d| &d.id);
        own.is_some() && own == t.part.as_ref()
    }

    /// Puts the studies of `t` behind the others, with meshes and materials
    /// of their own.
    pub fn bring(&mut self, t: &StudyTemplate) -> Result<Brought, &'static str> {
        let mut next = self.clone();
        let faces = self.has_faces_of(t);
        let mut ids = Ids::default();
        let mut out = Brought::default();
        for m in &t.chain.materials {
            let there = next.materials.iter().find(|o| o.material == m.material);
            let new = match there.map(|o| o.id) {
                Some(id) => id,
                None => {
                    let id = next.new_id();
                    next.materials.push(super::OwnMaterial {
                        id,
                        material: m.material.clone(),
                    });
                    id
                }
            };
            ids.0.insert(m.id, new);
        }
        if faces {
            for g in &t.chain.groups {
                let same = |o: &&super::FaceGroup| {
                    (&o.picked, o.rule, &o.found) == (&g.picked, g.rule, &g.found)
                };
                let there = next.groups.iter().find(same).map(|o| o.id);
                let new = there.unwrap_or_else(|| {
                    let id = next.new_id();
                    next.groups.push(super::FaceGroup { id, ..g.clone() });
                    id
                });
                ids.0.insert(g.id, new);
            }
            for b in &t.chain.bodies {
                let here: FeatureId = b.shown();
                if let Some(own) = next.bodies.iter().find(|o| o.shown() == here) {
                    ids.0.insert(b.id, own.id);
                }
            }
        }
        let how = How {
            faces,
            keeps: false,
        };
        for m in &t.chain.meshes {
            let (id, name) = next.name_new("Tetrahedron Mesh");
            let mut mesh = MeshPart {
                id,
                name,
                body: m.body.filter(|_| faces),
                local_sizes: Vec::new(),
                ..m.clone()
            };
            for size in &m.local_sizes {
                let stood = !size.supports.is_empty() || !size.groups.is_empty();
                if stood && !faces {
                    out.left_out.push(size.name.clone());
                    continue;
                }
                let new = next.brought(size, size.what.base(), how, &mut ids);
                mesh.local_sizes.push(new);
            }
            ids.0.insert(m.id, mesh.id);
            next.meshes.push(mesh);
        }
        // The studies of a chain stand in any order: all have their ids
        // before one is led to another.
        for s in &t.chain.studies {
            let (id, _) = next.name_new(s.kind.base());
            ids.0.insert(s.id, id);
            out.studies.push(id);
        }
        for s in &t.chain.studies {
            let new = next.bring_study(t, s, faces, &mut ids)?;
            if !faces {
                let mut old = s.supported();
                let waits = new.supported().filter(|_| {
                    let was = old.next();
                    was.is_some_and(|i| !i.supports.is_empty() || !i.groups.is_empty())
                });
                out.open.extend(waits.map(|i| i.name.to_owned()));
            }
            next.studies.push(new);
        }
        next.links_hold()?;
        next.drop_unused();
        *self = next;
        Ok(out)
    }

    fn bring_study(
        &mut self,
        t: &StudyTemplate,
        s: &Study,
        faces: bool,
        ids: &mut Ids,
    ) -> Result<Study, &'static str> {
        // The lines of a chart are named after the items of the study that
        // draws it: where one is taken the names must stay.
        let mut inputs = t.chain.studies.iter().flat_map(|o| &o.inputs);
        let how = How {
            faces,
            keeps: inputs.any(|i| i.from == s.id && i.course.is_some()),
        };
        let mut new = s.clone();
        new.id = ids.of(s.id).ok_or(GONE)?;
        let taken = |name: &str| self.studies.iter().any(|o| o.name == name);
        if taken(&s.name) {
            let base = s.kind.base();
            let mut free = (1u32..)
                .map(|n| format!("{base}.{n}"))
                .filter(|n| !taken(n));
            new.name = free.next().ok_or(GONE)?;
        }
        self.count_name(s.kind.base(), &new.name);
        new.number = self.studies.iter().map(|s| s.number).max().unwrap_or(0) + 1;
        new.restraints = self.brought_all(&s.restraints, |r| r.base(), how, ids);
        new.off.restraints = self.brought_all(&s.off.restraints, |r| r.base(), how, ids);
        new.loads = self.brought_all(&s.loads, |l| l.base(), how, ids);
        new.off.loads = self.brought_all(&s.off.loads, |l| l.base(), how, ids);
        for sensor in &mut new.sensors {
            (sensor.id, sensor.name) = self.name_new(sensor.what.base());
        }
        new.mesh = ids.of(s.mesh).ok_or(GONE)?;
        new.material = match s.material {
            Some(old) => Some(ids.of(old).ok_or(GONE)?),
            None => None,
        };
        if !faces {
            // The lines of a list are named after what the part has.
            new.entries.clear();
        }
        new.kind = s.kind.renamed(ids);
        for i in new.inputs.iter_mut().chain(&mut new.off.inputs) {
            follow(i, ids)?;
        }
        Ok(new)
    }

    /// The next new `<base>.<n>` comes behind `name`.
    fn count_name(&mut self, base: &str, name: &str) {
        let n = name.strip_prefix(base).and_then(|n| n.strip_prefix('.'));
        if let Some(n) = n.and_then(|n| n.parse::<u32>().ok()) {
            let made = self.counters.entry(base.to_owned()).or_insert(0);
            // One this high was not counted up to.
            *made = (*made).max(n.min(u32::MAX / 2));
        }
    }

    fn brought_all<T: Clone>(
        &mut self,
        items: &[Item<T>],
        base: impl Fn(T) -> &'static str,
        how: How,
        ids: &mut Ids,
    ) -> Vec<Item<T>> {
        let mut out = Vec::with_capacity(items.len());
        for i in items {
            out.push(self.brought(i, base(i.what.clone()), how, ids));
        }
        out
    }

    /// `item` with a new id, and a new name unless it keeps its own.
    fn brought<T: Clone>(
        &mut self,
        item: &Item<T>,
        base: &str,
        how: How,
        ids: &mut Ids,
    ) -> Item<T> {
        let (id, fresh) = self.name_new(base);
        ids.0.insert(item.id, id);
        let mut new = item.clone();
        new.id = id;
        if how.keeps {
            self.count_name(base, &new.name);
        } else {
            new.name = fresh;
        }
        if how.faces {
            new.groups = item.groups.iter().filter_map(|g| ids.of(*g)).collect();
        } else {
            new.supports.clear();
            new.groups.clear();
        }
        new
    }
}

/// How the items of a study come along.
#[derive(Clone, Copy)]
struct How {
    /// With the faces they stand on.
    faces: bool,
    /// With their names.
    keeps: bool,
}

fn follow(input: &mut Input, ids: &Ids) -> Result<(), &'static str> {
    input.from = ids.of(input.from).ok_or(GONE)?;
    if let Some(to) = input.to {
        input.to = Some(ids.of(to).ok_or(GONE)?);
    }
    Ok(())
}

#[cfg(test)]
#[path = "study_template_tests.rs"]
mod tests;
