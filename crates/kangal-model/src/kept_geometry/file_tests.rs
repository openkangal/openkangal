// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bytes of results: what comes back, what is refused.

use super::*;
use crate::body::{Detail, Failure, Word};
use crate::naming::{FaceName, Instance, Role, SubRef};
use crate::pattern::Placement;
use crate::reference::Resolved;
use crate::sketch::ElementId;
use crate::update::Step;
use glam::DVec3;
use kangal_kernel::boolean::subtract;
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::primitive::{make_box, make_cylinder};
use kangal_kernel::tess;
use kangal_kernel::transform::Transform;

fn names(solid: &kangal_kernel::brep::Solid, feature: u64) -> Vec<FaceName> {
    (0..solid.faces.len() as u32)
        .map(|k| {
            let role = if k % 2 == 0 { Role::Side } else { Role::Bend };
            FaceName::new(FeatureId(feature), role, ElementId(k), k / 3)
        })
        .collect()
}

/// A plate, the same with a bore, a failure, a pattern with a note, an axis
/// and a plane.
pub(super) fn results() -> Results {
    let plate = make_box(&Frame::WORLD, 60.0, 40.0, 8.0).unwrap();
    let at = Frame::new(DVec3::new(5.0, 5.0, -1.0), DVec3::Z, DVec3::X).unwrap();
    let tool = make_cylinder(&at, 4.0, 20.0).unwrap();
    let bored = subtract(&plate, &tool).unwrap().solid().unwrap().clone();
    let body = |solid: &kangal_kernel::brep::Solid, feature| {
        let mut b = Body::new(solid.clone(), names(solid, feature));
        let mut copied = b.faces[0];
        copied.instance = Some(Instance {
            of: FeatureId(3),
            number: 2,
        });
        b.merged = vec![(1, copied)];
        b.lone = vec![(SubRef::Edge(2), copied), (SubRef::Vertex(0), b.faces[1])];
        Arc::new(b)
    };
    let (first, second, tool) = (body(&plate, 7), body(&bored, 9), body(&tool, 9));
    let note = Failure {
        key: "warn_pat_left_out",
        detail: Some(Detail(vec![
            Word::Face {
                id: FeatureId(7),
                feature: "Pad.1".into(),
                role: Role::EndCap,
                element: 4,
                piece: 1,
                instance: Some((3, FeatureId(9), "Pocket.1".into())),
            },
            Word::Sep("; "),
            Word::Key("err_bool_result"),
        ])),
    };
    let solid = |tool, result, note, placed| Step::Solid {
        tool,
        result,
        note,
        placed,
    };
    let turned = Placement {
        source: Some(FeatureId(9)),
        number: 2,
        transform: Transform::rotation(DVec3::X, DVec3::ONE, 0.7).unwrap(),
        direct: true,
    };
    let steps = vec![
        solid(None, Ok(first), None, Vec::new()),
        solid(Some(tool), Ok(second.clone()), Some(note), vec![turned]),
        solid(
            None,
            Err(Failure::from("err_fillet_too_large")),
            None,
            Vec::new(),
        ),
        Step::Sketch(Ok(Plane::YZ), None, None),
        Step::Reference(Ok(Resolved::Line {
            start: DVec3::ZERO,
            end: DVec3::X,
        })),
        // Not finite: this one alone is left out.
        Step::Reference(Ok(Resolved::Point(DVec3::NAN))),
    ];
    let mesh = tess::tessellate(&second.solid);
    let form = Form::new(mesh, &second.solid.vertices);
    let shape = Shape::new(ShapeData {
        feature: FeatureId(5),
        solid: second.solid.clone(),
        mesh: form.mesh(),
        faces: second.faces.clone(),
        merged: second.merged.clone(),
        lone: second.lone.clone(),
        moved: None,
        index: form.index(),
        from: None,
    });
    Results {
        steps: steps
            .into_iter()
            .enumerate()
            .map(|(k, step)| KeptStep {
                key: Key(k as u128 + (1 << 100)),
                step,
                ms: 10.0 * k as f64,
                feature: (k != 3).then_some(FeatureId(k as u64)),
                earlier: k == 4,
            })
            .collect(),
        shapes: vec![(Key(1 + (1 << 100)), shape)],
        state: Some(77),
        odd: None,
    }
}

