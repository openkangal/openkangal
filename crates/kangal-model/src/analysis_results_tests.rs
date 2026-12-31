// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results file written and read, and what a damaged one does.

use super::*;

fn fields(modes: usize) -> Fields {
    let node = |i: usize| DVec3::new(i as f64, 0.5 * i as f64, -1.0);
    let step = |k: usize| Step {
        at: 100.0 * k as f64,
        displacement: (0..4).map(|i| node(i) * 0.25 * (k + 1) as f64).collect(),
        ..Step::default()
    };
    let mut steps: Vec<Step> = (0..modes.max(1)).map(step).collect();
    if modes == 0 {
        steps[0].von_mises = vec![1.0, 2.0, 4.0, 8.0];
        steps[0].stress = vec![[1.0, 2.0, 3.0, -4.0, 5.0, 6.0]; 4];
    }
    Fields {
        skin: Arc::new(Skin {
            nodes: (0..4).map(node).collect(),
            triangles: vec![[0, 1, 2], [1, 3, 2]],
            parabolic: false,
            faces: vec![4, 7],
        }),
        steps,
    }
}

fn entries() -> Vec<Entry> {
    vec![
        (2, "a".into(), Arc::new(fields(0))),
        (7, "b".into(), Arc::new(fields(3))),
    ]
}

#[test]
fn what_is_written_is_read_with_its_steps_and_one_mesh() {
    let bytes = encode("doc", &entries());
    let back = decode(&bytes, "doc").unwrap();
    assert_eq!(back, entries());
    assert_eq!(back[1].2.steps.len(), 3);
    assert!(Arc::ptr_eq(&back[0].2.skin, &back[1].2.skin));
    let nothing: Vec<Entry> = Vec::new();
    assert_eq!(decode(&encode("doc", &nothing), "doc").unwrap(), nothing);
}

/// A state to go on from is given back byte by byte, also with volume meshes
/// or ways behind it.
#[test]
fn a_state_to_go_on_from_comes_back() {
    let mut all = entries();
    let going_on = |steps: usize, state: &[u8]| {
        Some(Arc::new(GoingOn {
            steps,
            stamp: "c".into(),
            state: state.to_vec(),
        }))
    };
    let own = Arc::get_mut(&mut all[0].2).unwrap();
    own.steps[0].going_on = going_on(2, &[1, 2, 3, 4, 5]);
    let own = Arc::get_mut(&mut all[1].2).unwrap();
    own.steps[2].going_on = going_on(3, &[9; 7]);
    own.steps[1].ways = vec![crate::analysis_fields::Way {
        points: vec![DVec3::X, DVec3::Y],
        colour: [1, 2, 3],
    }];
    assert_eq!(decode(&encode("doc", &all), "doc").unwrap(), all);
    assert_eq!(decode(&encode_whole("doc", &all), "doc").unwrap(), all);
}

/// Between two processes nothing is rounded.
#[test]
fn whole_numbers_keep_all_their_digits() {
    let mut third = fields(0);
    third.steps[0].von_mises = vec![1.0 / 3.0, 1e-300, 1e300, f64::INFINITY];
    let all: Vec<Entry> = vec![(2, "a".into(), Arc::new(third)), entries().remove(1)];
    assert_eq!(decode(&encode_whole("doc", &all), "doc").unwrap(), all);
    assert_ne!(decode(&encode("doc", &all), "doc").unwrap(), all);
}

/// Heat and fatigue cases have fields of their own, and the study after
/// them is read from its right place.
#[test]
fn every_field_of_a_step_comes_back() {
    let own = |k: f64| [1.0, 2.0, 3.0, 4.0].map(|v| v * k).to_vec();
    let mut heat = fields(2);
    for step in &mut heat.steps {
        step.displacement.clear();
        step.temperature = own(100.0);
        step.flux = vec![DVec3::new(0.5, -1.0, 2.0); 4];
    }
    let mut fatigue = fields(1);
    let step = &mut fatigue.steps[0];
    (step.life, step.damage) = (own(1024.0), own(0.25));
    step.fatigue_safety = own(0.5);
    step.plastic_strain = own(0.125);
    (step.creep_strain, step.contact_pressure) = (own(0.0625), own(16.0));
    step.worn_depth = own(0.25);
    step.reserve = own(1.5);
    step.free_strain = own(0.5);
    // The largest values of a shaken part: von Mises without components.
    let mut shaken = fields(1);
    shaken.steps[0].von_mises = own(8.0);
    let all = [heat, fatigue, shaken, fields(0)];
    let all = all.into_iter().zip(1..);
    let all: Vec<Entry> = all.map(|(f, id)| (id, "s".into(), Arc::new(f))).collect();
    assert_eq!(decode(&encode("doc", &all), "doc").unwrap(), all);
}

/// Of a part that breaks each moment has its own skin.
#[test]
fn hidden_triangles_come_back() {
    let mut broken = fields(2);
    broken.steps[1].hidden = vec![1];
    let all: Vec<Entry> = vec![(3, "s".into(), Arc::new(broken))];
    let back = decode(&encode("doc", &all), "doc").unwrap();
    assert_eq!(back, all);
    let f = &back[0].2;
    assert_eq!(f.skin_at(&f.steps[0]).triangles.len(), 2);
    let left = f.skin_at(&f.steps[1]);
    assert_eq!((&left.triangles, &left.faces), (&vec![[0, 1, 2]], &vec![4]));
    assert_eq!(rows(&[0, 1, 2, 5, 7, 8]), [[0, 3], [5, 1], [7, 2]]);
    assert_eq!(numbers(&[[0, 3], [5, 1]], 6), Ok(vec![0, 1, 2, 5]));
    // More than there are, and twice the same.
    assert!(numbers(&[[5, 2]], 6).is_err());
    assert!(numbers(&[[0, 3], [2, 1]], 6).is_err());
    assert!(numbers(&[[u32::MAX, u32::MAX]], 6).is_err());
}

