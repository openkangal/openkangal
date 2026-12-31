// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whole bladed wheels as the program proposes them, meshed at the sizes a person
//! tries and computed as free parts that spin (docs/design/mesher-robustness.md,
//! "Bladed wheels").

mod common;

use common::*;
use kangal_fe::conditions::{isostatic, rotation, solve_conditions, Axis, Conditions, PerElement};
use kangal_fe::Material;
use kangal_geom::brep::Solid;
use kangal_turbo::{spec, WheelKind, WheelSpec};
use kangal_volmesh::quality::{scaled_jacobian, volume};
use kangal_volmesh::{mesh_solid, MeshOptions, VolumeMesh};
use std::f64::consts::{FRAC_PI_4, TAU};

const STEEL: Material = Material {
    e: 210_000.0,
    nu: 0.3,
};
/// kg/mm³.
const DENSITY: f64 = 7.8e-6;

/// `solid` with the options an analysis gives the mesher.
fn meshed(solid: &Solid, size: f64) -> VolumeMesh {
    let mut o = MeshOptions::new(size);
    (o.sag, o.min_size) = (Some(0.16 * size), Some(size / 8.0));
    o.max_turn = FRAC_PI_4;
    mesh_solid(solid, &o).unwrap_or_else(|e| panic!("size {size}: {e}"))
}

/// Finer meshes are not computed here: the direct solver would take many gigabytes.
const COMPUTED_FROM: f64 = 2.0;

/// The mesh is of the part, no element is folded, and the wheel can be computed with
/// nothing that holds it.
fn spins(kind: WheelKind, sizes: &[f64]) {
    let made = spec::build(&WheelSpec::preset(kind)).unwrap();
    for &size in sizes {
        let vm = meshed(&made.solid, size);
        report(&format!("{kind:?} h={size}"), &made.solid, &vm);
        println!("{:.1?} s, {:?}", vm.stats.seconds, vm.stats.notes);
        let mesh = &vm.mesh;
        let least = mesh.blocks[0].conn.chunks_exact(10).map(|c| {
            let at = |i: usize| glam::DVec3::from(mesh.nodes[c[i] as usize]);
            scaled_jacobian(&std::array::from_fn(at))
        });
        let least = least.fold(1.0, f64::min);
        assert!(least > 0.05, "{kind:?} {size}: folded, {least}");
        let off = rel(volume(mesh), brep_volume(&made.solid));
        assert!(off < 0.02, "{kind:?} {size}: volume off by {off}");

        if size < COMPUTED_FROM {
            continue;
        }
        let axis = Axis::new([0.0; 3], [0.0, 0.0, 1.0]).unwrap();
        let speed = 20_000.0 / 60.0 * TAU;
        let mut c = Conditions::new(mesh);
        c.load = rotation(mesh, PerElement::One(DENSITY), &axis, speed, 0.0).unwrap();
        c.supports = isostatic(mesh).unwrap().supports;
        let elastic = PerElement::One(STEEL.d_matrix());
        let s = solve_conditions(mesh, elastic, &c).unwrap_or_else(|e| panic!("{size}: {e}"));
        assert!(s.displacement.iter().all(|u| u.is_finite()));
    }
}

macro_rules! wheels {
    ($($name:ident $kind:ident $sizes:expr;)*) => {
        $(
            #[test]
            #[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
            fn $name() {
                spins(WheelKind::$kind, &$sizes);
            }
        )*
    };
}

wheels! {
    a_compressor_wheel_spins RadialCompressor [3.0, 2.5, 1.4];
    a_turbine_wheel_spins AxialTurbine [3.0, 2.0];
    guide_vanes_spin GuideVanes [3.0, 2.0];
}
