// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the search and of fields and loads carried between meshes, each
//! against a closed form or a hand calculation.

use kangal_field::{
    element_volumes,
    generate::{box_tet4, linspace},
    node_volumes, ElementSearch, FieldInfo, FieldKind, FieldLocation, FieldMap, FieldSeries,
    LoadMap, MapError, MapOptions, Mesh, Outside, Precision, Step, StepKind,
};
use FieldKind::{Scalar, Vector};
use FieldLocation::{Element, Node};

const UNIT: [f64; 2] = [0.0, 1.0];

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} is not {b} within {tol}");
}

fn at_nodes(m: &Mesh, f: impl Fn([f64; 3]) -> f64) -> Vec<f64> {
    m.nodes.iter().map(|&p| f(p)).collect()
}

/// A 10 x 6 x 4 box with uneven cells.
fn source() -> Mesh {
    box_tet4(
        &[0.0, 1.0, 3.5, 4.0, 7.0, 10.0],
        &[0.0, 2.5, 3.0, 6.0],
        &[0.0, 1.2, 4.0],
    )
}

/// A smaller box inside [`source`], turned by ten degrees, other cells.
fn target() -> Mesh {
    let mut m = box_tet4(
        &linspace(-4.0, 4.0, 4),
        &linspace(-2.0, 2.0, 3),
        &linspace(0.3, 3.7, 2),
    );
    let (s, c) = 10f64.to_radians().sin_cos();
    m.map_nodes(|p| [5.0 + c * p[0] - s * p[1], 3.0 + s * p[0] + c * p[1], p[2]]);
    m
}

fn centroid(m: &Mesh, e: usize) -> [f64; 3] {
    let c = m.blocks[0].element(e);
    std::array::from_fn(|k| (0..4).map(|i| m.nodes[c[i] as usize][k]).sum::<f64>() / 4.0)
}

#[test]
fn linear_field_is_exact_on_linear_elements() {
    let (s, t) = (source(), target());
    let f = |p: [f64; 3]| {
        [
            1.0 + 2.0 * p[0] - p[1] + 0.5 * p[2],
            -3.0 + p[2],
            4.0 * p[1] - p[0],
        ]
    };
    let values: Vec<f64> = s.nodes.iter().flat_map(|&p| f(p)).collect();
    let options = MapOptions::new(0.0);

    let map = FieldMap::new(&s, Node, &t, Node, &options).unwrap();
    assert_eq!(map.points().points, t.nodes.len());
    assert_eq!(map.points().inside, t.nodes.len());
    let got = map.apply(Vector, &values).unwrap().complete().unwrap();
    for (item, &p) in got.chunks_exact(3).zip(&t.nodes) {
        (0..3).for_each(|k| near(item[k], f(p)[k], 1e-12));
    }

    // The mean of a linear function is its value at the centroid.
    let map = FieldMap::new(&s, Node, &t, Element, &options).unwrap();
    let got = map.apply(Vector, &values).unwrap().complete().unwrap();
    for (e, item) in got.chunks_exact(3).enumerate() {
        let want = f(centroid(&t, e));
        (0..3).for_each(|k| near(item[k], want[k], 1e-12));
    }
}

#[test]
fn quadratic_field_is_exact_on_parabolic_elements() {
    let (s, t) = (source().to_tet10(), target().to_tet10());
    let f = |p: [f64; 3]| {
        p[0] * p[0] - 2.0 * p[0] * p[1] + p[1] * p[2] + 3.0 * p[2] * p[2] - p[0] + 4.0
    };
    let values = at_nodes(&s, f);
    let options = MapOptions::new(0.0);
    let map = FieldMap::new(&s, Node, &t, Node, &options).unwrap();
    let got = map.apply(Scalar, &values).unwrap().complete().unwrap();
    for (v, &p) in got.iter().zip(&t.nodes) {
        near(*v, f(p), 1e-10);
    }

    // Mean of a quadratic function over a straight tetrahedron: -1/20 of each
    // corner value and 1/5 of each middle value.
    let map = FieldMap::new(&s, Node, &t, Element, &options).unwrap();
    let got = map.apply(Scalar, &values).unwrap().complete().unwrap();
    for (e, v) in got.iter().enumerate() {
        let c = t.blocks[0].element(e);
        let at = |i: usize| f(t.nodes[c[i] as usize]);
        let want = 0.2 * (4..10).map(at).sum::<f64>() - 0.05 * (0..4).map(at).sum::<f64>();
        near(*v, want, 1e-10);
    }
}

