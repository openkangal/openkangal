// SPDX-License-Identifier: AGPL-3.0-or-later
//! Changes to a document (docs/design/study-frame.md, "Changes"): adding,
//! linking, duplicating and deleting items. A change that would leave
//! something [`crate::check`] refuses is taken back as a whole.

use crate::check::{check, Problem};
use crate::feeds::Feed;
use crate::graph::Use;
use crate::items::{
    Analysis, Condition, Geometry, ItemId, ItemKind, MaterialSet, Mesh, Settings, Solution, Study,
    Support,
};
use crate::kind::Kinds;

/// The shared items of a study.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uses {
    pub geometry: Option<ItemId>,
    pub material: Option<ItemId>,
    pub mesh: Option<ItemId>,
}

impl Uses {
    /// What `study` uses, for another one beside it.
    pub fn of(study: &Study) -> Uses {
        Uses {
            geometry: study.geometry,
            material: study.material,
            mesh: study.mesh,
        }
    }
}

/// What the duplicate of a study does with the mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeshCopy {
    #[default]
    Shared,
    Copied,
}

/// Items that are not deleted without a yes: who takes them.
#[derive(Clone, Debug, PartialEq)]
pub struct InUse(pub Vec<(ItemId, Use)>);

/// `Static` of `Static.12`; a name without a number is its own base.
fn base_of(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => name,
    }
}

fn no_such(by: ItemId, missing: ItemId) -> Problem {
    Problem::NoSuchItem { by, missing }
}

impl Analysis {
    /// Runs `change`. When it fails, or what it leaves does not hold
    /// together, the document is as before.
    pub fn edit<T>(
        &mut self,
        kinds: &Kinds,
        change: impl FnOnce(&mut Analysis) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let before = self.clone();
        let done = change(self).and_then(|v| check(self, kinds).map(|()| v));
        if done.is_err() {
            *self = before;
        }
        done
    }

    pub fn add_geometry(&mut self, name: &str) -> ItemId {
        let id = self.take_id();
        self.geometries.push(Geometry {
            id,
            name: name.to_owned(),
            source: None,
            settings: Settings::new(),
        });
        id
    }

    /// A material set of `geometry`, as in the part.
    pub fn add_material(&mut self, geometry: ItemId) -> ItemId {
        let id = self.take_id();
        let name = self.next_name("Material");
        self.materials.push(MaterialSet {
            id,
            name,
            geometry: Some(geometry),
            own: None,
        });
        id
    }

    pub fn add_mesh(&mut self, geometry: ItemId) -> ItemId {
        let id = self.take_id();
        let name = self.next_name("Mesh");
        self.meshes.push(Mesh {
            id,
            name,
            geometry: Some(geometry),
            settings: Settings::new(),
            local: Vec::new(),
            done: None,
        });
        id
    }

    /// An empty study of the kind with key `kind`.
    pub fn add_study(&mut self, kinds: &Kinds, kind: &str, uses: Uses) -> Result<ItemId, Problem> {
        self.edit(kinds, |doc| {
            let id = doc.take_id();
            let base = kinds.get(kind).map_or(kind, |k| k.base_name());
            let name = doc.next_name(base);
            let solution = Solution {
                id: doc.take_id(),
                done: None,
            };
            doc.studies.push(Study {
                id,
                name,
                kind: kind.to_owned(),
                geometry: uses.geometry,
                material: uses.material,
                mesh: uses.mesh,
                options: Settings::new(),
                conditions: Vec::new(),
                feeds: Vec::new(),
                solution,
                views: Vec::new(),
            });
            Ok(id)
        })
    }

    /// A condition of `study`, named `<base>.<n>`.
    pub fn add_condition(
        &mut self,
        kinds: &Kinds,
        study: ItemId,
        kind: &str,
        base: &str,
        supports: Vec<Support>,
        values: Settings,
    ) -> Result<ItemId, Problem> {
        self.edit(kinds, |doc| {
            let id = doc.take_id();
            let name = doc.next_name(base);
            let s = doc.study_mut(study).ok_or(no_such(id, study))?;
            s.conditions.push(Condition {
                id,
                name,
                kind: kind.to_owned(),
                supports,
                values,
                active: true,
            });
            Ok(id)
        })
    }

    /// Gives `study` the solution `feed` as an input.
    pub fn link(&mut self, kinds: &Kinds, study: ItemId, feed: Feed) -> Result<(), Problem> {
        self.edit(kinds, |doc| {
            let s = doc.study_mut(study).ok_or(no_such(study, study))?;
            s.feeds.push(feed);
            Ok(())
        })
    }

