// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces that wear and a fluid that enters between them, against numbers by hand.

use super::test_parts::*;
use super::{Ending, Law, LoadSet, Stage, Study};
use crate::coupling::{
    Contact, ContactLaw, CouplingError, FaceRef, Fluid, FluidSource, Model, Wear,
};

/// A flat pin of 4 x 4 pressed with 5 MPa slides 1 mm forward and back again, and
/// that 500 000 times: 1000 m. With 1e-5 mm³/(N m) it loses `k p s` = 0.05 mm,
/// or a fifth of it when the plate wears off the rest.
#[test]
fn a_flat_pin_wears_by_way_and_pressure() {
    let (k, pressure) = (1e-8, 5.0);
    for law in [ContactLaw::Smooth, ContactLaw::Friction(0.05)] {
        for parts in [[1.0, 0.0], [0.2, 0.8]] {
            let plate = block([10.0, 4.0, 2.0], [10, 4, 1], true, straight);
            let pin = block([4.0; 3], [3, 3, 2], true, |[x, y, z]| [x + 2.0, y, z + 2.0]);
            let (mut a, mut b) = (empty(), empty());
            a.restrain_set(&plate, "z0", [true; 3], 0.0).unwrap();
            hold(&mut b, &pin, "z1", 0, 1.0);
            hold(&mut b, &pin, "z1", 1, 0.0);
            pressure_on(&mut b, &pin, "z1", pressure);
            let mut model = Model::default();
            let i = model.body("Plate", plate, a);
            let j = model.body("Pin", pin, b);
            let mut contact =
                Contact::new("Track", FaceRef::new(j, "z0"), FaceRef::new(i, "z1"), law);
            contact.wear = Some(Wear {
                numbers: parts.map(|p| p * k),
                repeats: 5e5,
            });
            model.contacts.push(contact);
            let mut study = Study::new(&model, vec![steel(), steel()]);
            let to = |moved: f64| Stage {
                moved,
                ..Stage::all("Way", 1, 1.0)
            };
            study.stages = [0.0, 1.0, 0.0].map(to).to_vec();
            let out = compute(&study);
            assert_eq!(out.ending, Ending::Complete);
            let worn = |stage: usize| out.kept[stage].contacts[0].worn.clone().unwrap();
            // Standing still wears nothing but what the pressing moved.
            assert!(worn(0).depth[0] < 1e-3, "{:?}", worn(0).depth);
            let end = worn(2);
            // The picture has what both lost, at the deepest place too.
            let deepest = end.nodes.iter().map(|n| n.1).fold(0.0, f64::max);
            let alone = end.depth[0].max(end.depth[1]);
            assert!(deepest >= alone && deepest <= end.depth[0] + end.depth[1] + 1e-15);
            println!("{law:?} {parts:?}: {:?} {:?}", end.depth, end.volume);
            for (side, part) in parts.into_iter().enumerate() {
                // The volume does not depend on how the push is spread.
                let want = part * k * pressure * 16.0 * 1e6;
                if part > 0.0 {
                    close(end.volume[side], want, 0.02, "volume");
                } else {
                    assert_eq!(end.volume[side], 0.0);
                }
            }
        }
    }
}

/// Wear so fast that taking it off after each step would swing: a hundred times
/// the limit `4 h / (pi E*)` for the way of a step. The pressure stays even.
#[test]
fn fast_wear_stays_calm() {
    let young = 1000.0;
    let even = |young| Law::Elastic {
        young,
        poisson: 0.0,
    };
    let under = block([8.0, 2.0, 2.0], [16, 2, 2], true, straight);
    let own = block([8.0, 2.0, 2.0], [12, 2, 2], true, |[x, y, z]| {
        [x, y, z + 2.0]
    });
    let (mut a, mut b) = (empty(), empty());
    for set in ["z0", "x0", "x1"] {
        hold(&mut a, &under, set, 0, 0.0);
    }
    hold(&mut a, &under, "z0", 1, 0.0);
    hold(&mut a, &under, "z0", 2, 0.0);
    for set in ["z0", "z1"] {
        hold(&mut b, &own, set, 0, 0.5);
        hold(&mut b, &own, set, 1, 0.0);
    }
    pressure_on(&mut b, &own, "z1", 1.0);
    let mut model = Model::default();
    let i = model.body("Under", under, a);
    let j = model.body("Over", own, b);
    let faces = (FaceRef::new(j, "z0"), FaceRef::new(i, "z1"));
    let mut contact = Contact::new("Track", faces.0, faces.1, ContactLaw::Smooth);
    // The first step of a stage is a tenth of its way, 0.05.
    let limit = 4.0 * 0.5 / (std::f64::consts::PI * 0.5 * young);
    contact.wear = Some(Wear {
        numbers: [100.0 * limit / 0.05, 0.0],
        repeats: 1.0,
    });
    model.contacts.push(contact);
    let mut study = Study::new(&model, vec![even(young), even(young)]);
    study.stages = [0.0, 1.0, 0.0, 1.0]
        .map(|moved| Stage {
            moved,
            ..Stage::all("Way", 1, 1.0)
        })
        .to_vec();
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let seat = &out.kept[3].contacts[0];
    close(seat.force[2].abs(), 16.0, 1e-3, "force");
    let most = seat.pressure.iter().map(|p| p.1).fold(0.0, f64::max);
    let least = seat.pressure.iter().map(|p| p.1).fold(f64::MAX, f64::min);
    println!("{least} to {most} MPa");
    assert!(least > 0.9 && most < 1.1, "{least} to {most} MPa");
}

