// SPDX-License-Identifier: AGPL-3.0-or-later
//! An analysis of a part whose only body failed says which feature it was
//! and why, not only that there is nothing to mesh.

use super::bars::analyse;
use super::static_case_tests::accepted;
use crate::analysis_state::Status;
use crate::artisan::ArtisanEdit;
use crate::doc::FeatureId;
use crate::workspace::Workspace;
use kangal_artisan::{NodeId, PortRef, Value};

fn edit(ws: &mut Workspace, g: FeatureId, e: ArtisanEdit) -> Option<u32> {
    let done = ws.artisan_edit(g, &e);
    done.unwrap_or_else(|err| panic!("{e:?}: {err}"))
}

fn width(ws: &mut Workspace, g: FeatureId, node: NodeId, x: f64) {
    let port = "x".into();
    let values = vec![Value::Number(x)];
    edit(ws, g, ArtisanEdit::SetConstant { node, port, values });
}

#[test]
fn an_analysis_names_the_feature_that_left_no_body() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(ws.run("artisan_create"));
    let ids = ws.cx.doc.state.features.iter().map(|f| f.id);
    let g = ids.max().unwrap();
    let [block, out] = ["solid.box@1", "part.output@1"].map(|ty| {
        let ty = ty.into();
        NodeId(edit(&mut ws, g, ArtisanEdit::AddNode { ty, at: None }).unwrap())
    });
    width(&mut ws, g, block, 40.0);
    let (from, to) = (PortRef::new(block, "body"), PortRef::new(out, "geometry"));
    edit(&mut ws, g, ArtisanEdit::Connect { from, to });
    accepted(&ws);
    let part = ws.active_document().unwrap();
    analyse(&mut ws);
    let analysis = ws.active_document().unwrap();

    ws.activate_document(part);
    width(&mut ws, g, block, -1.0);
    assert!(ws.cx.build.shapes.is_empty());
    ws.activate_document(analysis);
    // As the window does in every frame, and an agent's call at its end.
    ws.sync_products();
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    let told: Vec<String> = missing.iter().map(|m| m.text(ws.lang)).collect();
    let told = told.join("; ");
    assert!(told.contains("no solid body to mesh"), "{told}");
    assert!(told.contains("Artisan.1: "), "{told}");
}
