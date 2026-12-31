// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that slide far over each other.

use super::test_parts::*;
use super::{hand, Ending, Law, Rubber, Stage, Study};
use crate::coupling::{Contact, ContactLaw, FaceRef, Model, Standing};

const LONG: f64 = 40.0;
const PLATE: f64 = 5.0;
const SIDE: f64 = 10.0;

/// A block pressed on a plate and dragged along it by its own length, over
/// four of the elements below. The friction stays that of the pressure, and
/// the push arrives in the plate where the block has come to: the moments of
/// all forces about one line cancel only then.
#[test]
fn a_block_is_dragged_over_a_plate() {
    let (press, friction, way) = (2_000.0, 0.2, 10.0);
    let from = 5.0;
    let plate = block([LONG, SIDE, PLATE], [16, 2, 1], true, straight);
    let own = block([SIDE; 3], [3, 2, 2], true, |p| {
        [p[0] + from, p[1], p[2] + PLATE]
    });
    let (mut a, mut b) = (empty(), empty());
    a.restrain_set(&plate, "z0", [true; 3], 0.0).unwrap();
    hold(&mut b, &own, "z1", 0, way);
    hold(&mut b, &own, "z1", 1, 0.0);
    force_on(&mut b, &own, "z1", [0.0, 0.0, -press]);
    let mut model = Model::default();
    let i = model.body("Plate", plate, a);
    let j = model.body("Block", own, b);
    let faces = (FaceRef::new(i, "z1"), FaceRef::new(j, "z0"));
    let law = ContactLaw::Friction(friction);
    model
        .contacts
        .push(Contact::new("Track", faces.0, faces.1, law));
    let mut study = Study {
        large: true,
        ..Study::new(&model, vec![steel(), steel()])
    };
    study.stages = vec![
        Stage {
            moved: 0.0,
            ..Stage::all("Press", 1, 1.0)
        },
        Stage::all("Drag", 1, 1.0),
    ];
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let seat = &out.kept[1].contacts[0];
    println!(
        "{:?} N, {:?}, {} steps",
        seat.force,
        seat.standing,
        out.history.len()
    );
    assert_eq!(seat.standing, Standing::Sliding);
    close(seat.force[0], friction * press, 2e-2, "friction");
    close(seat.force[2], -press, 1e-3, "press");

    // The moment of the supports of the plate about its lower edge, and that
    // of what holds and presses the block, on the shape it has now.
    let about = |body: usize, force: &dyn Fn(usize) -> [f64; 3]| -> f64 {
        let state = &out.kept[1].bodies[body];
        let nodes = out.meshes[body].nodes.iter().enumerate();
        nodes
            .map(|(n, p)| {
                let u = &state.displacement[3 * n..3 * n + 3];
                let f = force(n);
                (p[2] + u[2]) * f[0] - (p[0] + u[0]) * f[2]
            })
            .sum()
    };
    let support = |body: usize| {
        let all = &out.kept[1].bodies[body].reaction;
        move |n: usize| [all[3 * n], all[3 * n + 1], all[3 * n + 2]]
    };
    let mesh = &out.meshes[1];
    let load = crate::load_vector(mesh, &model.bodies[1].problem).unwrap();
    let below = about(0, &support(0));
    let above =
        about(1, &support(1)) + about(1, &|n| [load[3 * n], load[3 * n + 1], load[3 * n + 2]]);
    println!("moments {below:.1} and {above:.1} N mm");
    close(below, -above, 5e-3, "the moment that arrives");
}

/// A quarter of a block of rubber pressed to 60 % of its height by a smooth
/// steel plate. It spreads by 29 % below the plate, so its face slides along
/// all the while, and the force is that of rubber pressed evenly.
#[test]
fn rubber_spreads_under_a_smooth_plate() {
    let (c10, c01, stretch) = (0.3, 0.1, 0.6);
    let rubber = Law::Rubber {
        energy: Rubber::mooney(c10, c01),
        bulk: 2_000.0,
    };
    let own = block([SIDE; 3], [3, 3, 3], true, straight);
    let plate = block([1.6 * SIDE, 1.6 * SIDE, PLATE], [4, 4, 1], true, |p| {
        [p[0], p[1], p[2] + SIDE]
    });
    let (mut a, mut b) = (empty(), empty());
    for (dof, set) in ["x0", "y0", "z0"].into_iter().enumerate() {
        hold(&mut a, &own, set, dof, 0.0);
    }
    hold(&mut b, &plate, "z1", 0, 0.0);
    hold(&mut b, &plate, "z1", 1, 0.0);
    hold(&mut b, &plate, "z1", 2, (stretch - 1.0) * SIDE);
    let mut model = Model::default();
    let i = model.body("Rubber", own, a);
    let j = model.body("Plate", plate, b);
    let faces = (FaceRef::new(j, "z0"), FaceRef::new(i, "z1"));
    model
        .contacts
        .push(Contact::new("Press", faces.0, faces.1, ContactLaw::Smooth));
    let study = Study {
        large: true,
        ..Study::new(&model, vec![rubber, steel()])
    };
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let seat = &out.kept[0].contacts[0];
    println!("{:?} N, {} steps", seat.force, out.history.len());
    let want = hand::rubber_pull(c10, c01, stretch) * SIDE * SIDE;
    close(seat.force[2].abs(), want.abs(), 0.01, "press");
    // The corner went out as the volume asks for.
    let corner = nearest(&out.meshes[0], [SIDE; 3]) as usize;
    let out_by = out.kept[0].bodies[0].displacement[3 * corner];
    close(out_by, SIDE * (stretch.powf(-0.5) - 1.0), 0.02, "spreading");
}