#[test]
fn totals_are_volume_integrals() {
    let s = box_tet4(&[0.0, 0.7, 2.0], &UNIT, &UNIT).to_tet10();
    let t = box_tet4(&linspace(0.0, 2.0, 3), &UNIT, &[0.0, 0.4, 1.0]).to_tet10();
    let map = FieldMap::new(&s, Node, &t, Node, &MapOptions::new(0.0)).unwrap();
    let mapped = map.apply(Scalar, &at_nodes(&s, |p| p[0] * p[0])).unwrap();
    let totals = mapped.report.totals.unwrap();
    near(totals.source[0], 8.0 / 3.0, 1e-12);
    near(totals.target[0], 8.0 / 3.0, 1e-12);
    assert!(totals.relative_change() < 1e-12);
}

/// A 4 x 3 x 2 box bent by `x + 0.05 y²`: curved elements, volume unchanged.
fn bent() -> Mesh {
    let mut m = box_tet4(
        &linspace(0.0, 4.0, 4),
        &linspace(0.0, 3.0, 2),
        &linspace(0.0, 2.0, 2),
    )
    .to_tet10();
    m.map_nodes(|p| [p[0] + 0.05 * p[1] * p[1], p[1], p[2]]);
    m
}

#[test]
fn curved_elements_have_the_right_integrals() {
    let m = bent();
    near(element_volumes(&m).iter().sum(), 24.0, 1e-11);
    let share = node_volumes(&m);
    near(share.iter().sum(), 24.0, 1e-11);
    // Integral of x over the bent box: 48 + 0.05 * 9 * 4 * 2.
    let moment: f64 = share.iter().zip(&m.nodes).map(|(w, p)| w * p[0]).sum();
    near(moment, 51.6, 1e-10);
}

#[test]
fn linear_field_is_exact_on_curved_elements() {
    let s = bent();
    let t = box_tet4(
        &linspace(1.0, 3.5, 5),
        &linspace(0.3, 2.7, 4),
        &linspace(0.2, 1.9, 3),
    );
    let f = |p: [f64; 3]| 7.0 - 2.0 * p[0] + p[1] + 3.0 * p[2];
    let map = FieldMap::new(&s, Node, &t, Node, &MapOptions::new(0.0)).unwrap();
    assert_eq!(map.points().inside, t.nodes.len());
    let got = map.apply(Scalar, &at_nodes(&s, f)).unwrap();
    for (v, &p) in got.values.iter().zip(&t.nodes) {
        near(*v, f(p), 1e-9);
    }
}

#[test]
fn nearest_point_of_a_box() {
    for m in [source(), source().to_tet10()] {
        let search = ElementSearch::new(&m).unwrap();
        for x in linspace(-3.0, 13.0, 7) {
            for y in linspace(-2.0, 9.0, 6) {
                for z in linspace(-1.0, 5.5, 5) {
                    let gap = [
                        x - x.clamp(0.0, 10.0),
                        y - y.clamp(0.0, 6.0),
                        z - z.clamp(0.0, 4.0),
                    ];
                    let want = gap.iter().map(|g| g * g).sum::<f64>().sqrt();
                    let place = search.locate([x, y, z]).unwrap();
                    near(place.distance, want, 1e-9);
                    let foot = search.weights(&place).fold([0.0; 3], |mut q, (n, w)| {
                        (0..3).for_each(|k| q[k] += w * m.nodes[n as usize][k]);
                        q
                    });
                    near(foot[0], x - gap[0], 1e-6);
                    near(foot[1], y - gap[1], 1e-6);
                    near(foot[2], z - gap[2], 1e-6);
                }
            }
        }
    }
}