    /// Gives all of `studies` the same shared items. Studies that feed each
    /// other change their mesh together ([`Analysis::joined_by_feeds`]).
    pub fn set_uses(
        &mut self,
        kinds: &Kinds,
        studies: &[ItemId],
        uses: Uses,
    ) -> Result<(), Problem> {
        self.edit(kinds, |doc| {
            for &id in studies {
                let s = doc.study_mut(id).ok_or(no_such(id, id))?;
                s.geometry = uses.geometry;
                s.material = uses.material;
                s.mesh = uses.mesh;
            }
            Ok(())
        })
    }

    /// A copy of a shared item or of a study's setup, without what was
    /// computed. The copy of a study takes the inputs of the original but
    /// feeds nobody. `mesh` counts for a study only.
    pub fn duplicate(
        &mut self,
        kinds: &Kinds,
        id: ItemId,
        mesh: MeshCopy,
    ) -> Result<ItemId, Problem> {
        self.edit(kinds, |doc| match doc.item(id) {
            Some((ItemKind::Geometry, _)) => {
                let mut g = doc.geometry(id).ok_or(no_such(id, id))?.clone();
                (g.id, g.name) = doc.renewed(&g.name);
                let new = g.id;
                doc.geometries.push(g);
                Ok(new)
            }
            Some((ItemKind::Material, _)) => {
                let mut m = doc.material(id).ok_or(no_such(id, id))?.clone();
                (m.id, m.name) = doc.renewed(&m.name);
                let new = m.id;
                doc.materials.push(m);
                Ok(new)
            }
            Some((ItemKind::Mesh, _)) => doc.duplicate_mesh(id),
            Some((ItemKind::Study, _)) => {
                let mut s = doc.study(id).ok_or(no_such(id, id))?.clone();
                (s.id, s.name) = doc.renewed(&s.name);
                s.solution = Solution {
                    id: doc.take_id(),
                    done: None,
                };
                s.views.clear();
                for c in &mut s.conditions {
                    (c.id, c.name) = doc.renewed(&c.name);
                }
                if let (MeshCopy::Copied, Some(m)) = (mesh, s.mesh) {
                    s.mesh = Some(doc.duplicate_mesh(m)?);
                }
                let new = s.id;
                doc.studies.push(s);
                Ok(new)
            }
            _ => Err(no_such(id, id)),
        })
    }

    fn duplicate_mesh(&mut self, id: ItemId) -> Result<ItemId, Problem> {
        let mut m = self.mesh(id).ok_or(no_such(id, id))?.clone();
        (m.id, m.name) = self.renewed(&m.name);
        m.done = None;
        for c in &mut m.local {
            (c.id, c.name) = self.renewed(&c.name);
        }
        let new = m.id;
        self.meshes.push(m);
        Ok(new)
    }

    /// The id and name of a copy of something named `name`.
    fn renewed(&mut self, name: &str) -> (ItemId, String) {
        (self.take_id(), self.next_name(base_of(name)))
    }

    /// Takes out `ids` and returns how many went; ids that are not there
    /// are passed over. Unless `confirmed`, nothing is done when something
    /// that stays takes one of them. What took them keeps an empty place
    /// and is incomplete; it is not computed as if nothing had been there.
    /// Deleting a solution clears what was computed.
    pub fn delete(&mut self, ids: &[ItemId], confirmed: bool) -> Result<usize, InUse> {
        if !confirmed {
            let used: Vec<(ItemId, Use)> = (ids.iter())
                .flat_map(|&id| self.users_of(id).into_iter().map(move |u| (id, u)))
                .filter(|(_, u)| !ids.contains(&u.by))
                .collect();
            if !used.is_empty() {
                return Err(InUse(used));
            }
        }
        let gone = |id: &ItemId| ids.contains(id);
        let count = self.ids().iter().filter(|i| gone(&i.0)).count();
        self.geometries.retain(|i| !gone(&i.id));
        self.materials.retain(|i| !gone(&i.id));
        self.meshes.retain(|i| !gone(&i.id));
        self.studies.retain(|i| !gone(&i.id));
        self.layout.retain(|p| !gone(&p.item));
        let clear = |link: &mut Option<ItemId>| {
            if link.as_ref().is_some_and(gone) {
                *link = None;
            }
        };
        for m in &mut self.materials {
            clear(&mut m.geometry);
        }
        for m in &mut self.meshes {
            clear(&mut m.geometry);
            m.local.retain(|c| !gone(&c.id));
        }
        for s in &mut self.studies {
            clear(&mut s.geometry);
            clear(&mut s.material);
            clear(&mut s.mesh);
            s.feeds.iter_mut().for_each(|f| clear(&mut f.from));
            s.conditions.retain(|c| !gone(&c.id));
            s.views.retain(|v| !gone(&v.id));
            if gone(&s.solution.id) {
                s.solution.done = None;
            }
        }
        Ok(count)
    }
}
