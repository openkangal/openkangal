// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines of equal height, on a surface and on a mesh from a file
//! (docs/design/judge-skins.md, "Heights").

use crate::command::FieldValue;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use crate::test_support::cube;

fn lines(s: &Session) -> usize {
    match s.dialog_row("f_sk_light_lines").map(|f| f.value) {
        Some(FieldValue::Count(n)) => n,
        other => panic!("{other:?}"),
    }
}

/// Half a tube of radius 25 that lies, seen along Y: at the height h its line is
/// `√(625 − h²)` from the middle. Then the unit cube out of a file.
#[test]
fn a_roof_and_a_scan_have_lines_of_equal_height() {
    let mut s = Session::new();
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(25.0, 0.0),
        end: v(-25.0, 0.0),
    };
    let tube = wall(&mut s, "xy plane", &[arc], 30.0);
    assert!(s.run("gsd_height_lines"));
    s.click(tube, false);
    into_box(&mut s, "f_sk_way");
    let zx = id_of(&s, "zx plane");
    s.click(zx, false);
    assert_eq!(lines(&s), 2, "10 and 20");
    let shown = s.overlay();
    let mut labels: Vec<_> = shown.labels.iter().map(|l| l.1.as_str()).collect();
    labels.sort_unstable();
    assert_eq!(labels, ["10", "20"]);
    assert!(!shown.coloured.is_empty());
    for (ends, _) in &shown.coloured {
        for p in ends {
            let own = 10.0 * (p.y / 10.0).round();
            near(p.y, own);
            assert!((p.x.abs() - (625.0 - own * own).sqrt()).abs() < 1e-6, "{p}");
        }
    }
    s.set_field("f_sk_spacing", FieldValue::Length(0.01));
    assert_eq!(
        s.dialog_row("f_sk_refused").map(|f| f.value),
        Some(FieldValue::Info("err_sk_too_many_lines"))
    );
    s.set_field("f_sk_spacing", FieldValue::Length(1.2));
    assert_eq!(lines(&s), 20);
    assert_eq!(s.overlay().labels.len(), 4, "6, 12, 18 and 24");
    s.set_field("f_an_keep", FieldValue::Bool(true));
    let kept = ok(&mut s);
    assert_eq!(s.cx.doc.feature(kept).unwrap().name, "Height Lines.1");
    round_trip(&mut s, kept);
    assert!(!s.overlay().coloured.is_empty(), "drawn without a dialog");

    let m = cube();
    let mut text = String::from("solid cube\n");
    for t in &m.triangles {
        text.push_str("facet normal 0 0 0\nouter loop\n");
        for &k in t {
            let p = m.vertices[k as usize];
            text.push_str(&format!("vertex {} {} {}\n", p.x, p.y, p.z));
        }
        text.push_str("endloop\nendfacet\n");
    }
    text.push_str("endsolid cube\n");
    let mut s = Session::new();
    assert!(s.import_file("cube.stl", text.as_bytes()));
    s.ok();
    // The new mesh is selected: the command would take it, and the click give it back.
    s.click_empty();
    let mesh = id_of(&s, "Mesh.1");
    assert!(s.run("gsd_height_lines"));
    s.click(mesh, false);
    s.set_field("f_sk_spacing", FieldValue::Length(0.3));
    let shown = s.overlay();
    assert_eq!(lines(&s), shown.labels.len());
    let at = |h: f64| {
        let its = shown
            .coloured
            .iter()
            .filter(|p| (p.0[0].z - h).abs() < 1e-6);
        its.map(|p| p.0[0].distance(p.0[1])).sum::<f64>()
    };
    near(at(0.3), 4.0);
    near(at(0.6), 4.0);
}