/// A stiff block 40 long on a thin layer, 1000 N/mm at 22 mm from the end where
/// the fluid stands: 17.5 MPa there without it, 32.5 at the other end. The fluid
/// squeezes the layer too, so that it carries `P` over the wet length `w` and
/// from there on evenly more: `X = (22000 - 800 P) / (1000 - 40 P)` is the middle
/// of what is more, and `w = 40 - 3 (40 - X)`. It fills the joint at 22.5 MPa.
#[test]
fn a_fluid_goes_in_as_far_as_the_push_lets_it() {
    const LONG: f64 = 40.0;
    const WIDE: f64 = 2.0;
    const LAYER: f64 = 0.25;
    let layer = block([LONG, WIDE, LAYER], [80, 2, 1], true, straight);
    let own = block([LONG, WIDE, 10.0], [10, 2, 2], true, |[x, y, z]| {
        [x, y, z + LAYER]
    });
    let (mut a, mut b) = (empty(), empty());
    hold(&mut a, &layer, "z0", 2, 0.0);
    for set in ["z0", "z1"] {
        hold(&mut a, &layer, set, 0, 0.0);
        hold(&mut a, &layer, set, 1, 0.0);
    }
    hold(&mut b, &own, "z1", 0, 0.0);
    hold(&mut b, &own, "z1", 1, 0.0);
    let load = 1000.0 * WIDE;
    force_on(&mut b, &own, "z1", [0.0, 0.0, -load]);
    // A couple that brings it from the middle to 22.
    force_on(&mut b, &own, "x0", [0.0, 0.0, load / 20.0]);
    force_on(&mut b, &own, "x1", [0.0, 0.0, -load / 20.0]);
    let at_end = (own.nodes.iter().zip(0u32..))
        .filter(|(p, _)| p[0].abs() < 1e-9 && (p[2] - LAYER).abs() < 1e-9)
        .map(|(_, n)| n)
        .collect();
    let mut model = Model::default();
    let i = model.body("Layer", layer, a);
    let j = model.body("Block", own, b);
    let faces = (FaceRef::new(j, "z0"), FaceRef::new(i, "z1"));
    let mut contact = Contact::new("Joint", faces.0, faces.1, ContactLaw::Smooth);
    contact.fluid = Some(Fluid {
        factor: 1.0,
        sources: vec![FluidSource {
            pressure: 1.0,
            set: 1,
            body: j,
            nodes: at_end,
        }],
    });
    model.contacts.push(contact);
    let even = |young| Law::Elastic {
        young,
        poisson: 0.0,
    };
    let mut study = Study::new(&model, vec![even(1000.0), even(2e8)]);
    study.loads.push(LoadSet {
        bodies: vec![Vec::new(); 2],
        ..LoadSet::default()
    });
    let pressures = [0.0, 17.4, 18.0, 20.0, 21.0, 22.0];
    study.stages = pressures
        .map(|p| Stage {
            loads: vec![1.0, p],
            ..Stage::all("Fluid", 2, 1.0)
        })
        .to_vec();
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    for (kept, p) in out.kept.iter().zip(pressures) {
        let seat = &kept.contacts[0];
        let entered = seat.entered.unwrap();
        let middle = (22_000.0 - 800.0 * p) / (1000.0 - 40.0 * p);
        let want = (LONG - 3.0 * (LONG - middle)).max(0.0);
        let got = entered.area / WIDE;
        println!("{p} MPa: {got:.3} wet for {want:.3}");
        assert!((got - want).abs() <= 0.8, "{p} MPa: {got} is not {want}");
        close(entered.force, p * entered.area, 1e-9, "its force");
        assert!(!entered.through);
        // What the faces do not carry any more is on the fluid.
        close(seat.force[2].abs() + entered.force, load, 2e-3, "balance");
    }
}

#[test]
fn wear_needs_a_nonlinear_study() {
    let [one, two] =
        [0.0, 2.0].map(|up| block([2.0; 3], [1, 1, 1], false, move |[x, y, z]| [x, y, z + up]));
    let (mut a, mut b) = (empty(), empty());
    a.restrain_set(&one, "z0", [true; 3], 0.0).unwrap();
    b.restrain_set(&two, "z1", [true; 3], 0.0).unwrap();
    let mut model = Model::default();
    model.body("One", one, a);
    model.body("Two", two, b);
    let faces = (FaceRef::new(0, "z1"), FaceRef::new(1, "z0"));
    let mut contact = Contact::new("Seat", faces.0, faces.1, ContactLaw::Smooth);
    contact.wear = Some(Wear {
        numbers: [1e-8; 2],
        repeats: 1.0,
    });
    model.contacts.push(contact);
    let said = model.solve();
    assert!(matches!(said, Err(CouplingError::BadReference(why)) if why.contains("Seat")));
}
