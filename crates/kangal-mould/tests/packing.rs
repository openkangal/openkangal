// SPDX-License-Identifier: AGPL-3.0-or-later
//! Packing, cooling, shrinkage and the search for a gate
//! (docs/design/moulding.md, "Checks").

use glam::DVec3;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use kangal_mould::{
    cooling_time, fill, gate_places, pack, Cavity, Melt, MouldError, Packed, Packing, Process,
    Shear, Thickness, Volume,
};

const NEVER: &dyn Fn() -> bool = &|| false;

const POLYSTYRENE: Melt = Melt {
    shear: Shear::Cross {
        exponent: 0.261,
        limit: 0.0242,
    },
    still: Thickness::Wlf {
        viscosity: 1.94e7,
        reference: 363.15,
        by_pressure: 0.0,
        fall: 31.29,
        span: 51.57,
    },
    conductivity: 0.259,
    capacity: 2.08,
    freezes: 370.86,
};

const ROOM: Volume = Volume {
    melt: [0.9767, 0.000506, 154.65, 0.0030],
    solid: [0.9748, 0.000213, 275.87, 0.0018],
    turns: [370.86, 0.3924],
    crystals: [0.0; 3],
};

fn process(flow: f64) -> Process {
    Process {
        melt: 503.15,
        mould: 323.15,
        film: None,
        flow,
        most: 1e4,
        switch: 0.98,
        opens: DVec3::Z,
        pictures: 3,
    }
}

fn on(c: &Mesh, is: impl Fn(DVec3) -> bool) -> Vec<u32> {
    let all = (0u32..).zip(&c.nodes);
    all.filter(|(_, p)| is(DVec3::from(**p)))
        .map(|(n, _)| n)
        .collect()
}

fn packed(mesh: &Mesh, c: &Cavity, pressure: f64, seconds: f64) -> Packed {
    let gates = on(mesh, |p| p.x == 0.0);
    let p = process(c.volume());
    let f = fill(c, &POLYSTYRENE, &p, &gates, &mut |_| {}, NEVER).unwrap();
    let packing = Packing {
        course: vec![[0.0, pressure], [seconds, pressure]],
        ejects: 360.0,
        room: 296.15,
    };
    pack(c, &POLYSTYRENE, &ROOM, &p, &packing, &f, &mut |_| {}, NEVER).unwrap()
}

#[test]
fn more_pressure_means_less_shrinkage_and_a_heavier_part() {
    let mesh = box_tet4(
        &linspace(0.0, 60.0, 30),
        &linspace(0.0, 20.0, 10),
        &[0.0, 2.0],
    );
    let c = Cavity::new(&mesh).unwrap();
    let low = packed(&mesh, &c, 20.0, 15.0);
    let high = packed(&mesh, &c, 60.0, 15.0);
    let mean = |p: &Packed| p.shrinks.iter().sum::<f64>() / p.shrinks.len() as f64;
    // Handbooks give polystyrene 0.4 to 0.7 % along, so 1 to 2.5 % of volume.
    assert!((0.005..0.05).contains(&mean(&low)), "{}", mean(&low));
    assert!(mean(&high) < mean(&low) - 0.003, "{}", mean(&high));
    assert!(high.mass > low.mass);
    // The mass is that of the room less what shrank.
    let cold = ROOM.density(296.15, 0.0);
    assert!((low.mass / (1e-3 * c.volume() * cold) - (1.0 - mean(&low))).abs() < 0.01);
    // Farther from the gate less gets through.
    let at = |p: &Packed, x: f64| {
        let own = mesh.nodes.iter().zip(&p.shrinks);
        let own: Vec<f64> = own
            .filter(|(n, _)| (n[0] - x).abs() < 0.1)
            .map(|(_, s)| *s)
            .collect();
        own.iter().sum::<f64>() / own.len() as f64
    };
    assert!(
        at(&high, 60.0) > at(&high, 4.0),
        "{} {}",
        at(&high, 60.0),
        at(&high, 4.0)
    );
    assert!(low.gate_frozen.is_some());
    // The cooling is that of the slab where nothing flows any more, from the
    // end of the filling on: until then hot melt runs past.
    let slab = cooling_time(&POLYSTYRENE, 2.0, 503.15, 323.15, 360.0);
    let own = mesh.nodes.iter().zip(&low.firm);
    for (_, t) in own.filter(|(n, _)| n[0] == 50.0) {
        assert!(((t - 1.0) / slab - 1.0).abs() < 0.2, "{t} {slab}");
    }
    assert!(low.time >= slab);
}