#[test]
fn points_outside_follow_the_stated_rule() {
    let s = box_tet4(&[0.0, 0.5, 1.0], &UNIT, &UNIT);
    let t = box_tet4(&[0.0, 1.0, 1.5], &UNIT, &UNIT);
    let values = at_nodes(&s, |p| 10.0 * p[0]);
    let far: Vec<u32> = (0..t.nodes.len() as u32)
        .filter(|&n| t.nodes[n as usize][0] == 1.5)
        .collect();
    let run = |options: &MapOptions| {
        FieldMap::new(&s, Node, &t, Node, options)
            .unwrap()
            .apply(Scalar, &values)
            .unwrap()
    };

    let mapped = run(&MapOptions::new(0.1));
    let points = &mapped.report.points;
    assert_eq!((points.inside, points.nearest, points.beyond), (8, 0, 4));
    assert_eq!(points.outside, far);
    near(points.largest_distance, 0.5, 1e-12);
    assert_eq!(points.largest_used_distance, 0.0);
    assert!(mapped.report.totals.is_none());
    assert!(far.iter().all(|&n| mapped.values[n as usize].is_nan()));
    assert!(matches!(
        mapped.complete(),
        Err(MapError::Outside { count: 4, .. })
    ));

    // Within the tolerance: the value of the nearest point, not extended.
    let mapped = run(&MapOptions::new(0.6));
    assert_eq!(mapped.report.points.nearest, 4);
    near(mapped.report.points.largest_used_distance, 0.5, 1e-12);
    let got = mapped.complete().unwrap();
    far.iter().for_each(|&n| near(got[n as usize], 10.0, 1e-12));

    let mapped = run(&MapOptions {
        outside: Outside::Value(-1.0),
        ..MapOptions::new(0.1)
    });
    assert_eq!(mapped.report.points.outside, far);
    let got = mapped.complete().unwrap();
    assert!(far.iter().all(|&n| got[n as usize] == -1.0));
}

#[test]
fn a_density_keeps_its_total() {
    // Values 0, 0.25, 1 at x = 0, 0.5, 1: integral 0.0625 + 0.3125 = 0.375.
    // The single cell sees 0 and 1, integral 0.5: a quarter too much.
    let s = box_tet4(&[0.0, 0.5, 1.0], &UNIT, &UNIT);
    let t = box_tet4(&UNIT, &UNIT, &UNIT);
    let values = at_nodes(&s, |p| p[0] * p[0]);
    let mut options = MapOptions::new(0.0);
    let map = FieldMap::new(&s, Node, &t, Node, &options).unwrap();
    match map.apply_keeping_total(Scalar, &values) {
        Err(MapError::CorrectionTooLarge {
            component: 0,
            needed,
            ..
        }) => near(needed, 0.25, 1e-12),
        other => panic!("{other:?}"),
    }
    options.max_correction = 0.3;
    let map = FieldMap::new(&s, Node, &t, Node, &options).unwrap();
    let mapped = map.apply_keeping_total(Scalar, &values).unwrap();
    near(mapped.report.correction[0], -0.25, 1e-12);
    let totals = mapped.report.totals.as_ref().unwrap();
    near(totals.source[0], 0.375, 1e-12);
    near(totals.target[0], 0.375, 1e-12);
    for (v, p) in mapped.values.iter().zip(&t.nodes) {
        near(*v, 0.75 * p[0], 1e-12);
    }
}

