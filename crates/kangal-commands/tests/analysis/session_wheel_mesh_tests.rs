// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Mesh dialog on a wheel with blades (docs/design/mesh-sizing.md, "Bent
//! faces"): free-form faces shown with very many triangles. Work is counted,
//! not timed.

use crate::bars::analyse;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use kangal_analysis::{estimate_in_detail, MeshSpec};

#[test]
fn the_mesh_dialog_opens_on_a_bladed_wheel() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(ws.run("bladed_wheel"));
    ws.ok();
    accepted(&ws);
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    let told = ws.field_text("f_ana_estimate");
    assert!(told.contains(|c: char| c.is_ascii_digit()), "{told}");
    ws.cancel();

    let source = ws.cx.analysis.source.as_ref().unwrap();
    let solid = &source.solid(None).expect("the wheel").solid;
    let coarse = estimate_in_detail(solid, &MeshSpec::of_size(8.0)).unwrap();
    let fine = estimate_in_detail(solid, &MeshSpec::of_size(4.0)).unwrap();
    println!("{} faces, {coarse:?}, {fine:?}", solid.faces.len());
    assert!(fine.elements > coarse.elements);
    for told in [coarse, fine] {
        // Neither follows the number of triangles.
        assert!(told.columns < 8000 + 40 * solid.faces.len(), "{told:?}");
        assert!(told.curvatures < told.triangles, "{told:?}");
    }
}
