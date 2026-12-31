// SPDX-License-Identifier: AGPL-3.0-or-later
//! The source cards of the study map (docs/design/study-map.md, "Source
//! cards"): what studies are computed on, put on the map by the person, as
//! often as wanted. They say where a wire is drawn from, never what a study
//! uses: that is in the study.

use super::{Analysis, Base, ItemId, Shared, Study};
use serde::{Deserialize, Serialize};

/// A card with things that studies are computed on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceCard {
    pub id: ItemId,
    /// Where it stands on the study map; absent, or off the map in a file:
    /// left of all others.
    #[serde(
        default,
        deserialize_with = "kangal_artisan::place::read_place",
        skip_serializing_if = "Option::is_none"
    )]
    pub place: Option<[f64; 2]>,
    pub rows: Vec<SourceRow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceRow {
    pub what: Base,
    /// The studies led from here, where several cards have the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<ItemId>,
}

const GONE: &str = "err_ana_input_unknown";

impl Analysis {
    pub(super) fn is_on_card(&self, what: Base) -> bool {
        (self.sources.iter()).any(|c| c.rows.iter().any(|r| r.what == what))
    }

    /// Puts a card with `rows` on the map. Its id.
    pub fn place_source(&mut self, rows: &[Base], place: [f64; 2]) -> Result<ItemId, &'static str> {
        let known = self.bases();
        if rows.is_empty() || rows.iter().any(|r| !known.contains(r)) {
            return Err(GONE);
        }
        let id = self.new_id();
        let row = |what: &Base| SourceRow {
            what: *what,
            to: Vec::new(),
        };
        self.sources.push(SourceCard {
            id,
            place: Some(place),
            rows: rows.iter().map(row).collect(),
        });
        Ok(id)
    }

    /// Takes card `id` off the map with the wires that leave it.
    pub fn remove_source(&mut self, id: ItemId) -> Result<(), &'static str> {
        let led = |s: &Study| {
            let mine = |w: &Shared| self.led_from(s, *w).is_some_and(|(c, _)| c == Some(id));
            let mine = Shared::ALL.into_iter().filter(mine);
            mine.map(|w| (w, s.id)).collect::<Vec<_>>()
        };
        let cut: Vec<(Shared, ItemId)> = self.studies.iter().flat_map(led).collect();
        for (what, study) in cut {
            self.disconnect(what, study)?;
        }
        self.sources.retain(|c| c.id != id);
        self.drop_unused();
        Ok(())
    }

    /// The card the wire to input `what` of `study` leaves, and what it
    /// carries. No card: none on the map has it. `None`: the input is open.
    pub fn led_from(&self, study: &Study, what: Shared) -> Option<(Option<ItemId>, Base)> {
        let base = study.base(what)?;
        let mut rows = (self.sources.iter())
            .flat_map(|c| c.rows.iter().map(|r| (c.id, r)))
            .filter(|(_, r)| r.what == base);
        let first = rows.clone().next();
        let chosen = rows.find(|(_, r)| r.to.contains(&study.id));
        Some((chosen.or(first).map(|(card, _)| card), base))
    }

    /// The wire to study `to` that carries `base` leaves card `card`.
    pub fn lead_from(&mut self, card: ItemId, base: Base, to: ItemId) {
        self.forget_lead(base.what(), to);
        let mut rows = (self.sources.iter_mut())
            .filter(|c| c.id == card)
            .flat_map(|c| &mut c.rows);
        if let Some(row) = rows.find(|r| r.what == base) {
            row.to.push(to);
        }
    }

    pub(super) fn forget_lead(&mut self, what: Shared, study: ItemId) {
        let rows = self.sources.iter_mut().flat_map(|c| &mut c.rows);
        for row in rows.filter(|r| r.what.what() == what) {
            row.to.retain(|s| *s != study);
        }
    }

    /// Material `old` became `new` for all that had it: the cards follow.
    pub(super) fn rename_material(&mut self, old: Option<ItemId>, new: Option<ItemId>) {
        for row in self.sources.iter_mut().flat_map(|c| &mut c.rows) {
            if row.what == Base::Material(old) {
                row.what = Base::Material(new);
            }
        }
    }

    pub(super) fn drop_lost_leads(&mut self) {
        let Analysis {
            sources, studies, ..
        } = self;
        for row in sources.iter_mut().flat_map(|c| &mut c.rows) {
            row.to.retain(|id| studies.iter().any(|s| s.id == *id));
        }
    }

    /// Does every card show what there is?
    pub(super) fn sources_hold(&self) -> bool {
        let there = |b: Base| match b {
            Base::Geometry | Base::Material(None) => true,
            Base::Material(Some(id)) => self.materials.iter().any(|m| m.id == id),
            Base::Mesh(id) => self.meshes.iter().any(|m| m.id == id),
        };
        let known = |id: &ItemId| self.study(*id).is_some();
        let holds = |r: &SourceRow| there(r.what) && r.to.iter().all(known);
        self.sources.iter().all(|c| c.rows.iter().all(holds))
    }
}

