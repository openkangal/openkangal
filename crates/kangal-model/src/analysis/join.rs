// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joining studies and taking them apart, as the study map does it
//! (docs/design/study-map.md, "Editing"). Every refusal is the text key of
//! its reason.

use super::graph::{check_inputs, Feed};
use super::slice::slices_fit;
use super::{
    Analysis, Back, Base, Input, Item, ItemId, OwnMaterial, Shared, Study, StudyKind, COURSE,
};

type Joined = Result<(), &'static str>;

/// Two studies that are both there and not the same.
const SAME: &str = "err_ana_join_self";
const GONE: &str = "err_ana_input_unknown";

impl Analysis {
    /// The results of study `from` that study `to` can take now; else why
    /// none.
    pub fn joins(&self, from: ItemId, to: ItemId) -> Result<Vec<&'static Feed>, &'static str> {
        if from == to {
            return Err(SAME);
        }
        let (Some(giver), Some(taker)) = (self.study(from), self.study(to)) else {
            return Err(GONE);
        };
        if self.depends(giver, to) {
            // It can only come back, for the two to agree.
            let mut back = self.leads_back(from, to);
            if back.is_empty() {
                return Err("err_ana_join_circle");
            }
            back.retain(|f| {
                let mut own = taker.back.iter();
                !own.any(|b| b.from == from && b.what == f.what)
            });
            return match back.is_empty() {
                true => Err("err_ana_join_there"),
                false => Ok(back),
            };
        }
        let feeds = taker.kind.about().feeds;
        let mut given: Vec<&'static Feed> = feeds.iter().filter(|f| (f.from)(giver)).collect();
        // Which line goes to which load is chosen in the dialog of the load.
        let courses = given.iter().any(|f| f.what == COURSE);
        given.retain(|f| f.what != COURSE);
        if courses && given.is_empty() {
            return Err("err_ana_join_course");
        }
        if given.is_empty() {
            return Err(match giver.refine {
                Some(_) => "err_ana_join_refined",
                None => "err_ana_join_nothing",
            });
        }
        // One that nothing says the mesh of goes on that of the giver.
        let mesh = match taker.mesh_is_free() {
            true => giver.mesh,
            false => taker.mesh,
        };
        let fitting: Vec<&'static Feed> = (given.into_iter())
            .filter(|f| f.fits(giver, mesh))
            .collect();
        if fitting.is_empty() {
            return Err("err_ana_join_mesh");
        }
        let fitting: Vec<&'static Feed> = (fitting.into_iter())
            .filter(|f| slices_fit(f, giver, taker))
            .collect();
        if fitting.is_empty() {
            return Err("err_ana_slice_input");
        }
        let has = |f: &&'static Feed| taker.inputs.iter().any(|i| i.is_like(from, f.what));
        let open = |f: &&'static Feed| match f.is_placed() {
            true => !taker.open_takers(f.what).is_empty(),
            false => !has(f),
        };
        if !fitting.iter().any(|f| open(f) || has(f)) {
            return Err("err_ana_join_no_place");
        }
        let free: Vec<&'static Feed> = fitting.into_iter().filter(open).collect();
        match free.is_empty() {
            true => Err("err_ana_join_there"),
            false => Ok(free),
        }
    }

    /// Result `what` of study `from` goes into study `to` from now on. One
    /// that takes a single result of this sort lets go of the one it had.
    pub fn join(&mut self, from: ItemId, to: ItemId, what: &str) -> Joined {
        let feeds = self.joins(from, to)?;
        let feed = feeds.into_iter().find(|f| f.what == what);
        let feed = feed.ok_or("err_ana_join_nothing")?;
        let giver = self.study(from).ok_or(GONE)?;
        if self.depends(giver, to) {
            return self.answer(to, Back::new(from, what));
        }
        let mesh = giver.mesh;
        let study = self.study_mut(to).ok_or(GONE)?;
        if feed.is_placed() {
            // To each that has no other.
            for id in study.open_takers(what) {
                study.give(id, Some((from, what, 1.0)));
            }
            return Ok(());
        }
        if feed.same_mesh && study.mesh_is_free() {
            study.mesh = mesh;
        }
        if !feed.adds_up {
            study.inputs.retain(|i| i.what != what);
        }
        study.inputs.push(feed.input(from));
        self.carry_mesh(to);
        self.drop_unused();
        Ok(())
    }

    /// What goes into study `id` is `inputs` from now on.
    pub fn set_inputs(&mut self, id: ItemId, inputs: Vec<Input>) -> Joined {
        let mut next = self.clone();
        let study = next.study_mut(id).ok_or(GONE)?;
        study.inputs.clear();
        let bound = |i: &&Input| study.feed_of(i).is_some_and(|f| f.same_mesh);
        let giver = inputs.iter().find(bound).map(|i| i.from);
        let giver = giver.filter(|_| study.mesh_is_free());
        let mesh = giver.and_then(|from| self.study(from)).map(|s| s.mesh);
        study.mesh = mesh.unwrap_or(study.mesh);
        study.inputs = inputs;
        next.carry_mesh(id);
        check_inputs(&next.studies).map_err(|e| e.0)?;
        next.drop_unused();
        *self = next;
        Ok(())
    }

    /// Study `to` no longer takes result `what` of study `from`.
    pub fn part(&mut self, from: ItemId, to: ItemId, what: &str) {
        if let Some(study) = self.study_mut(to) {
            study.inputs.retain(|i| !i.is_like(from, what));
            study.back.retain(|b| b.from != from || b.what != what);
        }
        self.drop_lost_back();
    }

    /// Study `to` is computed on what study `from` is, as far as `what` goes.
    pub fn share(&mut self, what: Shared, from: ItemId, to: ItemId) -> Joined {
        if from == to {
            return Err(SAME);
        }
        let base = self.study(from).ok_or(GONE)?.base(what);
        self.connect(base.ok_or("err_ana_join_open")?, to)
    }

    /// Study `id` gets a copy of its own of what it shares with others.
    pub(super) fn unshare(&mut self, what: Shared, id: ItemId) -> Joined {
        let study = self.study(id).ok_or(GONE)?.clone();
        let mut next = self.clone();
        match what {
            // There is one for the whole analysis.
            Shared::Geometry => {}
            Shared::Mesh => {
                let mut mesh = next.mesh_of(&study).clone();
                (mesh.id, mesh.name) = next.name_new("Tetrahedron Mesh");
                for size in &mut mesh.local_sizes {
                    (size.id, size.name) = next.name_new(size.what.base());
                }
                let own = mesh.id;
                next.meshes.push(mesh);
                next.study_mut(id).ok_or(GONE)?.mesh = own;
            }
            Shared::Material => {
                // That of the part is nobody's: it cannot be parted.
                let material = next.material_of(&study).ok_or("err_ana_part_material")?;
                let material = material.clone();
                let own = next.take_id();
                next.materials.push(OwnMaterial { id: own, material });
                next.study_mut(id).ok_or(GONE)?.material = Some(own);
            }
        }
        next.carry_mesh(id);
        next.links_hold().map_err(|_| "err_ana_part_mesh")?;
        *self = next;
        Ok(())
    }

    /// Copies what holds and loads study `from` into `to`, as far as `to`
    /// can have it. The names of those it cannot have.
    pub fn copy_conditions(&mut self, from: ItemId, to: ItemId) -> Vec<String> {
        let (Some(from), Some(into)) = (self.study(from).cloned(), self.study(to).cloned()) else {
            return Vec::new();
        };
        let mut meant = into.clone();
        (meant.restraints, meant.loads) = (from.restraints.clone(), from.loads.clone());
        let left_out = meant.not_taken().map(|i| i.name.to_owned()).collect();
        let held = |s: &Study| s.restraints.clone();
        let mut given = Vec::new();
        let mut steps = from.steps.clone();
        let mut swings = from.swings.clone();
        let mut follow = |old: ItemId, new: ItemId| {
            for cell in steps.iter_mut().flat_map(|s| &mut s.cells) {
                if cell.item == old {
                    cell.item = new;
                }
            }
            for change in steps.iter_mut().flat_map(|s| &mut s.changes) {
                if change.item == old {
                    change.item = new;
                }
            }
            for swing in swings.iter_mut().filter(|w| w.load == old) {
                swing.load = new;
            }
            let own = from.inputs.iter().filter(|i| i.to == Some(old));
            given.extend(own.map(|i| Input {
                to: Some(new),
                ..i.clone()
            }));
        };
        let restraints: Vec<_> = (held(&from).into_iter())
            .filter(|r| into.takes_restraint(&r.what))
            .map(|r| {
                let new = self.copied(r.what.base(), r.clone());
                follow(r.id, new.id);
                new
            })
            .collect();
        let loads: Vec<_> = (from.loads.iter().cloned())
            .filter(|l| into.takes_load(&l.what))
            .map(|l| {
                let new = self.copied(l.what.base(), l.clone());
                follow(l.id, new.id);
                new
            })
            .collect();
        if let Some(to) = self.study_mut(to) {
            (to.restraints, to.loads) = (restraints, loads);
            if to.kind.is_drawn() {
                to.diagram = from.diagram.clone();
            }
            if matches!(to.kind, StudyKind::Nonlinear(_)) {
                to.steps = steps;
            }
            if to.kind.has_phases() {
                swings.retain(|w| to.loads.iter().any(|l| l.id == w.load));
                to.swings = swings;
            }
            to.drop_lost_given();
            given.retain(|i| to.feed_of(i).is_some());
            to.inputs.extend(given);
        }
        left_out
    }

    fn copied<T>(&mut self, base: &str, item: Item<T>) -> Item<T> {
        let (id, name) = self.name_new(base);
        Item { id, name, ..item }
    }

    /// The results of study `from` a new study of `kind` on its mesh can
    /// take.
    pub fn follows(&self, from: ItemId, kind: StudyKind) -> Vec<&'static Feed> {
        let Some(giver) = self.study(from) else {
            return Vec::new();
        };
        let feeds = kind.about().feeds.iter();
        let whole = feeds.filter(|f| !f.is_placed());
        whole.filter(|f| f.fits(giver, giver.mesh)).collect()
    }

    /// A new study of `kind`. One that goes on from study `after` is led to
    /// what that one is computed on and to its result, and is held as it is.
    /// Any other is led nothing to. Its id.
    pub fn new_study(
        &mut self,
        kind: StudyKind,
        after: Option<ItemId>,
    ) -> Result<ItemId, &'static str> {
        let Some(from) = after else {
            // A file names a mesh for every study.
            let mut all = self.bases().into_iter();
            let mesh = all.find_map(|b| match b {
                Base::Mesh(id) => Some(id),
                _ => None,
            });
            let id = self.add_study(kind, mesh.ok_or(GONE)?, None);
            if let Some(study) = self.study_mut(id) {
                study.open_all();
            }
            return Ok(id);
        };
        let first = self.follows(from, kind).into_iter().next();
        let feed = first.ok_or("err_ana_join_nothing")?;
        let base = self.study(from).ok_or(GONE)?;
        let (mesh, material, open) = (base.mesh, base.material, base.open.clone());
        let id = self.add_study(kind, mesh, material);
        for what in open {
            self.disconnect(what, id)?;
        }
        self.copy_held(from, id);
        self.join(from, id, feed.what)?;
        Ok(id)
    }

    /// What holds study `from` holds `to` too; its loads stay.
    fn copy_held(&mut self, from: ItemId, to: ItemId) {
        self.copy_conditions(from, to);
        if let Some(to) = self.study_mut(to) {
            to.loads.clear();
            to.drop_lost_given();
        }
    }
}

impl Input {
    fn is_like(&self, from: ItemId, what: &str) -> bool {
        self.from == from && self.what == what
    }
}