#[test]
fn heat_of_one_region_reaches_a_larger_mesh() {
    let s = box_tet4(&linspace(0.0, 1.0, 3), &UNIT, &UNIT);
    let t = box_tet4(&linspace(0.0, 2.0, 5), &linspace(0.0, 1.0, 2), &UNIT);
    let options = MapOptions {
        outside: Outside::Value(0.0),
        max_correction: 1.0,
        ..MapOptions::new(0.0)
    };
    let map = FieldMap::new(&s, Element, &t, Element, &options).unwrap();
    let mapped = map
        .apply_keeping_total(Scalar, &vec![5.0; s.element_count()])
        .unwrap();
    // 5 W/mm³ over 1 mm³.
    let heat: f64 = mapped
        .values
        .iter()
        .zip(element_volumes(&t))
        .map(|(q, v)| q * v)
        .sum();
    near(heat, 5.0, 1e-12);
    for (e, q) in mapped.values.iter().enumerate() {
        if centroid(&t, e)[0] > 1.2 {
            assert_eq!(*q, 0.0);
        }
    }
}

#[test]
fn element_values_stay_in_their_elements() {
    let s = box_tet4(&[0.0, 1.0, 2.0], &UNIT, &UNIT);
    let t = box_tet4(&linspace(0.0, 2.0, 4), &UNIT, &linspace(0.0, 1.0, 3));
    let side = |x: f64| if x < 1.0 { 10.0 } else { 20.0 };
    let values: Vec<f64> = (0..s.element_count())
        .map(|e| side(centroid(&s, e)[0]))
        .collect();
    let options = MapOptions::new(0.0);
    let map = FieldMap::new(&s, Element, &t, Element, &options).unwrap();
    let got = map.apply(Scalar, &values).unwrap().complete().unwrap();
    for (e, v) in got.iter().enumerate() {
        near(*v, side(centroid(&t, e)[0]), 1e-12);
    }
    // On the common face a node takes the mean of the elements around it.
    let map = FieldMap::new(&s, Element, &t, Node, &options).unwrap();
    let got = map.apply(Scalar, &values).unwrap().complete().unwrap();
    for (v, p) in got.iter().zip(&t.nodes) {
        if p[0] == 1.0 {
            assert!(*v > 10.0 && *v < 20.0);
        } else {
            near(*v, side(p[0]), 1e-12);
        }
    }
}

#[test]
fn loads_keep_total_and_moment() {
    let (s, t) = (target(), source());
    let loads: Vec<f64> = (0..s.nodes.len())
        .flat_map(|i| [i as f64, 7.0 - 2.0 * i as f64, 1.0])
        .collect();
    let moment = |nodes: &[[f64; 3]], f: &[f64]| {
        nodes
            .iter()
            .zip(f.chunks_exact(3))
            .fold([0.0; 3], |mut m, (p, f)| {
                for k in 0..3 {
                    let (a, b) = ((k + 1) % 3, (k + 2) % 3);
                    m[k] += p[a] * f[b] - p[b] * f[a];
                }
                m
            })
    };
    for t in [t.clone(), t.to_tet10()] {
        let mapped = LoadMap::new(&s.nodes, &t, 0.0)
            .unwrap()
            .apply(Vector, &loads)
            .unwrap();
        let totals = mapped.report.totals.as_ref().unwrap();
        near(totals.target[2], s.nodes.len() as f64, 1e-9);
        assert!(totals.relative_change() < 1e-12);
        let (want, got) = (
            moment(&s.nodes, &loads),
            moment(&t.nodes, &mapped.complete().unwrap()),
        );
        (0..3).for_each(|k| near(got[k], want[k], 1e-7));
    }
}

