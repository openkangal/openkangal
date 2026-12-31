// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the grid files: what is written against the format description,
//! and the way there and back.

use kangal_field::exchange::{
    read_collection, read_vtu, write_series, write_vtu, ExchangeError, NamedField, VtuEncoding,
    VtuOptions,
};
use kangal_field::{
    generate::box_tet4, FieldInfo, FieldKind, FieldLocation, FieldSeries, Mesh, Precision, Step,
    StepKind,
};

const BOTH: [VtuEncoding; 2] = [VtuEncoding::Ascii, VtuEncoding::Raw];

fn options(encoding: VtuEncoding) -> VtuOptions {
    VtuOptions {
        encoding,
        sets: true,
    }
}

/// Numbers without a short form, over a wide range.
fn numbers(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| (i as f64 - 7.3).powi(3) / 3.0 * 10f64.powi((i % 9) as i32 * 4 - 16))
        .collect()
}

fn mesh() -> Mesh {
    let mut m = box_tet4(&[0.0, 0.1, 3.0], &[0.0, 2.0], &[0.0, 1.0 / 3.0]);
    m.element_sets
        .insert("body <1> & \"2\"".into(), vec![0, 3, 11]);
    m.element_sets.insert("nothing".into(), vec![]);
    m
}

fn with_fields(mut m: Mesh) -> Mesh {
    let (n, e) = (m.nodes.len(), m.element_count());
    m.set_field(
        "displacement",
        FieldLocation::Node,
        FieldKind::Vector,
        numbers(3 * n),
    )
    .unwrap();
    m.set_field(
        "strain",
        FieldLocation::Node,
        FieldKind::Tensor,
        numbers(6 * n),
    )
    .unwrap();
    m.set_field(
        "quality",
        FieldLocation::Element,
        FieldKind::Scalar,
        numbers(e),
    )
    .unwrap();
    m
}

fn assert_same(a: &Mesh, b: &Mesh) {
    assert_eq!(a.nodes, b.nodes);
    assert_eq!(a.blocks.len(), b.blocks.len());
    for (p, q) in a.blocks.iter().zip(&b.blocks) {
        assert_eq!((p.ty, &p.conn), (q.ty, &q.conn));
    }
    assert_eq!(a.node_sets.len(), b.node_sets.len());
    for (name, set) in &a.node_sets {
        let mut sorted = set.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, b.node_sets[name]);
    }
    assert_eq!(a.element_sets, b.element_sets);
}

#[test]
fn round_trip_in_both_encodings_and_orders() {
    for m in [with_fields(mesh()), with_fields(mesh().to_tet10())] {
        let heat = numbers(m.element_count());
        let extra = NamedField {
            name: "heat <flux>",
            unit: "W/mm²",
            location: FieldLocation::Element,
            kind: FieldKind::Scalar,
            values: &heat,
        };
        for encoding in BOTH {
            let bytes = write_vtu(&m, &[extra], Some(0.1), &options(encoding)).unwrap();
            let file = read_vtu(&bytes).unwrap();
            assert_same(&m, &file.mesh);
            assert_eq!(file.step_value, Some(0.1));
            assert_eq!(file.units.len(), 1);
            assert_eq!(file.units["heat <flux>"], "W/mm²");
            assert_eq!(file.mesh.fields["heat <flux>"].data, heat);
            assert_eq!(file.mesh.fields.len(), 4);
            for (name, f) in &m.fields {
                let g = &file.mesh.fields[name];
                assert_eq!((f.location, f.kind), (g.location, g.kind));
                assert_eq!(f.data, g.data, "{name}");
            }
        }
    }
}

#[test]
fn blocks_of_two_types_come_back() {
    let mut m = mesh().to_tet10();
    let linear = mesh().blocks[0].clone();
    m.blocks.push(linear);
    m.element_sets.clear();
    for encoding in BOTH {
        let bytes = write_vtu(&m, &[], None, &options(encoding)).unwrap();
        assert_same(&m, &read_vtu(&bytes).unwrap().mesh);
    }
}

/// Words of the text array called `name`.
fn words<'a>(file: &'a str, name: &str) -> Vec<&'a str> {
    let start = file.find(&format!("Name=\"{name}\"")).unwrap();
    let body = &file[start..];
    let from = body.find('>').unwrap() + 1;
    let to = body.find("</DataArray>").unwrap();
    body[from..to].split_whitespace().collect()
}