/// They keep to their triangles when these are put together by face.
#[test]
fn hidden_triangles_are_sorted_with_the_skin() {
    let mut f = fields(1);
    f.steps[0].hidden = vec![0];
    let gone = f.skin.triangles[0];
    f.sort_by_face(&[vec![9, 2]]);
    assert_eq!(f.steps[0].hidden, [1]);
    assert_eq!(f.skin.triangles[1], gone);
}

#[test]
fn a_file_that_cannot_be_trusted_is_refused_whole() {
    let bytes = encode("doc", &entries());
    assert_eq!(decode(&bytes, "other"), Err("of another document"));
    // Cut short anywhere, or with any byte changed.
    for n in 0..bytes.len() {
        assert!(decode(&bytes[..n], "doc").is_err(), "cut at {n}");
        let mut changed = bytes.clone();
        changed[n] ^= 0x10;
        assert!(decode(&changed, "doc").is_err(), "changed at {n}");
    }
    let mut newer = bytes.clone();
    newer[8] = VERSION as u8 + 1;
    assert_eq!(decode(&newer, "doc"), Err("written by a newer version"));
}

#[test]
fn lengths_that_are_not_there_make_nothing() {
    // A header that promises more than the file has, with a right checksum.
    let header = br#"{"document":"doc","meshes":[{"nodes":4000000000000000000,"triangles":1,"parabolic":false}],"studies":[]}"#;
    let mut bytes = MAGIC.to_vec();
    bytes.extend(VERSION.to_le_bytes());
    bytes.extend((header.len() as u32).to_le_bytes());
    bytes.extend(header);
    let sum = checksum(&bytes);
    bytes.extend(sum.to_le_bytes());
    assert_eq!(decode(&bytes, "doc"), Err("too short"));
}

#[test]
fn the_file_stands_beside_its_document() {
    assert_eq!(location("C:/a/Arm.kanalysis"), "C:/a/Arm.kresults");
    assert_eq!(location("Arm.v2"), "Arm.v2.kresults");
}

/// Two cases that pull and push alike leave no stress when added, though
/// each has the same von Mises stress; and one twice is twice as much.
#[test]
fn stresses_are_added_before_von_mises_is_worked_out() {
    use crate::analysis_fields::combine;
    let one = fields(0);
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
    let none = combine(&[(1.0, &one), (-1.0, &one)]).unwrap();
    assert!(none.steps[0].von_mises.iter().all(|v| v.abs() < 1e-9));
    assert!(none.steps[0].displacement.iter().all(|d| d.length() < 1e-9));
    let twice = combine(&[(0.5, &one), (1.5, &one)]).unwrap();
    let s = one.steps[0].stress[2];
    let of = |s: [f64; 6]| {
        let shear: f64 = s[3..].iter().map(|v| v * v).sum();
        let d = [s[0] - s[1], s[1] - s[2], s[2] - s[0]].map(|v| v * v);
        (d.iter().sum::<f64>() / 2.0 + 3.0 * shear).sqrt()
    };
    near(twice.steps[0].von_mises[2], 2.0 * of(s));
    near(
        twice.steps[0].displacement[3].x,
        2.0 * one.steps[0].displacement[3].x,
    );
    // Another mesh, or a shape without stresses, does not add up.
    let mut other = fields(0);
    Arc::make_mut(&mut other.skin).nodes[0].x += 1.0;
    assert_eq!(combine(&[(1.0, &one), (1.0, &other)]), None);
    assert_eq!(combine(&[(1.0, &fields(1))]), None);
    assert_eq!(combine(&[]), None);
}

/// Of a heat case and of a fatigue case, too.
#[test]
fn every_array_of_a_step_is_written_and_read() {
    let mut all = fields(0);
    let numbers = |by: f64| (0..4).map(|i| by * f64::from(i)).collect::<Vec<f64>>();
    let step = &mut all.steps[0];
    step.temperature = numbers(100.0);
    step.flux = numbers(2.0).into_iter().map(DVec3::splat).collect();
    step.voltage = numbers(0.5);
    step.current = numbers(8.0).into_iter().map(DVec3::splat).collect();
    step.life = numbers(1024.0);
    step.damage = numbers(0.25);
    step.fatigue_safety = numbers(1.5);
    let mut heat = all.clone();
    heat.steps[0] = Step {
        temperature: numbers(3.0),
        ..Step::default()
    };
    let written = vec![
        (2, "a".into(), Arc::new(all)),
        (7, "b".into(), Arc::new(heat)),
    ];
    assert_eq!(decode(&encode("doc", &written), "doc").unwrap(), written);
}

#[test]
fn a_file_of_no_version_is_refused() {
    let mut bytes = encode("doc", &entries());
    bytes[8] = 0;
    let end = bytes.len() - SUM;
    let sum = checksum(&bytes[..end]);
    bytes[end..].copy_from_slice(&sum.to_le_bytes());
    assert_eq!(decode(&bytes, "doc"), Err("of no version"));
}
