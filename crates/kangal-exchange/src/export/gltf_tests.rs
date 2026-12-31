// SPDX-License-Identifier: AGPL-3.0-or-later
//! The light copy read back: its parts, places, colours, box and volume.

use super::{write, GltfError};
use crate::export::step::{Body, Model, Occurrence, Product};
use crate::export::{mesh_of, Tolerance};
use glam::{DMat4, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::transform::Transform;
use serde_json::Value;

/// A file read back: its head and its data.
pub(crate) struct Read {
    pub head: Value,
    data: Vec<u8>,
}

fn word(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

impl Read {
    pub fn of(b: &[u8]) -> Read {
        assert_eq!(
            (&b[..4], word(b, 4), word(b, 8)),
            (&b"glTF"[..], 2, b.len())
        );
        let head = word(b, 12);
        assert_eq!((&b[16..20], head % 4), (&b"JSON"[..], 0));
        let at = 20 + head;
        assert_eq!((&b[at + 4..at + 8], word(b, at) % 4), (&b"BIN\0"[..], 0));
        let read = Read {
            head: serde_json::from_slice(&b[20..at]).unwrap(),
            data: b[at + 8..].to_vec(),
        };
        assert_eq!(read.head["buffers"][0]["byteLength"], read.data.len());
        read
    }

    fn start(&self, accessor: &Value) -> (usize, usize) {
        let a = &self.head["accessors"][accessor.as_u64().unwrap() as usize];
        let view = &self.head["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let at = |v: &Value| v["byteOffset"].as_u64().unwrap() as usize;
        (at(a) + at(view), a["count"].as_u64().unwrap() as usize)
    }

    fn vectors(&self, accessor: &Value) -> Vec<DVec3> {
        let (start, count) = self.start(accessor);
        let number = |at: usize| {
            f64::from(f32::from_le_bytes(
                self.data[at..at + 4].try_into().unwrap(),
            ))
        };
        (0..count)
            .map(|i| start + 12 * i)
            .map(|at| DVec3::new(number(at), number(at + 4), number(at + 8)))
            .collect()
    }

    /// The triangles as the scene has them, metres and Y up.
    fn triangles(&self) -> Vec<[DVec3; 3]> {
        let top = self.head["scenes"][0]["nodes"][0].as_u64().unwrap();
        let mut out = Vec::new();
        self.walk(top as usize, DMat4::IDENTITY, &mut out);
        out
    }

    fn walk(&self, node: usize, above: DMat4, out: &mut Vec<[DVec3; 3]>) {
        let n = &self.head["nodes"][node];
        let numbers = |v: &Value| -> Vec<f64> {
            let list = v.as_array().into_iter().flatten();
            list.map(|x| x.as_f64().unwrap()).collect()
        };
        let mut here = above;
        if let [x, y, z, w] = numbers(&n["rotation"])[..] {
            here *= DMat4::from_quat(glam::DQuat::from_xyzw(x, y, z, w));
        }
        if let Ok(m) = <[f64; 16]>::try_from(numbers(&n["matrix"])) {
            here *= DMat4::from_cols_array(&m);
        }
        if let Some(mesh) = n["mesh"].as_u64() {
            for p in self.head["meshes"][mesh as usize]["primitives"]
                .as_array()
                .unwrap()
            {
                let at = self.vectors(&p["attributes"]["POSITION"]);
                let normals = self.vectors(&p["attributes"]["NORMAL"]);
                assert_eq!(at.len(), normals.len());
                assert!(normals.iter().all(|n| (n.length() - 1.0).abs() < 1e-6));
                let (start, count) = self.start(&p["indices"]);
                let index: Vec<usize> = (0..count)
                    .map(|i| word(&self.data, start + 4 * i))
                    .collect();
                for t in index.chunks(3) {
                    out.push([0, 1, 2].map(|k| here.transform_point3(at[t[k]])));
                }
            }
        }
        for c in n["children"].as_array().into_iter().flatten() {
            self.walk(c.as_u64().unwrap() as usize, here, out);
        }
    }

    fn volume(&self) -> f64 {
        let six = |t: &[DVec3; 3]| t[0].dot(t[1].cross(t[2]));
        self.triangles().iter().map(six).sum::<f64>() / 6.0
    }
}

fn plate(x: f64, y: f64, z: f64) -> Solid {
    crate::export::tests::block(x, y, z)
}

fn at(x: f64, y: f64, z: f64) -> Transform {
    Transform {
        translation: DVec3::new(x, y, z),
        ..Transform::identity()
    }
}

#[test]
fn a_part_used_a_hundred_times_is_written_once() {
    let body = Body {
        colour: Some([255, 0, 0]),
        face_colours: vec![(0, [0, 0, 255])],
        ..Body::of("Plate", plate(10.0, 20.0, 30.0))
    };
    let place = |i: usize| Occurrence {
        name: format!("Plate.{}", i + 1),
        product: 1,
        placement: at(100.0 * i as f64, 0.0, 0.0),
    };
    let model = Model {
        products: vec![
            Product {
                part_number: "Rack".into(),
                children: (0..100).map(place).collect(),
                ..Product::default()
            },
            Product {
                part_number: "P-1".into(),
                bodies: vec![body],
                ..Product::default()
            },
        ],
    };
    let written = write(&model, Tolerance::default()).unwrap();
    assert!(written.skipped.is_empty() && written.coarser.is_empty());
    let read = Read::of(&written.bytes);
    let head = &read.head;
    assert_eq!(head["asset"]["version"], "2.0");
    assert_eq!(head["meshes"].as_array().unwrap().len(), 1);
    let nodes = head["nodes"].as_array().unwrap();
    let placed: Vec<&Value> = nodes.iter().filter(|n| n["mesh"].is_u64()).collect();
    assert_eq!(placed.len(), 100);
    assert_eq!(placed[1]["name"], "Plate.2");
    assert_eq!(placed[1]["extras"]["partNumber"], "P-1");
    // Red, and blue on one face.
    let colour = |i: usize| head["materials"][i]["pbrMetallicRoughness"]["baseColorFactor"].clone();
    assert_eq!(colour(0), serde_json::json!([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(colour(1), serde_json::json!([0.0, 0.0, 1.0, 1.0]));

    // Metres, Y up: the 30 mm height goes along y.
    let points: Vec<DVec3> = read.triangles().into_iter().flatten().collect();
    let lo = points.iter().copied().fold(DVec3::MAX, DVec3::min);
    let hi = points.iter().copied().fold(DVec3::MIN, DVec3::max);
    let size = hi - lo;
    assert!(
        (size - DVec3::new(9.91, 0.03, 0.02)).length() < 1e-6,
        "{size}"
    );
    assert!((read.volume() - 100.0 * 6000.0e-9).abs() < 1e-10);
    // The file is small: no more than a plate and a hundred places.
    assert!(written.bytes.len() < 40_000, "{}", written.bytes.len());
}

#[test]
fn a_round_part_keeps_its_volume_and_a_curve_is_left_out() {
    let solid = crate::export::tests::plate_with_hole();
    let want: f64 = (mesh_of(&solid, Tolerance::default()).tris.iter())
        .map(|t| t.p[0].dot(t.p[1].cross(t.p[2])))
        .sum::<f64>()
        / 6.0;
    let bodies = vec![
        Body::of("Plate", solid),
        Body::of("Nothing", Solid::default()),
    ];
    let model = Model::part("P-2", "with a hole", bodies);
    let written = write(&model, Tolerance::default()).unwrap();
    assert_eq!(written.skipped, ["Nothing"]);
    let got = Read::of(&written.bytes).volume() * 1e9;
    assert!((got - want).abs() < 1e-4 * want, "{got} {want}");
}

#[test]
fn a_model_that_is_none_is_refused() {
    let tol = Tolerance::default();
    assert_eq!(
        write(&Model::default(), tol).unwrap_err(),
        GltfError::BadModel
    );
    let empty = Model::part("P", "", Vec::new());
    assert_eq!(write(&empty, tol).unwrap_err(), GltfError::Empty);
    let mut own = Model::part("P", "", vec![Body::of("B", plate(1.0, 1.0, 1.0))]);
    own.products[0].children = vec![Occurrence {
        name: "P.1".into(),
        product: 0,
        placement: Transform::identity(),
    }];
    assert_eq!(write(&own, tol).unwrap_err(), GltfError::Cycle);
}
