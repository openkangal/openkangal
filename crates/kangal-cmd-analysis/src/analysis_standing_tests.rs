// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of what a part as it stands says to the engine.

use super::*;
use crate::analysis::Analysis;

fn item(what: Load) -> Item<Load> {
    Item {
        id: 7,
        name: "Load.1".into(),
        supports: Vec::new(),
        groups: Vec::new(),
        what,
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    }
}

fn with(form: &'static LoadForm, values: &[(&str, f64)]) -> Load {
    let mut f = Filled::usual(form);
    for (id, v) in values {
        f.settings = f.settings.with(id, *v).unwrap();
    }
    Load::Form(f)
}

#[test]
fn a_carried_mass_keeps_its_place_only_when_it_has_one() {
    let faces = vec![BodyFace { body: 0, face: 3 }];
    let typed = [("mass", 2.5), ("x", 10.0), ("inertia_z", 40.0)];
    let of = |values: &[(&str, f64)]| mass_of(&item(with(&CARRIED_MASS, values)), faces.clone());
    let at_middle = of(&typed).unwrap();
    assert_eq!(at_middle.mass, 2.5);
    let inertia = DVec3::Z * 40.0;
    assert_eq!(at_middle.place, MassPlace::Point { at: None, inertia });
    let placed = of(&[&typed[..], &[("own_place", 1.0)]].concat()).unwrap();
    let at = Some(DVec3::X * 10.0);
    assert_eq!(placed.place, MassPlace::Point { at, inertia });
    assert_eq!(of(&[("as", 1.0)]).unwrap().place, MassPlace::Spread);
    assert!(mass_of(&item(Load::Pressure(1.0)), faces).is_none());
}

#[test]
fn a_free_part_says_how_it_is_kept() {
    let mut study = Analysis::with_static_case().studies.remove(0);
    assert_eq!(floating(&study), Floating::Refused);
    study.loads.push(item(with(&FREE_PART, &[])));
    assert_eq!(floating(&study), Floating::Inertia);
    assert!(needs_structure(&study) && refuse_standing(&study).is_err());
    study.loads[0].what = with(&FREE_PART, &[("by", 1.0)]);
    assert_eq!(floating(&study), Floating::WeakSprings);
}

#[test]
fn a_moment_on_an_edge_is_in_the_units_of_the_engine() {
    let edge = vec![(0, Narrow::Edge(4))];
    let what = Load::Remote {
        force: [1.0, 2.0, 3.0],
        moment: [0.0, 5.0, 0.0],
        at: Some([7.0, 0.0, 0.0]),
        axes: crate::analysis::PointAxes::Part,
        follows: false,
    };
    let load = on_edges(&item(what), edge.clone(), false).unwrap().unwrap();
    assert_eq!(load.moment, DVec3::Y * 5000.0);
    assert_eq!(load.at, Some(DVec3::X * 7.0));
    // Faces and edges together share no force.
    let mixed = on_edges(&item(what), edge.clone(), true).unwrap_err();
    assert!(mixed.to_string().contains("Load.1"), "{mixed}");
    // A pressure needs an area.
    let pressure = on_edges(&item(Load::Pressure(1.0)), edge, false).unwrap();
    assert!(pressure.is_none());
}

#[test]
fn a_closed_room_has_only_what_its_filling_reads() {
    let faces = [BodyFace { body: 0, face: 3 }];
    let of = |values: &[(&str, f64)]| closed_room(&item(with(&CLOSED_ROOM, values)), &faces);
    let air = of(&[("pressure", 0.5), ("hole", 2.0)]).unwrap();
    assert_eq!(air.filling, Filling::Gas { ratio: 1.4 });
    assert_eq!((air.over, air.outside), (0.5, 0.101325));
    assert!(air.in_place && !air.cut);
    let hole = air.hole.unwrap();
    assert_eq!((hole.area, hole.share, hole.warmth), (2.0, 0.6, 293.15));
    // What was typed for the gas is not read for a liquid.
    let water = of(&[("hole", 2.0), ("fill", 1.0), ("full", 1.0)]).unwrap();
    assert_eq!(water.filling, Filling::Liquid { bulk: 2200.0 });
    assert!(water.hole.is_none() && !water.in_place);
    let oil = of(&[("fill", 2.0), ("heat", 1.0), ("liquid", 75.0)]).unwrap();
    let both = Filling::Both {
        ratio: 1.0,
        bulk: 2200.0,
        liquid: 0.75,
    };
    assert_eq!(oil.filling, both);
    assert!(closed_room(&item(Load::Pressure(1.0)), &faces).is_none());
}