#[test]
fn cells_follow_the_node_order_of_the_format() {
    let m = mesh().to_tet10();
    let bytes = write_vtu(&m, &[], None, &options(VtuEncoding::Ascii)).unwrap();
    let file = std::str::from_utf8(&bytes).unwrap();
    let xyz: Vec<f64> = words(file, "Points")
        .iter()
        .map(|w| w.parse().unwrap())
        .collect();
    let conn: Vec<usize> = words(file, "connectivity")
        .iter()
        .map(|w| w.parse().unwrap())
        .collect();
    let cells = m.element_count();
    assert!(words(file, "types").iter().all(|&t| t == "24"));
    let ends = words(file, "offsets");
    assert_eq!(ends.len(), cells);
    assert_eq!(ends[cells - 1], (10 * cells).to_string());

    let at = |n: usize| [xyz[3 * n], xyz[3 * n + 1], xyz[3 * n + 2]];
    let mut volume = 0.0;
    for cell in conn.chunks_exact(10) {
        let p: Vec<[f64; 3]> = cell.iter().map(|&n| at(n)).collect();
        let d = |i: usize, k: usize| p[i][k] - p[0][k];
        // Point 3 on the side the normal of 0, 1, 2 points to.
        let v = (d(1, 1) * d(2, 2) - d(1, 2) * d(2, 1)) * d(3, 0)
            + (d(1, 2) * d(2, 0) - d(1, 0) * d(2, 2)) * d(3, 1)
            + (d(1, 0) * d(2, 1) - d(1, 1) * d(2, 0)) * d(3, 2);
        assert!(v > 0.0);
        volume += v / 6.0;
        // Middle points 4 to 9 as the format description lists them.
        for (k, (a, b)) in [(0, 1), (1, 2), (2, 0), (0, 3), (1, 3), (2, 3)]
            .into_iter()
            .enumerate()
        {
            for c in 0..3 {
                assert!((p[4 + k][c] - 0.5 * (p[a][c] + p[b][c])).abs() < 1e-14);
            }
        }
    }
    assert!((volume - 3.0 * 2.0 / 3.0).abs() < 1e-12);
}

#[test]
fn tensors_are_written_xx_yy_zz_xy_yz_xz() {
    let mut m = box_tet4(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]);
    // Ours: xx yy zz yz xz xy.
    let values = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0].repeat(m.nodes.len());
    m.set_field("stress", FieldLocation::Node, FieldKind::Tensor, values)
        .unwrap();
    let bytes = write_vtu(&m, &[], None, &options(VtuEncoding::Ascii)).unwrap();
    let got = words(std::str::from_utf8(&bytes).unwrap(), "stress");
    assert_eq!(got[..6], ["1e0", "2e0", "3e0", "6e0", "4e0", "5e0"]);
}

#[test]
fn raw_arrays_stand_where_their_offsets_say() {
    let m = box_tet4(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]);
    let bytes = write_vtu(
        &m,
        &[],
        None,
        &VtuOptions {
            encoding: VtuEncoding::Raw,
            sets: false,
        },
    )
    .unwrap();
    let mark = b"<AppendedData encoding=\"raw\">\n_";
    let start = bytes.windows(mark.len()).position(|w| w == mark).unwrap() + mark.len();
    let head = std::str::from_utf8(&bytes[..start]).unwrap();
    // Points: 8 nodes, then the connectivity of 6 cells behind it.
    assert_eq!(bytes[start..start + 8], 192u64.to_le_bytes());
    assert!(head.contains("Name=\"connectivity\" format=\"appended\" offset=\"200\"/>"));
    assert_eq!(bytes[start + 200..start + 208], 192u64.to_le_bytes());
    let first = i64::from(m.blocks[0].conn[0]);
    assert_eq!(bytes[start + 208..start + 216], first.to_le_bytes());
}

#[test]
fn a_cut_file_is_refused() {
    let m = with_fields(mesh());
    for encoding in BOTH {
        let bytes = write_vtu(&m, &[], None, &options(encoding)).unwrap();
        // Behind the last number only closing tags follow.
        let tail = b"\n</AppendedData>\n</VTKFile>\n".len();
        let end = match encoding {
            VtuEncoding::Raw => bytes.len() - tail,
            VtuEncoding::Ascii => bytes.len() - 1,
        };
        for cut in (0..end - 1).step_by(37).chain([end - 2]) {
            assert!(read_vtu(&bytes[..cut]).is_err(), "cut at {cut}");
        }
    }
}

