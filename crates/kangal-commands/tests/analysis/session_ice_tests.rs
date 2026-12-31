// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ice from a cloud (docs/design/flow-ice.md) in the window: a block in cold air, bare and with
//! one side heated.

use crate::analysis::{FlowHeat, FlowIce, Medium, Toward};
use crate::command::FieldValue;
use crate::common::plates::field;
use crate::common::studies::begin_study;
use crate::flow_tests::{block, choose, computed, number, put};
use crate::static_case_tests::accepted;

#[test]
fn a_cloud_leaves_ice_and_a_heater_keeps_a_side_free() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_around"));
    choose(&mut ws, "f_ana_medium", Medium::Air.index());
    number(&mut ws, "f_ana_stream_speed", 20.0);
    // Against the lower end.
    choose(&mut ws, "f_ana_toward", Toward::Z.index());
    choose(&mut ws, "f_ana_flow_cells", 0);
    ws.set_field("f_ana_ice", FieldValue::Bool(true));
    let FieldValue::Choice { selected, .. } = field(&ws, "f_ana_flow_heat") else {
        panic!("heat is no choice");
    };
    assert_eq!(selected, FlowHeat::Carried as usize);
    number(&mut ws, "f_ana_ice_minutes", 2.0);
    number(&mut ws, "f_ana_ice_diameter", 40.0);
    ws.ok();
    accepted(&ws);
    let study = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let own = a.study(study).unwrap().kind.flowing().unwrap();
    assert_eq!(own.temperature, FlowIce::AIR);
    assert_eq!(own.ice.unwrap().minutes, 2.0);
    let bare = computed(&mut ws).ice.unwrap();
    assert!(bare.ice > 0.0 && bare.thickest > 0.0 && bare.heat.is_none());
    let whole = bare.ice + bare.dries + bare.stays;
    assert!((whole / bare.lands - 1.0).abs() < 1e-9, "{bare:?}");
    assert!(ws.field_text("f_ana_ice_thickest").contains("mm"));
    let FieldValue::Choice { options, .. } = field(&ws, "f_ana_show") else {
        panic!("what is shown is no choice");
    };
    let shown = options.iter().position(|o| *o == "ana_ice_thick").unwrap();
    choose(&mut ws, "f_ana_show", shown);
    assert!(ws.preview.is_some());
    ws.ok();
    // The end the stream meets, kept at the usual 2 °C.
    put(&mut ws, "ana_ice_heater", 0, &[]);
    let warm = computed(&mut ws).ice.unwrap();
    assert!(warm.heat.unwrap() > 0.0, "{warm:?}");
    assert!((warm.coldest.unwrap() - 2.0).abs() < 1e-9);
    assert!(warm.ice < bare.ice, "{warm:?} {bare:?}");
}
