// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vehicle over a Course in the window (docs/design/vehicles.md): a car over
//! a short course from a file, against its work by hand.

use crate::analysis::item;
use crate::analysis_state::Status;
use crate::bars::{analysis_of, Made};
use crate::bladed_wheel_tests::{change, solved};
use crate::command::{FieldValue, FileRequest};
use crate::common::studies::begin_study;
use crate::flow_tests::choose;
use crate::static_case_tests::accepted;

const TABLE: &str = "f_ana_veh_course";

#[test]
fn a_car_over_a_course_takes_what_is_known() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_vehicle"));
    choose(&mut ws, "f_ana_veh_unit", 1);
    ws.set_field("f_ana_veh_through", FieldValue::Number(0.90 * 0.95));
    ws.set_field("f_ana_veh_resistance", FieldValue::Number(0.0));
    ws.ok();
    accepted(&ws);
    // Without a course there is nothing to compute.
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    ws.click_empty();
    let id = ws.current_study().unwrap();
    ws.click(item(id), false);
    assert!(ws.run("ana_edit"));
    ws.press("f_ana_table_file");
    let Some(FileRequest::Text { field, .. }) = ws.take_file_request() else {
        panic!("no file is asked for")
    };
    assert_eq!(field, TABLE);
    let course = "s,m/s\n0,0\n15,15\n75,15\n85,5\n105,5\n110,0\n130,0\n";
    ws.text_file(field, "course.csv", course);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let near = |id: &str, known: f64, part: f64| {
        let own = v.numbers[id][0];
        assert!((own / known - 1.0).abs() < part, "{id}: {own}, not {known}");
    };
    near("way", 1.225e6, 1e-9);
    near("battery_each", 10.020_33, 1e-6);
    near("coasts", 2.213_200_5e6, 1e-6);
    near("coasts_time", 196.585_615, 1e-6);
    assert_eq!(v.tables["goes"].len(), 8);

    change(&mut ws, "f_ana_veh_most_power", FieldValue::Number(2e4));
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
}