#[test]
fn what_cannot_be_written_is_refused() {
    let m = with_fields(mesh());
    let n = m.nodes.len();
    let values = vec![0.0; n];
    let field = |name, unit, values| NamedField {
        name,
        unit,
        location: FieldLocation::Node,
        kind: FieldKind::Scalar,
        values,
    };
    let write = |f: NamedField| write_vtu(&m, &[f], None, &options(VtuEncoding::Raw)).unwrap_err();
    assert_eq!(
        write(field("quality", "", &values)),
        ExchangeError::DuplicateName("quality".into())
    );
    assert!(matches!(
        write(field("", "", &values)),
        ExchangeError::BadName(_)
    ));
    assert!(matches!(
        write(field("t", "K", &values[1..])),
        ExchangeError::WrongSize { .. }
    ));
    let mut missing = values.clone();
    missing[2] = f64::NAN;
    assert_eq!(
        write(field("t", "K", &missing)),
        ExchangeError::NotFinite { name: "t".into() }
    );
}

#[test]
fn a_series_gives_one_file_per_step_and_their_list() {
    let m = mesh();
    let info = |name: &str| FieldInfo {
        name: name.into(),
        unit: "K".into(),
        location: FieldLocation::Node,
        kind: FieldKind::Scalar,
    };
    for (kind, times) in [
        (StepKind::Time, [0.5, 2.0]),
        // The number of the mode, not its frequency.
        (StepKind::Mode, [1.0, 2.0]),
    ] {
        let mut a = FieldSeries::new(info("a"), kind, m.nodes.len(), Precision::Double);
        let mut b = FieldSeries::new(info("b"), kind, m.nodes.len(), Precision::Double);
        for value in [0.5, 2.0] {
            let v: Vec<f64> = m.nodes.iter().map(|p| value * p[0]).collect();
            a.push(Step::new(value, ""), &v).unwrap();
            b.push(Step::new(value, ""), &numbers(v.len())).unwrap();
        }
        let mut files = Vec::new();
        write_series(
            &m,
            &[&a, &b],
            "plate",
            &options(VtuEncoding::Raw),
            |name, bytes| {
                files.push((name.to_string(), bytes.to_vec()));
                Ok(())
            },
        )
        .unwrap();
        let (list, grids) = files.split_last().unwrap();
        assert_eq!(list.0, "plate.pvd");
        let entries = read_collection(&list.1).unwrap();
        assert_eq!(entries.len(), 2);
        for (i, e) in entries.iter().enumerate() {
            assert_eq!(e.time, times[i]);
            let bytes = &grids.iter().find(|f| f.0 == e.file).unwrap().1;
            let grid = read_vtu(bytes).unwrap();
            assert_eq!(grid.step_value, Some(a.steps()[i].value));
            assert_eq!(grid.mesh.fields["a"].data, a.values(i).as_ref());
            assert_eq!(grid.mesh.fields["b"].data, b.values(i).as_ref());
        }

        b.push(Step::new(3.0, ""), &vec![0.0; m.nodes.len()])
            .unwrap();
        let refused = write_series(
            &m,
            &[&a, &b],
            "x",
            &options(VtuEncoding::Raw),
            |_, _| Ok(()),
        );
        assert_eq!(refused, Err(ExchangeError::DifferentSteps));
    }
}

/// A file of a few bytes a hundred times over is not worked through.
#[test]
fn many_arrays_on_the_same_bytes_are_refused() {
    let m = box_tet4(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]);
    let bytes = write_vtu(&m, &[], None, &options(VtuEncoding::Raw)).unwrap();
    // Where the coordinates of the points stand, three numbers a point.
    let text = String::from_utf8_lossy(&bytes);
    let own = &text[text.find("<Points>").unwrap()..];
    let own = &own[own.find("offset=\"").unwrap() + 8..];
    let offset = &own[..own.find('"').unwrap()];
    let with = |count: usize| {
        let arrays: String = (0..count)
            .map(|i| {
                format!(
                    "<DataArray type=\"Float64\" Name=\"a{i}\" NumberOfComponents=\"3\" \
                     format=\"appended\" offset=\"{offset}\"/>"
                )
            })
            .collect();
        let points = format!("<PointData>{arrays}</PointData><Points>");
        let mark = b"<Points>";
        let at = bytes.windows(mark.len()).position(|w| w == mark).unwrap();
        let mut out = bytes[..at].to_vec();
        out.extend(points.bytes());
        out.extend(&bytes[at + mark.len()..]);
        read_vtu(&out).map(|f| f.mesh.fields.len())
    };
    assert_eq!(with(3).unwrap(), 3);
    assert!(matches!(with(300), Err(ExchangeError::Malformed(_))));
}
