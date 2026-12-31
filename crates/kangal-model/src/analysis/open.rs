// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study is computed on, and whether it was given it
//! (docs/design/study-map.md, "Open inputs"). A new study has nothing of the
//! others: the person leads geometry, material and mesh to it. Until then
//! the input is open, and the study cannot be computed.

use super::{Analysis, ItemId, Study};
use serde::{Deserialize, Serialize};

/// An input that a wire from a source leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Shared {
    /// The bodies of the part or product, with what joins them.
    Geometry,
    Material,
    Mesh,
}

impl Shared {
    pub const ALL: [Shared; 3] = [Shared::Geometry, Shared::Material, Shared::Mesh];
}

/// Something that studies can be computed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Base {
    /// What is analysed.
    Geometry,
    /// A material of the analysis' own, or (`None`) those of the parts.
    Material(Option<ItemId>),
    Mesh(ItemId),
}

impl Base {
    pub fn what(self) -> Shared {
        match self {
            Base::Geometry => Shared::Geometry,
            Base::Material(_) => Shared::Material,
            Base::Mesh(_) => Shared::Mesh,
        }
    }
}

const GONE: &str = "err_ana_input_unknown";

impl Study {
    /// Has it this input at all? A combined case, made of other solutions,
    /// has none of them.
    pub fn reads(&self, what: Shared) -> bool {
        match what {
            Shared::Geometry => self.needs_bodies(),
            Shared::Material => self.needs_bodies() && self.kind.reads_material(),
            // Of a flow only the sizes on faces and in regions: it makes its own cells.
            Shared::Mesh => self.kind.is_sized() || self.kind.makes_cells(),
        }
    }

    /// Does it have this input, and nothing leads to it?
    pub fn is_open(&self, what: Shared) -> bool {
        self.open.contains(&what) && self.reads(what)
    }

    /// Its open inputs, in the order of work.
    pub fn open_inputs(&self) -> impl Iterator<Item = Shared> + '_ {
        Shared::ALL.into_iter().filter(|w| self.is_open(*w))
    }

    /// What leads to its input `what`; none when it is open.
    pub fn base(&self, what: Shared) -> Option<Base> {
        let own = match what {
            Shared::Geometry => Base::Geometry,
            Shared::Material => Base::Material(self.material),
            Shared::Mesh => Base::Mesh(self.mesh),
        };
        (self.reads(what) && !self.is_open(what)).then_some(own)
    }

    /// Nothing leads to any of its inputs.
    #[doc(hidden)]
    pub fn open_all(&mut self) {
        let all = Shared::ALL.into_iter();
        self.open = all.filter(|w| self.reads(*w)).collect();
    }

    pub(super) fn close(&mut self, what: Shared) {
        self.open.retain(|w| *w != what);
    }

    /// Can it still go on another mesh, because no wire says which?
    pub(super) fn mesh_is_free(&self) -> bool {
        let bound = |i| self.feed_of(i).is_some_and(|f| f.same_mesh);
        let has_none = self.is_open(Shared::Mesh) || !self.reads(Shared::Mesh);
        has_none && !self.inputs.iter().any(bound)
    }
}

impl Analysis {
    /// What studies can be computed on: the geometry, the materials of its
    /// parts and of the analysis' own, the meshes. One whose last wire was
    /// cut stays, to be led to a study again. What only a body has is left
    /// out: it comes with the geometry.
    pub fn bases(&self) -> Vec<Base> {
        let of_study = |what: Base| {
            let uses = |s: &Study| what == Base::Mesh(s.mesh) || what == Base::Material(s.material);
            self.studies.iter().any(uses)
        };
        let of_body =
            |id: ItemId| (self.bodies.iter()).any(|b| b.mesh == Some(id) || b.material == Some(id));
        let is_led =
            |what: &Base, id: ItemId| of_study(*what) || self.is_on_card(*what) || !of_body(id);
        let own = self
            .materials
            .iter()
            .map(|m| (Base::Material(Some(m.id)), m.id));
        let meshes = self.meshes.iter().map(|m| (Base::Mesh(m.id), m.id));
        let led = own.chain(meshes).filter(|(what, id)| is_led(what, *id));
        [Base::Geometry, Base::Material(None)]
            .into_iter()
            .chain(led.map(|(what, _)| what))
            .collect()
    }

