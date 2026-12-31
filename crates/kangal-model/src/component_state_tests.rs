// SPDX-License-Identifier: AGPL-3.0-or-later
//! What counts of a component, numbers held for good and another holder.

use crate::component_state::{listed, State};
use crate::product::{ComponentId, ConstraintKind, Link, LinkKind, Numbering, Placement, Product};
use glam::DVec3;
use kangal_kernel::transform::Transform;

fn link(name: &str) -> Link {
    Link {
        id: name.to_lowercase(),
        kind: LinkKind::Part,
        name: name.into(),
        part_number: None,
        path: None,
        revision: None,
        extra: Default::default(),
    }
}

fn part(p: &mut Product, below: Option<ComponentId>, name: &str) -> ComponentId {
    p.insert_document(below, link(name), Placement::IDENTITY)
        .unwrap()
}

fn numbers(p: &Product) -> Vec<&str> {
    let all = p.components.iter();
    all.map(|c| c.number.as_deref().unwrap_or("")).collect()
}

/// A gearbox: a case, a bolt and a kit of a seal and two bolts, and a jig.
#[test]
fn a_switch_counts_for_all_that_is_below() {
    let mut p = Product::new();
    let case = part(&mut p, None, "Case");
    let kit = p.insert_component(None, "Kit".into()).unwrap();
    let seal = part(&mut p, Some(kit), "Seal");
    let bolt = part(&mut p, Some(kit), "Bolt");
    let jig = part(&mut p, None, "Jig");
    assert_eq!(p.state_of(seal), State::TOP);
    p.component_mut(jig).unwrap().not_listed = true;
    p.component_mut(jig).unwrap().weightless = true;
    let of = p.state_of(jig);
    assert!(of.on && of.drawn && !of.listed && !of.weighs);
    p.component_mut(kit).unwrap().hidden = true;
    let of = p.state_of(seal);
    assert!(of.on && !of.drawn && of.listed && of.weighs);
    p.component_mut(kit).unwrap().lifted = true;
    let ids = |p: &Product| -> Vec<u64> { listed(&p.components).iter().map(|c| c.id).collect() };
    assert_eq!(ids(&p), [case, seal, bolt]);
    p.component_mut(kit).unwrap().off = true;
    let of = p.state_of(bolt);
    assert!(!of.on && !of.drawn && !of.listed && !of.weighs);
    assert_eq!(ids(&p), [case]);
    p.component_mut(kit).unwrap().off = false;
    assert_eq!(ids(&p), [case, seal, bolt], "as before");
}

#[test]
fn a_constraint_rests_while_a_component_is_off() {
    let mut p = Product::new();
    let a = part(&mut p, None, "Case");
    let fix = p.add_constraint(p.fix_here(a), Vec::new());
    assert!(!p.rests(p.constraint(fix).unwrap()));
    p.component_mut(a).unwrap().off = true;
    assert!(p.rests(p.constraint(fix).unwrap()));
    assert!(matches!(
        p.constraint(fix).unwrap().kind,
        ConstraintKind::Fix { .. }
    ));
}

#[test]
fn a_number_of_a_part_that_is_gone_is_given_to_no_other() {
    let mut p = Product::new();
    let how = Numbering {
        prefix: "P-".into(),
        first: 101,
        ..Numbering::default()
    };
    let case = part(&mut p, None, "Case");
    part(&mut p, None, "Bolt");
    part(&mut p, None, "Bolt");
    p.generate_numbers(None, &how);
    assert_eq!(numbers(&p), ["P-101", "P-102", "P-102"]);
    p.remove(case);
    part(&mut p, None, "Seal");
    p.generate_numbers(None, &how);
    assert_eq!(numbers(&p), ["P-102", "P-102", "P-103"]);
    // The case comes back with its number, before any numbering.
    part(&mut p, None, "Case");
    assert_eq!(numbers(&p), ["P-102", "P-102", "P-103", "P-101"]);
    assert_eq!(p.number_of(None, "seal"), Some("P-103"));

    // By tens, from the start again.
    let tens = Numbering {
        first: 10,
        step: 10,
        keep: false,
        ..Numbering::default()
    };
    p.generate_numbers(None, &tens);
    assert_eq!(numbers(&p), ["10", "10", "20", "30"]);
}

#[test]
fn a_sub_product_has_a_range_of_its_own() {
    let mut p = Product::new();
    part(&mut p, None, "Case");
    let sub = p.insert_component(None, "Gearbox".into()).unwrap();
    let wheel = part(&mut p, Some(sub), "Wheel");
    p.generate_numbers(None, &Numbering::default());
    let own = Numbering {
        first: 200,
        ..Numbering::default()
    };
    p.generate_numbers(Some(sub), &own);
    assert_eq!(numbers(&p), ["1", "2"]);
    assert_eq!(p.component(wheel).unwrap().number.as_deref(), Some("200"));
    let anew = Numbering {
        keep: false,
        first: 5,
        ..Numbering::default()
    };
    p.generate_numbers(None, &anew);
    assert_eq!(numbers(&p), ["5", "6"]);
    assert_eq!(p.number_of(Some(sub), "wheel"), Some("200"));
}

/// A part at (130, 20) goes into a sub-product at (100, 0) turned by 90
/// degrees: it is at (20, -30) there, turned by -90 degrees.
#[test]
fn another_holder_leaves_a_part_where_it_is() {
    let mut p = Product::new();
    let sub = p.insert_component(None, "Gearbox".into()).unwrap();
    let plate = part(&mut p, Some(sub), "Plate");
    let bolt = part(&mut p, None, "Bolt");
    let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, std::f64::consts::FRAC_PI_2).unwrap();
    let at = turn.then(&Transform::translation(DVec3::new(100.0, 0.0, 0.0)));
    p.component_mut(sub).unwrap().placement = Placement::from_transform(&at);
    let place = Placement::translation(DVec3::new(130.0, 20.0, 0.0));
    p.component_mut(bolt).unwrap().placement = place;
    let weld = p.add_constraint(ConstraintKind::FixTogether, Vec::new());
    p.constraint_mut(weld).unwrap().members = [plate, bolt]
        .map(|component| crate::asm_constraint::Member {
            component,
            at: Placement::IDENTITY,
        })
        .into();

    assert_eq!(p.move_below(sub, Some(sub)), Err("err_asm_move_below"));
    assert_eq!(p.move_below(bolt, None), Err("err_asm_move_there"));
    assert_eq!(p.move_below(bolt, Some(plate)), Err("err_asm_target_part"));
    let changed = p.move_below(bolt, Some(sub)).unwrap();
    assert_eq!(changed, ["Fix Together.1"]);
    assert_eq!(p.constraint(weld).unwrap().owner, Some(sub));
    let new = p.component(bolt).unwrap().placement.transform().unwrap();
    assert!((new.translation - DVec3::new(20.0, -30.0, 0.0)).length() < 1e-9);
    assert!((new.point(DVec3::X) - new.translation + DVec3::Y).length() < 1e-9);
    let world = p.world(bolt).unwrap();
    assert!((world.translation - DVec3::new(130.0, 20.0, 0.0)).length() < 1e-9);
    // And back.
    p.move_below(bolt, None).unwrap();
    assert_eq!(p.constraint(weld).unwrap().owner, None);
    assert!(p.check().is_ok());
}
