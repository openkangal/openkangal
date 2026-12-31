// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillet Radii: the fillets of a part by radius (docs/design/small-detail.md,
//! "Radii").

use crate::command::FieldValue;
use crate::parts::*;
use crate::session::Session;

#[test]
fn each_radius_is_a_row_with_its_count_and_colour() {
    let mut s = Session::new();
    // A block with a step: six edges, 60 long, that do not touch.
    sketch_on(&mut s, "xy plane");
    let outline = [
        v2(0.0, 0.0),
        v2(40.0, 0.0),
        v2(40.0, 15.0),
        v2(20.0, 15.0),
        v2(20.0, 30.0),
        v2(0.0, 30.0),
    ];
    polygon(&mut s, &outline);
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 60.0);
    let at = |x: f64, y: f64| v3(x, y, 30.0);
    let small = [at(0.0, 0.0), at(40.0, 0.0), at(40.0, 15.0), at(20.0, 30.0)];
    fillet(&mut s, &small, 3.0).unwrap();
    fillet(&mut s, &[at(0.0, 30.0), at(20.0, 15.0)], 5.0).unwrap();
    let features = feature_count(&s);

    s.click_empty();
    run(&mut s, "fillet_radii");
    let rows = s.list_rows("f_fr_list");
    let rows: Vec<_> = rows.iter().filter_map(|r| r.text.as_deref()).collect();
    assert_eq!(rows, ["3\t4", "5\t2"]);
    let overlay = s.overlay();
    let texts: Vec<_> = overlay.labels.iter().map(|l| l.1.as_str()).collect();
    assert_eq!(texts, ["R 3", "R 5"]);
    let mut colours: Vec<_> = overlay.shaded.iter().map(|t| t.1[0]).collect();
    colours.sort_unstable();
    colours.dedup();
    assert_eq!(colours.len(), 2);

    // A row selects its fillets, a second click lets them go.
    let first = FieldValue::List {
        rows: 2,
        selected: Some(0),
    };
    s.set_field("f_fr_list", first);
    assert_eq!(s.cx.selection.len(), 4);
    s.set_field("f_fr_list", first);
    assert!(s.cx.selection.is_empty());
    s.cancel();
    assert_eq!(feature_count(&s), features);
}