fn text(r: &KeptStep) -> String {
    let of = (r.feature, r.earlier);
    format!("{:?} {:?} {} {of:?}", r.key, r.step, r.ms)
}

#[test]
fn results_come_back_as_they_were() {
    let results = results();
    let bytes = encode(&results).unwrap();
    assert_eq!(bytes, encode(&results).unwrap(), "the same bytes again");
    let back = decode(&bytes).unwrap();
    let kept: Vec<String> = results.steps[..5].iter().map(text).collect();
    assert_eq!(back.steps.iter().map(text).collect::<Vec<_>>(), kept);
    assert_eq!(back.state, Some(77));
    let ((key, shape), (_, was)) = (&back.shapes[0], &results.shapes[0]);
    assert_eq!(key.0, 1 + (1 << 100));
    assert_eq!(shape.feature, was.feature);
    assert_eq!(shape.solid, was.solid);
    assert_eq!(format!("{:?}", *shape.mesh), format!("{:?}", *was.mesh));
    assert_eq!((&shape.faces, &shape.merged), (&was.faces, &was.merged));
}

/// Planes and axis systems are read as such only.
#[test]
fn axes_that_are_none_are_neither_kept_nor_read() {
    let skew = DVec3::new(0.6, 0.8, 0.0);
    let odd = Plane {
        y: skew,
        ..Plane::XY
    };
    let system = |y: DVec3| Resolved::Frame {
        origin: DVec3::ONE,
        x: DVec3::X,
        y,
        z: DVec3::Z,
    };
    let written = |step: Step| {
        let mut w = Writer::default();
        step::write(&mut w, &step, &|_| 0);
        w.finish()
    };
    let read = |bytes: &[u8]| step::read(&mut Reader::new(bytes), &[], false);
    for (good, bad) in [
        (Resolved::Plane(Plane::XY), Resolved::Plane(odd)),
        (system(DVec3::Y), system(skew)),
    ] {
        assert!(written(Step::Reference(Ok(bad))).is_none());
        let mut bytes = written(Step::Reference(Ok(good))).unwrap();
        assert!(read(&bytes).is_ok());
        // The first axis, after two kinds, a flag and the origin, twice as
        // long.
        let x = 3 + 24;
        bytes[x..x + 8].copy_from_slice(&2.0_f64.to_le_bytes());
        assert!(read(&bytes).is_err());
    }
    assert!(written(Step::Sketch(Ok(odd), None, None)).is_none());
}

#[test]
fn a_file_that_does_not_fit_is_refused() {
    let bytes = encode(&results()).unwrap();
    let why = |b: &[u8]| decode(b).err().unwrap();
    assert_eq!(why(b""), "not such a file");
    assert_eq!(why(b"KANGEOM\0"), "not such a file");
    for k in (8..bytes.len()).step_by(bytes.len() / 60) {
        assert_eq!(why(&bytes[..k]).len().min(1), 1, "cut at {k}");
        let mut b = bytes.clone();
        b[k] ^= 0x10;
        assert_eq!(why(&b), "damaged", "changed at {k}");
    }
    // Whole, but of another version: the sum is right.
    let signed = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut b = bytes[..bytes.len() - SUM].to_vec();
        change(&mut b);
        let sum = checksum(&b);
        b.extend(sum.to_le_bytes());
        b
    };
    assert!(decode(&signed(&|_| ())).is_ok());
    assert_eq!(why(&signed(&|b| b[8] = 9)), "written by another version");
    // Of another kernel: read, and known as such.
    let digit = |b: &mut Vec<u8>| b[13] = if b[13] == b'0' { b'1' } else { b'0' };
    let foreign = decode(&signed(&digit)).unwrap();
    assert!(foreign.steps.iter().all(|s| s.earlier));
    // Bytes that sum up but are nonsense: an error, never a panic.
    let mut refused = 0;
    for k in (46..bytes.len() - SUM).step_by(bytes.len() / 400 + 1) {
        let odd = signed(&|b| b[k] = b[k].wrapping_add(1 + (k % 200) as u8));
        refused += usize::from(decode(&odd).is_err());
    }
    assert!(refused > 5, "{refused}");
}

