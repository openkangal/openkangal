// SPDX-License-Identifier: AGPL-3.0-or-later
//! The root fillets around the noses of a wheel's blades, meshed at more than
//! twice their radius (docs/design/mesher-robustness.md, "The first skin").

mod common;

use common::*;
use kangal_turbo::{wheel, WheelKind, WheelSpec};
use kangal_volmesh::{mesh_solid, MeshOptions, Order};

/// A compressor wheel of 188 mm with blades of 4 mm at the hub: the edges
/// across its fillets have two chords. Points of the first skin within a
/// millionth of those edges would leave no room for tetrahedra.
#[test]
fn root_fillets_around_a_nose_take_large_elements() {
    let mut spec = WheelSpec::preset(WheelKind::RadialCompressor);
    (spec.front_hub, spec.front_tip) = (37.6, 115.73);
    (spec.back_hub, spec.back_tip) = (13.0, 188.0);
    (spec.width, spec.length, spec.disc) = (8.56, 67.68, 7.12);
    (spec.blades, spec.splitters) = (3, 0.0);
    (spec.bore, spec.boss, spec.clearance) = (0.0, 0.0, 0.3);
    spec.front_angles = [30.0f64, 52.8, 60.6].map(f64::to_radians);
    spec.back_angles = [35.0f64.to_radians(); 3];
    (spec.thickness, spec.edges, spec.nose) = ([3.99, 1.99], [1.0, 1.0], 2.0);
    spec.fillet = 2.28;
    let solid = wheel::build(&spec.wheel().unwrap()).unwrap().solid;
    let size = 5.0;
    let mut o = MeshOptions::new(size);
    (o.sag, o.min_size) = (Some(0.16 * size), Some(size / 8.0));
    o.per_circle = Some(8);
    o.order = Order::Linear;
    let vm = mesh_solid(&solid, &o).unwrap_or_else(|e| panic!("{e}"));
    report("wheel", &solid, &vm);
    // Neither finer sizes nor a detail left out.
    assert!(vm.stats.notes.is_empty(), "{:?}", vm.stats.notes);
    let off = rel(
        kangal_volmesh::quality::volume(&vm.mesh),
        brep_volume(&solid),
    );
    println!("volume off by {off:.2e}");
    assert!(off < 0.02, "{off}");
}
