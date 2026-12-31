// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bolts of the standard library in an analysis (docs/design/standard-parts.md
//! section 7): two flanges bolted with Standard Parts, their connections.

use crate::bolted_joint::{lower, BOLTS};
use crate::command::FieldValue;
use crate::common::products::product_of;
use crate::common::studies::begin_with_static_case;
use crate::naming::SubRef;
use crate::product::component_of;
use crate::static_case_tests::accepted;
use glam::DVec3;
use kangal_kernel::surface::Surface;

#[test]
fn standard_screws_are_bolts_with_their_class() {
    let flange = "/work/parts/Flange.kpart";
    let places = [DVec3::ZERO, DVec3::new(0.0, 0.0, 12.0)];
    let (mut ws, ids) = product_of(&[("Flange", lower)], &[flange, flange], &places);
    ws.click_empty();
    assert!(ws.run("asm_standard_parts"));
    ws.set_field("f_stdp_washer", FieldValue::Bool(true));
    ws.set_field("f_stdp_nut", FieldValue::Bool(true));
    let upper = ws.cx.build.shapes.iter();
    let upper = upper.filter(|s| component_of(s.feature) == ids[1]);
    let (x, y) = BOLTS[0];
    let (shape, hole) = upper
        .flat_map(|s| (0..s.solid.faces.len()).map(move |f| (s, f)))
        .find(|(s, f)| match &s.solid.faces[*f].surface {
            Surface::Cylinder(c) => {
                (c.frame.origin.x - x).abs() < 1e-6 && (c.frame.origin.y - y).abs() < 1e-6
            }
            _ => false,
        })
        .map(|(s, f)| (s.feature, f))
        .unwrap();
    let near = DVec3::new(x + 4.5, y, 23.0);
    ws.click_sub_at(shape, SubRef::Face(hole), near, false);
    ws.set_field("f_stdp_alike", FieldValue::Bool(true));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.sync_products();
    assert_eq!(ws.components(ws.active_document().unwrap()).len(), 2 + 16);

    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let bolts: Vec<_> = a.connections.iter().filter(|c| c.bolt.is_some()).collect();
    assert_eq!(bolts.len(), 4);
    for c in bolts {
        let bolt = c.bolt.as_ref().unwrap();
        println!("{}: {:?}", c.reason, bolt);
        assert!(c.on);
        assert_eq!(bolt.fasteners.len(), 2, "screw and nut");
        assert!((bolt.diameter - 8.0).abs() < 1e-6);
        // Two flanges of 12 mm and two washers of 1.6 mm.
        assert!((bolt.clamped_length - 27.2).abs() < 1e-3);
        assert!(c.reason.contains("ISO 4017"), "{}", c.reason);
        assert!(c.reason.contains("preload"), "{}", c.reason);
    }
}
