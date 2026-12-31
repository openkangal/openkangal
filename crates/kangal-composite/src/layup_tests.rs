// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::layup::{Group, Layup, Ply, Sequence};
use crate::table;
use crate::test_materials::{fabric, thin_carbon};
use crate::{CompositeError, Layer};

/// A shape here is a range along a beam.
type Range = [i32; 2];

fn beam() -> Layup<Range> {
    let ply = |n: usize, angle: f64, shape: Range| Ply {
        name: format!("P{n}"),
        layer: Layer::new(0, angle),
        rosette: None,
        shape,
    };
    let sequences = [(45.0, [0, 100]), (0.0, [0, 60]), (90.0, [0, 100])]
        .into_iter()
        .enumerate()
        .map(|(n, (a, s))| Sequence {
            plies: vec![ply(n + 1, a, s)],
        })
        .collect();
    Layup {
        groups: vec![Group {
            name: "Skin".into(),
            rosette: 0,
            sequences,
        }],
    }
}

#[test]
fn the_laminate_at_a_place() {
    let mut l = beam();
    l.mirror(0, true).unwrap();
    let at = |x: i32| l.at(|p| (p.shape[0]..=p.shape[1]).contains(&x)).0;
    assert_eq!(at(30).written(0), "[45/0/~90]s");
    assert_eq!(at(80).written(0), "[45/~90]s");
    assert!(at(200).layers.is_empty());
    let names: Vec<_> = l.plies().map(|(_, p)| p.name.as_str()).collect();
    assert_eq!(names, ["P1", "P2", "P3", "P2 (2)", "P1 (2)"]);
}

#[test]
fn order_and_names_change() {
    let mut l = beam();
    l.reorder(0, 0, 2).unwrap();
    assert_eq!(l.at(|_| true).0.written(0), "[0/90/45]");
    assert_eq!(
        l.reorder(0, 0, 3),
        Err(CompositeError::Reference("sequence"))
    );
    l.rename(&[[0, 0, 0], [0, 2, 0]], "{group}-{n} {angle}°")
        .unwrap();
    assert_eq!(l.ply([0, 2, 0]).unwrap().name, "Skin-3 45°");
    assert_eq!(l.ply([0, 1, 0]).unwrap().name, "P3");
    assert!(l.rename(&[[1, 0, 0]], "x").is_err());
    l.rename(&[[0, 0, 0], [0, 1, 0]], "Same").unwrap();
    assert_eq!(l.ply([0, 1, 0]).unwrap().name, "Same (2)");
}

#[test]
fn the_table_goes_out_and_in() {
    let materials = [thin_carbon(), fabric()];
    let mut l = beam();
    l.ply_mut([0, 1, 0]).unwrap().name = "cap; \"upper\"".into();
    l.ply_mut([0, 1, 0]).unwrap().layer.thickness = Some(0.2);
    let text = table::write(&l, &materials);
    assert_eq!(table::read(&text, &materials, &l, &[0, 0]).unwrap(), l);
    // Changed elsewhere: another order, material and one ply more.
    let edited = "group;sequence;ply;material;angle;thickness\r\n\
        Skin;1;P3;Fabric;0;\r\nSkin;2;P1;Carbon;-45,5;\r\nSkin;2;New;Carbon;0;0,3\r\n";
    let new = table::read(edited, &materials, &l, &[7, 8]).unwrap();
    assert_eq!(new.groups[0].sequences.len(), 2);
    let ply = |id| new.ply(id).unwrap();
    assert_eq!(
        (ply([0, 0, 0]).shape, ply([0, 0, 0]).layer.material),
        ([0, 100], 1)
    );
    assert_eq!(ply([0, 1, 0]).layer.angle, -45.5);
    assert_eq!(
        (ply([0, 1, 1]).shape, ply([0, 1, 1]).layer.thickness),
        ([7, 8], Some(0.3))
    );
    let wrong = table::read("Skin;1;P;Tin;0;", &materials, &l, &[0, 0]).unwrap_err();
    assert_eq!(
        wrong.to_string(),
        "line 1: the material \"Tin\" is not known"
    );
}

#[test]
fn it_is_kept_in_files() {
    let l = beam();
    let text = serde_json::to_string(&l).unwrap();
    assert_eq!(serde_json::from_str::<Layup<Range>>(&text).unwrap(), l);
    let m = fabric();
    let text = serde_json::to_string(&m).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::PlyMaterial>(&text).unwrap(),
        m
    );
}
