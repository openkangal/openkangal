// SPDX-License-Identifier: AGPL-3.0-or-later
//! The product of the mesh files, read back by a reader that knows only what
//! the standard says: points are rows, multiplied by the matrix from the left.

use super::super::super::assembly::tests::{corners, sample, volume, PINS};
use super::*;
use crate::export::Format;
use glam::DVec4;
use std::collections::HashMap;

/// What `name` says in the element `tag`.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let from = format!(" {name}=\"");
    let at = tag.find(&from)? + from.len();
    Some(&tag[at..at + tag[at..].find('"')?])
}

fn numbers_of<const N: usize>(tag: &str, names: [&str; N]) -> [f64; N] {
    names.map(|n| attribute(tag, n).unwrap().parse().unwrap())
}

/// The file's matrix, whose rows are the threes of numbers and whose last
/// column is 0 0 0 1.
fn matrix(tag: &str) -> [DVec4; 4] {
    let Some(text) = attribute(tag, "transform") else {
        return [DVec4::X, DVec4::Y, DVec4::Z, DVec4::W];
    };
    let v: Vec<f64> = text.split(' ').map(|n| n.parse().unwrap()).collect();
    assert_eq!(v.len(), 12);
    let last = [0.0, 0.0, 0.0, 1.0];
    std::array::from_fn(|r| DVec4::new(v[3 * r], v[3 * r + 1], v[3 * r + 2], last[r]))
}

/// The row `p` times the matrix `m`.
fn times(p: DVec4, m: &[DVec4; 4]) -> DVec4 {
    m[0] * p.x + m[1] * p.y + m[2] * p.z + m[3] * p.w
}

#[derive(Default)]
struct Object {
    points: Vec<DVec4>,
    tris: Vec<[usize; 3]>,
    parts: Vec<(String, [DVec4; 4])>,
}

fn walk(
    objects: &HashMap<String, Object>,
    id: &str,
    m: [DVec4; 4],
    out: &mut Vec<Vec<[DVec3; 3]>>,
) {
    let o = &objects[id];
    if !o.tris.is_empty() {
        let at = |k: usize| times(o.points[k], &m).truncate();
        out.push(o.tris.iter().map(|t| t.map(at)).collect());
    }
    for (child, own) in &o.parts {
        walk(objects, child, own.map(|row| times(row, &m)), out);
    }
}

/// The objects of the file and the triangles of each body it builds.
fn read(xml: &str) -> (usize, Vec<Vec<[DVec3; 3]>>) {
    let mut objects: HashMap<String, Object> = HashMap::new();
    let mut last = String::new();
    let mut built = Vec::new();
    for tag in xml.split('<').skip(1) {
        let kind = tag.split([' ', '>', '/']).next().unwrap();
        match kind {
            "object" => {
                last = attribute(tag, "id").unwrap().to_owned();
                // None of components has a colour.
                let next = &xml[xml.find(tag).unwrap() + tag.len()..];
                assert!(!(next.starts_with("<components") && tag.contains(" pid=")));
                assert!(objects.insert(last.clone(), Object::default()).is_none());
            }
            "vertex" => {
                let [x, y, z] = numbers_of(tag, ["x", "y", "z"]);
                let o = objects.get_mut(&last).unwrap();
                o.points.push(DVec4::new(x, y, z, 1.0));
            }
            "triangle" => {
                let t = numbers_of(tag, ["v1", "v2", "v3"]).map(|v| v as usize);
                objects.get_mut(&last).unwrap().tris.push(t);
            }
            "component" => {
                let id = attribute(tag, "objectid").unwrap().to_owned();
                // It stands in the file already.
                assert!(objects.contains_key(&id) && id != last);
                let part = (id, matrix(tag));
                objects.get_mut(&last).unwrap().parts.push(part);
            }
            "item" => {
                let id = attribute(tag, "objectid").unwrap();
                walk(&objects, id, matrix(tag), &mut built);
            }
            _ => {}
        }
    }
    (objects.len(), built)
}

#[test]
fn a_product_read_back_has_each_part_once_and_every_body_in_place() {
    let xml = model_xml(&sample(), &ExportSettings::new(Format::ThreeMf)).unwrap();
    let (objects, bodies) = read(&xml);
    assert_eq!((objects, bodies.len()), (4, 5));
    let all: Vec<_> = bodies.iter().flatten().copied().collect();
    assert!((volume(&all) - 63_000.0).abs() < 1e-5);
    for (k, want) in [(1, PINS[0]), (4, PINS[1])] {
        let (lo, hi) = corners(&bodies[k]);
        assert!(lo.distance(want[0]) < 2e-6, "{lo}");
        assert!(hi.distance(want[1]) < 2e-6, "{hi}");
    }
    assert!(xml.contains("name=\"Pin\" partnumber=\"Pin\""));
}

#[test]
fn the_item_carries_scale_ground_and_the_way_to_positive_places() {
    let mut whole = sample();
    // The first child is the plate: now left of the origin.
    whole.products[0].children[0].placement.translation = DVec3::new(-50.0, 0.0, 0.0);
    let mut set = ExportSettings::new(Format::ThreeMf);
    let of = |set: &ExportSettings| {
        let (_, bodies) = read(&model_xml(&whole, set).unwrap());
        let all: Vec<_> = bodies.into_iter().flatten().collect();
        (corners(&all), volume(&all))
    };
    let ((lo, hi), v) = of(&set);
    assert!(
        lo.length() < 1e-9 && (hi.x - 304.951_905).abs() < 2e-6,
        "{lo} {hi}"
    );
    assert!((v - 63_000.0).abs() < 1e-5);
    set.scale = 2.0;
    set.grounded = true;
    set.y_up = true;
    let ((lo, hi), v) = of(&set);
    // Standing on the ground plane of the file, whose height is y now.
    assert!(lo.y.abs() < 1e-9 && (hi.y - 80.0).abs() < 1e-9, "{lo} {hi}");
    assert!((lo + hi).x.abs() < 1e-9 && (lo + hi).z.abs() < 1e-9);
    assert!((v - 8.0 * 63_000.0).abs() < 1e-4);
    // R11 R21 R31 come first.
    let row = numbers(DMat3::from_rotation_z(0.5), DVec3::ZERO);
    let row: Vec<f64> = row.split(' ').map(|n| n.parse().unwrap()).collect();
    assert!((row[0] - 0.5f64.cos()).abs() < 1e-12 && (row[1] - 0.5f64.sin()).abs() < 1e-12);
}