/// Without any packing each place keeps the melt it was filled with, so the
/// shrinkage is that from the melt to the cold plastic.
#[test]
fn a_part_that_gets_nothing_more_shrinks_as_its_volume_does() {
    let mesh = box_tet4(
        &linspace(0.0, 20.0, 10),
        &linspace(0.0, 20.0, 10),
        &[0.0, 1.0],
    );
    let c = Cavity::new(&mesh).unwrap();
    let p = packed(&mesh, &c, 0.0, 0.01);
    let mean = p.shrinks.iter().sum::<f64>() / p.shrinks.len() as f64;
    let whole = 1.0 - ROOM.density(503.15, 0.0) / ROOM.density(296.15, 0.0);
    assert!(mean > 0.4 * whole && mean < 1.1 * whole, "{mean} {whole}");
    // It froze long after the pressure went: nobody held it long enough.
    assert!(p.gate_frozen.is_none());
}

/// Firm has to lie between the mould and the melt, or it is never or always so.
#[test]
fn what_counts_as_firm_lies_between_mould_and_melt() {
    let mesh = box_tet4(&linspace(0.0, 8.0, 4), &linspace(0.0, 4.0, 2), &[0.0, 1.0]);
    let c = Cavity::new(&mesh).unwrap();
    let p = process(c.volume());
    let gates = on(&mesh, |p| p.x == 0.0);
    let f = fill(&c, &POLYSTYRENE, &p, &gates, &mut |_| {}, NEVER).unwrap();
    for ejects in [p.mould, p.melt] {
        let packing = Packing {
            course: vec![[0.0, 10.0], [1.0, 10.0]],
            ejects,
            room: 296.15,
        };
        let out = pack(
            &c,
            &POLYSTYRENE,
            &ROOM,
            &p,
            &packing,
            &f,
            &mut |_| {},
            NEVER,
        );
        assert!(matches!(out, Err(MouldError::Value(_))));
    }
}

/// A thick place in a thin plate falls in.
#[test]
fn a_rib_leaves_a_sink() {
    let zs = [0.0, 1.0, 2.0, 4.0, 6.0, 8.0];
    let mut mesh = box_tet4(&linspace(0.0, 42.0, 42), &linspace(0.0, 6.0, 6), &zs);
    let nodes = mesh.nodes.clone();
    let block = &mut mesh.blocks[0];
    let kept = block.conn.chunks(4).filter(|c| {
        let sum: DVec3 = c.iter().map(|n| DVec3::from(nodes[*n as usize])).sum();
        let p = sum / 4.0;
        p.z < 2.0 || (20.0..22.0).contains(&p.x)
    });
    block.conn = kept.flatten().copied().collect();
    let c = Cavity::new(&mesh).unwrap();
    let p = packed(&mesh, &c, 30.0, 10.0);
    let at = |x: f64| {
        let own = mesh.nodes.iter().zip(&p.sinks);
        let own = own
            .filter(|(n, _)| n[0] == x && n[2] == 0.0)
            .map(|(_, s)| *s);
        own.fold(0.0, f64::max)
    };
    assert!(
        at(21.0) > 2.0 * at(8.0) && at(21.0) > 0.005,
        "{} {}",
        at(21.0),
        at(8.0)
    );
    assert!(at(21.0) < 0.3, "{}", at(21.0));
}

#[test]
fn the_best_gate_of_a_strip_is_its_middle() {
    let mesh = box_tet4(
        &linspace(0.0, 80.0, 40),
        &linspace(0.0, 10.0, 5),
        &[0.0, 2.0],
    );
    let c = Cavity::new(&mesh).unwrap();
    let p = process(c.volume());
    let found = gate_places(&c, &POLYSTYRENE, &p, &[], 2.0, 3, &mut |_| {}, NEVER).unwrap();
    let best = mesh.nodes[found.ranked[0].node as usize];
    assert!((best[0] - 40.0).abs() < 8.0, "{best:?}");
    let pressures: Vec<f64> = found.ranked.iter().map(|r| r.pressure).collect();
    assert!(pressures.windows(2).all(|w| w[0] <= w[1]), "{pressures:?}");
    let at = |x: f64| {
        let n = mesh.nodes.iter().position(|p| p[0] == x).unwrap();
        found.reach[n]
    };
    assert!(at(0.0) > 1.7 && at(40.0) < 1.2, "{} {}", at(0.0), at(40.0));
}
