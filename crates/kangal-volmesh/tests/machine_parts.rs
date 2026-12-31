// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ten machine parts that must mesh, at the size a user would start with
//! and, ignored because they take long, at half of it
//! (docs/design/mesher-robustness.md).

mod common;
#[path = "common/machine_parts.rs"]
mod machine_parts;

use common::{block, bracket, brep_volume, check_mesh, rel, report, shaft};
use kangal_geom::brep::Solid;
use kangal_volmesh::{mesh_solid, MeshOptions};
use machine_parts as part;

/// Meshes `s` at `size` and holds the mesh against the part: closed
/// boundary on the exact faces, every face with its set, the volume, the
/// angles and the Jacobians.
fn must_mesh(name: &str, s: &Solid, size: f64) {
    let vm = mesh_solid(s, &MeshOptions::new(size)).unwrap_or_else(|e| panic!("{name}: {e}"));
    report(&format!("{name} h={size}"), s, &vm);
    check_mesh(s, &vm);
    assert_eq!(vm.mesh.side_sets.len(), s.faces.len(), "{name}: face sets");
    let (v, vb) = (kangal_volmesh::quality::volume(&vm.mesh), brep_volume(s));
    assert!(rel(v, vb) < 3e-3, "{name}: volume {v} vs {vb}");
    let st = &vm.stats;
    assert!(
        st.min_dihedral > 20.0,
        "{name}: dihedral {}",
        st.min_dihedral
    );
    assert!(
        st.max_dihedral < 160.0,
        "{name}: dihedral {}",
        st.max_dihedral
    );
    assert!(
        st.min_jacobian_ratio >= 0.1,
        "{name}: Jacobian ratio {}",
        st.min_jacobian_ratio
    );
}

macro_rules! parts {
    ($($name:ident $size:expr, $coarse:ident $fine:ident;)*) => {
        $(
            #[test]
            fn $coarse() {
                must_mesh(stringify!($name), &part::$name(), $size);
            }

            #[test]
            #[ignore = "long: half the size"]
            fn $fine() {
                must_mesh(stringify!($name), &part::$name(), $size / 2.0);
            }
        )*
    };
}

parts! {
    ribbed_bracket 6.0, ribbed_bracket_meshes ribbed_bracket_meshes_fine;
    flange 6.0, flange_meshes flange_meshes_fine;
    housing 7.0, housing_meshes housing_meshes_fine;
    keyway_shaft 5.0, keyway_shaft_meshes keyway_shaft_meshes_fine;
    stepped_pin 3.0, stepped_pin_meshes stepped_pin_meshes_fine;
    thin_cover 5.0, thin_cover_meshes thin_cover_meshes_fine;
    pipe_tee 6.0, pipe_tee_meshes pipe_tee_meshes_fine;
    lever 5.0, lever_meshes lever_meshes_fine;
    clamp 4.0, clamp_meshes clamp_meshes_fine;
    free_form 6.0, free_form_meshes free_form_meshes_fine;
}

/// The parts of the table in docs/design/mesher-robustness.md.
#[test]
#[ignore = "long: the timing table, meant for a release build"]
fn timing_table() {
    must_mesh("box", &block(100.0, 10.0, 10.0), 2.5);
    for size in [4.0, 3.0, 2.0] {
        must_mesh("bracket", &bracket(), size);
    }
    must_mesh("shaft", &shaft(), 3.0);
}