#[cfg(test)]
mod tests {
    use super::super::StudyKind;
    use super::*;

    #[test]
    fn a_wire_leaves_the_card_it_was_drawn_from() {
        let mut a = Analysis::new();
        let study = a.new_study(StudyKind::Static, None).unwrap();
        let from = |a: &Analysis| a.led_from(a.study(study).unwrap(), Shared::Geometry);
        assert_eq!(from(&a), None);
        a.connect(Base::Geometry, study).unwrap();
        assert_eq!(from(&a), Some((None, Base::Geometry)), "on no card");
        let all = a.bases();
        let one = a.place_source(&all, [0.0, 0.0]).unwrap();
        let two = a.place_source(&[Base::Geometry], [0.0, 300.0]).unwrap();
        assert_eq!(from(&a), Some((Some(one), Base::Geometry)));
        a.lead_from(two, Base::Geometry, study);
        assert_eq!(from(&a), Some((Some(two), Base::Geometry)));
        // The card goes with its wires; the other one stays.
        a.remove_source(two).unwrap();
        assert!(a.study(study).unwrap().is_open(Shared::Geometry));
        assert_eq!(a.sources.len(), 1);
        assert_eq!(a.check(), Ok(()));
    }

    /// The file opens, and what stood nowhere is laid out by its links.
    #[test]
    fn a_place_off_the_map_in_a_file_counts_as_none() {
        let mut a = Analysis::new();
        let study = a.new_study(StudyKind::Static, None).unwrap();
        a.study_mut(study).unwrap().place = Some([4.0, -2.5]);
        a.place_source(&[Base::Geometry], [7.0, 8.0]).unwrap();
        let text = serde_json::to_value(&a).unwrap();
        let same: Analysis = serde_json::from_value(text.clone()).unwrap();
        assert_eq!(same, a, "a place on the map stays");
        for far in ["[1e300, 0]", "[0, -1000001]", "[null, 3]", "null"] {
            let far: serde_json::Value = serde_json::from_str(far).unwrap();
            let mut text = text.clone();
            text["studies"][0]["place"] = far.clone();
            text["sources"][0]["place"] = far.clone();
            let read: Analysis = serde_json::from_value(text).unwrap();
            let places = (read.studies[0].place, read.sources[0].place);
            assert_eq!(places, (None, None), "{far}");
            assert_eq!(read.sources[0].rows, a.sources[0].rows);
            assert_eq!(read.check(), Ok(()));
        }
    }

    #[test]
    fn a_card_keeps_its_mesh_when_the_studies_go() {
        let mut a = Analysis::new();
        let study = a.new_study(StudyKind::Static, None).unwrap();
        a.connect_all(study).unwrap();
        a.own(Shared::Mesh, study).unwrap();
        let mesh = a.study(study).unwrap().mesh;
        a.place_source(&[Base::Mesh(mesh)], [0.0, 0.0]).unwrap();
        assert!(a.remove(&[study]));
        assert!(a.studies.is_empty());
        assert!(a.meshes.iter().any(|m| m.id == mesh));
        assert_eq!(a.check(), Ok(()));
        assert_eq!(a.place_source(&[Base::Mesh(999)], [0.0; 2]), Err(GONE));
    }
}