    /// Study `to` is computed on `base` from now on.
    pub fn connect(&mut self, base: Base, to: ItemId) -> Result<(), &'static str> {
        if !self.bases().contains(&base) {
            return Err(GONE);
        }
        let mut next = self.clone();
        if !next.study(to).ok_or(GONE)?.reads(base.what()) {
            return Err("err_ana_connect_unread");
        }
        if let Base::Material(id) = base {
            next.lead_material(to, id);
        }
        let study = next.study_mut(to).ok_or(GONE)?;
        if let Base::Mesh(id) = base {
            study.mesh = id;
        }
        study.close(base.what());
        next.forget_lead(base.what(), to);
        next.carry_mesh(to);
        next.links_hold().map_err(|_| "err_ana_join_mesh")?;
        next.drop_unused();
        *self = next;
        Ok(())
    }

    /// Nothing leads to input `what` of study `id` any more. What led to it
    /// stays, for another wire.
    pub fn disconnect(&mut self, what: Shared, id: ItemId) -> Result<(), &'static str> {
        let study = self.study_mut(id).ok_or(GONE)?;
        if study.reads(what) && !study.is_open(what) {
            study.open.push(what);
            study.open.sort_unstable();
        }
        self.forget_lead(what, id);
        Ok(())
    }

    /// Leads to each open input of study `id` what there is only one of;
    /// where there are several, the person has to say which.
    pub fn connect_all(&mut self, id: ItemId) -> Result<(), &'static str> {
        let open: Vec<Shared> = self.study(id).ok_or(GONE)?.open_inputs().collect();
        for what in open {
            let mut fitting = self.bases().into_iter().filter(|b| b.what() == what);
            let (one, more) = (fitting.next(), fitting.next().is_some());
            if let Some(base) = one.filter(|_| !more) {
                self.connect(base, id)?;
            }
        }
        Ok(())
    }

    /// Study `id` gets a copy of its own of the mesh or material it has, or
    /// had before its wire was cut.
    pub fn own(&mut self, what: Shared, id: ItemId) -> Result<(), &'static str> {
        self.unshare(what, id)?;
        if let Some(study) = self.study_mut(id) {
            study.close(what);
        }
        self.forget_lead(what, id);
        self.drop_unused();
        Ok(())
    }

    /// The studies that study `id` gives results from node to node, or takes
    /// such from, go on its mesh too as long as no wire says theirs.
    pub(super) fn carry_mesh(&mut self, id: ItemId) {
        let mut next = vec![id];
        while let Some(study) = next.pop().and_then(|id| self.study(id)) {
            let (id, mesh) = (study.id, study.mesh);
            let bound = |s: &Study, to: ItemId| {
                let same = |i: &&super::Input| s.feed_of(i).is_some_and(|f| f.same_mesh);
                s.inputs.iter().filter(same).any(|i| i.from == to)
            };
            let others = self.studies.iter().filter(|s| s.mesh != mesh);
            let free = |s: &&Study| s.is_open(Shared::Mesh) || !s.reads(Shared::Mesh);
            let joined = |s: &&Study| bound(s, id) || bound(study, s.id);
            let follow: Vec<ItemId> = others.filter(free).filter(joined).map(|s| s.id).collect();
            for id in follow {
                if let Some(s) = self.study_mut(id) {
                    s.mesh = mesh;
                }
                next.push(id);
            }
        }
    }

    /// The mesh a command changes for study `id`. One without a mesh is
    /// given its own, or the one there is when no other study has it.
    pub fn mesh_to_edit(&mut self, id: ItemId) -> Result<ItemId, &'static str> {
        let study = self.study(id).ok_or(GONE)?;
        let mesh = study.mesh;
        if study.is_open(Shared::Mesh) {
            let has = |s: &Study| s.base(Shared::Mesh) == Some(Base::Mesh(mesh));
            match self.studies.iter().any(has) {
                true => self.own(Shared::Mesh, id)?,
                false => self.connect(Base::Mesh(mesh), id)?,
            }
        }
        Ok(self.study(id).map_or(mesh, |s| s.mesh))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Input, StudyKind, LOADED, TEMPERATURE};
    use super::*;

    /// An analysis with its static case and a heat case, all open.
    fn two() -> (Analysis, ItemId, ItemId) {
        let mut a = Analysis::new();
        let one = a.new_study(StudyKind::Static, None).unwrap();
        let two = a.new_study(StudyKind::HeatSteady, None).unwrap();
        (a, one, two)
    }

    #[test]
    fn a_new_study_is_led_nothing_to() {
        let (a, one, two) = two();
        for id in [one, two] {
            let study = a.study(id).unwrap();
            assert_eq!(study.open_inputs().collect::<Vec<_>>(), Shared::ALL);
            assert!(study.inputs.is_empty());
            assert_eq!(study.base(Shared::Geometry), None);
        }
    }

    #[test]
    fn a_wire_is_led_and_cut_and_nothing_takes_its_place() {
        let (mut a, one, two) = two();
        let mesh = Base::Mesh(a.meshes[0].id);
        a.connect(mesh, one).unwrap();
        a.connect(mesh, two).unwrap();
        assert_eq!(a.study(two).unwrap().base(Shared::Mesh), Some(mesh));
        a.disconnect(Shared::Mesh, two).unwrap();
        assert!(a.study(two).unwrap().is_open(Shared::Mesh));
        assert!(!a.study(one).unwrap().is_open(Shared::Mesh));
        // What it had is still there for a new wire.
        a.disconnect(Shared::Mesh, one).unwrap();
        assert!(a.bases().contains(&mesh));
        assert_eq!(a.connect(Base::Mesh(999), one), Err(GONE));
    }

    #[test]
    fn a_mesh_is_not_changed_behind_the_back_of_another_study() {
        let (mut a, one, two) = two();
        let first = a.mesh_to_edit(one).unwrap();
        assert_eq!(first, a.meshes[0].id, "nobody had it");
        assert_ne!(a.mesh_to_edit(two).unwrap(), first);
        assert_eq!(a.mesh_to_edit(one).unwrap(), first);
        assert_eq!(a.study(two).unwrap().open_inputs().count(), 2);
    }

    #[test]
    fn what_is_there_once_is_led_at_one_stroke() {
        let (mut a, one, two) = two();
        a.connect_all(one).unwrap();
        assert_eq!(a.study(one).unwrap().open_inputs().count(), 0);
        a.own(Shared::Mesh, one).unwrap();
        a.connect_all(two).unwrap();
        // Two meshes: which one is asked.
        let left: Vec<_> = a.study(two).unwrap().open_inputs().collect();
        assert_eq!(left, [Shared::Mesh]);
    }

    /// An analysis with a static case and the modes of the part under its
    /// loads, all open. These need the mesh of the static case.
    fn loaded() -> (Analysis, ItemId, ItemId) {
        let mut a = Analysis::new();
        let giver = a.new_study(StudyKind::Static, None).unwrap();
        let modes = StudyKind::Frequency { modes: 5 };
        let taker = a.new_study(modes, None).unwrap();
        (a, giver, taker)
    }

    /// Loads go from node to node: an open mesh becomes that of the giver,
    /// but it is still to be led.
    #[test]
    fn a_result_says_which_mesh_an_open_input_can_have() {
        let (mut a, giver, taker) = loaded();
        a.connect_all(giver).unwrap();
        a.connect_all(taker).unwrap();
        a.own(Shared::Mesh, taker).unwrap();
        assert_eq!(a.joins(giver, taker).err(), Some("err_ana_join_mesh"));
        a.disconnect(Shared::Mesh, taker).unwrap();
        a.join(giver, taker, LOADED).unwrap();
        let [from, into] = [giver, taker].map(|id| a.study(id).unwrap());
        assert_eq!(from.mesh, into.mesh);
        assert!(into.is_open(Shared::Mesh));
        assert_eq!(into.inputs, [Input::new(giver, LOADED)]);
    }

    /// Temperatures are read at places, so each study keeps its mesh.
    #[test]
    fn temperatures_go_to_another_mesh() {
        let (mut a, one, two) = two();
        a.connect_all(one).unwrap();
        a.own(Shared::Mesh, two).unwrap();
        let meshes = |a: &Analysis| [one, two].map(|id| a.study(id).unwrap().mesh);
        let before = meshes(&a);
        a.join(two, one, TEMPERATURE).unwrap();
        assert_ne!(before[0], before[1]);
        assert_eq!(meshes(&a), before);
    }

    /// Which is wired first, the result or the mesh, makes no difference.
    #[test]
    fn the_mesh_can_follow_the_result() {
        let (mut a, giver, taker) = loaded();
        a.own(Shared::Mesh, taker).unwrap();
        let own = a.study(taker).unwrap().base(Shared::Mesh).unwrap();
        a.disconnect(Shared::Mesh, taker).unwrap();
        a.place_source(&[own], [0.0, 0.0]).unwrap();
        a.connect(Base::Mesh(a.meshes[0].id), taker).unwrap();
        a.disconnect(Shared::Mesh, taker).unwrap();
        a.join(giver, taker, LOADED).unwrap();
        a.connect(own, giver).unwrap();
        assert!(a.study(taker).unwrap().is_open(Shared::Mesh));
        a.connect(own, taker).unwrap();
        assert_eq!(a.links_hold(), Ok(()));
    }

    #[test]
    fn a_material_given_to_an_open_study_is_its_own() {
        let (mut a, one, two) = two();
        a.connect_all(one).unwrap();
        let blank = crate::material::Material::BLANK;
        a.set_material(one, Some(blank.clone()));
        let of_one = a.study(one).unwrap().base(Shared::Material).unwrap();
        a.connect(of_one, two).unwrap();
        a.disconnect(Shared::Material, two).unwrap();
        a.set_material(two, Some(blank));
        let of_two = a.study(two).unwrap().base(Shared::Material);
        assert!(of_two.is_some() && of_two != Some(of_one));
        let still = a.study(one).unwrap().base(Shared::Material);
        assert_eq!(still, Some(of_one));
    }
}