/// `bytes` with a right sum, every `from` in them made `to`, or the last one.
fn replaced(bytes: &[u8], from: DVec3, to: DVec3, last_only: bool) -> Vec<u8> {
    let of = |p: DVec3| p.to_array().map(f64::to_le_bytes).concat();
    let (from, to) = (of(from), of(to));
    let mut b = bytes[..bytes.len() - SUM].to_vec();
    let found: Vec<usize> = (0..b.len() - from.len())
        .filter(|&k| b[k..].starts_with(&from))
        .collect();
    let first = if last_only { found.len() - 1 } else { 0 };
    for &k in &found[first..] {
        b[k..k + to.len()].copy_from_slice(&to);
    }
    let sum = checksum(&b);
    b.extend(sum.to_le_bytes());
    b
}

/// A corner of the plate that is written with three numbers that are not 0.
fn corner(all: &Results) -> DVec3 {
    let Step::Solid { result: Ok(b), .. } = &all.steps[0].step else {
        panic!("the plate");
    };
    let mut corners = b.solid.vertices.iter().copied();
    corners
        .find(|p| p.to_array().iter().all(|x| *x != 0.0))
        .unwrap()
}

/// Anybody can write a file with a right sum: what rests on a body that does
/// not hold together is left out and said, the rest is used.
#[test]
fn a_body_that_does_not_hold_together_is_not_used() {
    let all = results();
    let at = corner(&all);
    let bytes = encode(&all).unwrap();
    assert_eq!(decode(&bytes).unwrap().odd, None);
    let odd = replaced(&bytes, at, at + DVec3::new(1.0, 2.0, 3.0), false);
    let back = decode(&odd).unwrap();
    assert!(back.odd.is_some());
    let keys: Vec<u128> = back.steps.iter().map(|s| s.key.0 - (1 << 100)).collect();
    assert_eq!(keys, [2, 3, 4], "neither the plate nor the bored one");
    assert!(back.shapes.is_empty());
    // Nor does the program keep one.
    let mut all = all;
    let Step::Solid { result: Ok(b), .. } = &mut all.steps[0].step else {
        panic!("the plate");
    };
    Arc::make_mut(b).solid.faces.pop();
    let back = decode(&encode(&all).unwrap()).unwrap();
    assert_eq!((back.steps.len(), back.odd), (4, None));
}

/// The picture of another body: the body is drawn anew.
#[test]
fn a_mesh_that_is_not_of_its_body_is_not_used() {
    let all = results();
    let bytes = encode(&all).unwrap();
    // The meshes are the last thing in the file.
    let at = corner(&all);
    let odd = replaced(&bytes, at, at + DVec3::new(50.0, 60.0, 70.0), true);
    let back = decode(&odd).unwrap();
    assert_eq!((back.steps.len(), back.odd), (5, None));
    assert!(back.shapes.is_empty());
}

/// What another program wrote comes back whole: only the kernel and the
/// keys differ.
#[test]
fn the_results_of_another_program_are_read() {
    let own = decode(&encode(&results()).unwrap()).unwrap();
    let foreign = decode(&of_another_program(&encode(&results()).unwrap()).unwrap()).unwrap();
    assert_eq!(foreign.state, own.state);
    assert_eq!(foreign.steps.len(), own.steps.len());
    for (a, b) in own.steps.iter().zip(&foreign.steps) {
        assert_ne!(a.key, b.key);
        assert_eq!(a.feature, b.feature);
        assert_eq!(format!("{:?}", a.step), format!("{:?}", b.step));
        assert!(b.earlier);
    }
    assert_eq!(foreign.shapes.len(), 1);
}