#[test]
fn a_load_beyond_the_tolerance_is_reported_as_lost() {
    let t = source();
    let points = [[5.0, 3.0, 2.0], [5.0, 3.0, 4.01], [5.0, 3.0, 9.0]];
    let map = LoadMap::new(&points, &t, 0.02).unwrap();
    // No load on the far point: nothing is lost.
    let mapped = map.apply(Scalar, &[2.0, 3.0, 0.0]).unwrap();
    assert_eq!(mapped.report.points.nearest, 1);
    near(mapped.report.points.largest_used_distance, 0.01, 1e-9);
    near(mapped.complete().unwrap().iter().sum(), 5.0, 1e-12);

    let mapped = map.apply(Scalar, &[2.0, 3.0, 4.0]).unwrap();
    assert_eq!(mapped.report.points.outside, vec![2]);
    near(
        mapped.report.totals.as_ref().unwrap().change()[0],
        -4.0,
        1e-12,
    );
    match mapped.complete() {
        Err(MapError::Outside {
            count: 1,
            largest_distance,
        }) => near(largest_distance, 5.0, 1e-9),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_series_is_mapped_step_by_step() {
    let (s, t) = (source(), target());
    let info = FieldInfo {
        name: "temperature".into(),
        unit: "K".into(),
        location: Node,
        kind: Scalar,
    };
    let mut series = FieldSeries::new(
        info.clone(),
        StepKind::Time,
        s.nodes.len(),
        Precision::Double,
    );
    for time in [0.0, 2.0, 5.0] {
        series
            .push(Step::new(time, ""), &at_nodes(&s, |p| 293.0 + time * p[0]))
            .unwrap();
    }
    let map = FieldMap::new(&s, Node, &t, Node, &MapOptions::new(0.0)).unwrap();
    let (out, reports) = map.apply_series(&series).unwrap();
    assert_eq!(out.info(), &info);
    assert_eq!(out.steps(), series.steps());
    assert_eq!(reports.len(), 3);
    for (i, p) in t.nodes.iter().enumerate() {
        near(out.value(2, i, 0), 293.0 + 5.0 * p[0], 1e-10);
    }
}

#[test]
fn wrong_input_is_refused_by_name() {
    let s = source();
    let options = MapOptions::new(0.0);
    let map = FieldMap::new(&s, Node, &s, Node, &options).unwrap();
    assert!(matches!(
        map.apply(Scalar, &[1.0]),
        Err(MapError::WrongSize { got: 1, .. })
    ));
    let mut values = vec![1.0; s.nodes.len()];
    values[4] = f64::NAN;
    assert_eq!(
        map.apply(Scalar, &values).unwrap_err(),
        MapError::NotFinite { index: 4 }
    );
    let mut two = s.clone();
    two.blocks.push(s.blocks[0].clone());
    assert_eq!(
        FieldMap::new(&s, Node, &two, Element, &options).err(),
        Some(MapError::SeveralBlocks)
    );
    assert!(matches!(
        FieldMap::new(&Mesh::default(), Node, &s, Node, &options),
        Err(MapError::Source(_))
    ));
    assert_eq!(
        FieldMap::new(&s, Node, &s, Node, &MapOptions::new(-1.0)).err(),
        Some(MapError::BadOption)
    );
}

/// Corners the right way round, edges bent so far that nothing is left.
#[test]
fn an_element_its_edges_fold_away_is_refused() {
    let mut folded = Mesh {
        nodes: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        ..Mesh::default()
    };
    folded.blocks.push(kangal_field::ElementBlock {
        ty: kangal_field::ElementType::Tet4,
        conn: vec![0, 1, 2, 3],
    });
    let mut folded = folded.to_tet10();
    for p in &mut folded.nodes[4..] {
        p[0] = -p[0];
    }
    let map = FieldMap::new(&source(), Node, &folded, Element, &MapOptions::new(9.0));
    let fault = kangal_field::MeshFault::NotPositive { element: 0 };
    assert_eq!(map.err(), Some(MapError::Target(fault)));
}

#[test]
fn a_change_that_is_no_number_does_not_pass_for_none() {
    let totals = |target: f64| kangal_field::Totals {
        source: vec![1.0, 1.0],
        target: vec![target, 1.0],
        scale: vec![1.0, 1.0],
    };
    assert_eq!(totals(1.0).relative_change(), 0.0);
    assert!(totals(f64::NAN).relative_change().is_nan());
}
