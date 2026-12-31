// SPDX-License-Identifier: AGPL-3.0-or-later
//! The report of a bracket with every kind of block. The numbers are made up for the tests.

use std::fs;
use std::path::PathBuf;

use glam::DVec3;

use crate::{
    to_csv, to_html, to_markdown, Axis, BarChart, Block, ColourScale, Column, KeyValue, Level,
    LineChart, Note, Picture, Quantity, Report, Section, SectionKind, Settings, Table, Value,
};

const COLOURS: [[u8; 3]; 5] = [
    [38, 70, 166],
    [60, 160, 200],
    [90, 180, 90],
    [240, 200, 60],
    [210, 50, 45],
];

/// The bytes of a PNG file (RFC 2083) with stored, not compressed, rows.
pub(super) fn png(width: usize, height: usize, pixel: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..height {
        raw.push(0);
        for x in 0..width {
            raw.extend(pixel(x, y));
        }
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks = raw.chunks(65535).count();
    for (i, block) in raw.chunks(65535).enumerate() {
        zlib.push(u8::from(i + 1 == blocks));
        let len = block.len() as u16;
        zlib.extend(len.to_le_bytes());
        zlib.extend((!len).to_le_bytes());
        zlib.extend(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &raw {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    zlib.extend((b << 16 | a).to_be_bytes());

    let mut head = Vec::new();
    head.extend((width as u32).to_be_bytes());
    head.extend((height as u32).to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, data) in [(b"IHDR", &head), (b"IDAT", &zlib), (b"IEND", &Vec::new())] {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = name.to_vec();
        body.extend(data);
        let mut crc = u32::MAX;
        for byte in &body {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    crc >> 1 ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        out.extend(body);
        out.extend((!crc).to_be_bytes());
    }
    out
}

/// An L bracket seen from the side, coloured in five bands that are highest at the corner.
fn bracket_picture() -> Vec<u8> {
    png(480, 300, |x, y| {
        let (x, y) = (x as f64, y as f64);
        let upright = (60.0..100.0).contains(&x) && (30.0..270.0).contains(&y);
        let base = (60.0..420.0).contains(&x) && (230.0..270.0).contains(&y);
        if !upright && !base {
            return [255, 255, 255];
        }
        let far = ((x - 100.0).powi(2) + (y - 230.0).powi(2)).sqrt() / 330.0;
        COLOURS[4 - (far * 5.0).min(4.0) as usize]
    })
}

pub(super) fn bracket_report() -> Report {
    let stress = |v| Value::Computed(v, Quantity::Stress);
    let newton = |v| Value::Computed(v, Quantity::Force);
    let scale = ColourScale {
        label: "von Mises stress".into(),
        quantity: Quantity::Stress,
        min: 0.0,
        max: 122.0,
        colours: COLOURS.to_vec(),
        bands: Some(5),
        labels: Vec::new(),
    };

    let mut report = Report::new("Mounting bracket, static strength");
    report.info.subtitle = Some("Example with made-up numbers".into());
    report.info.project = Some("Example project".into());
    report.info.more = vec![("Part".into(), "Bracket, revision B".into())];

    report.push(
        Section::new(SectionKind::Summary)
            .with(Block::Text(
                "The bracket is bolted to a wall and carries 1500 N at its arm.\n\n\
                 The stress stays below the yield strength."
                    .into(),
            ))
            .with(vec![
                KeyValue::new("Largest von Mises stress", stress(121.7))
                    .note("in the inner corner"),
                KeyValue::new(
                    "Place of the largest stress",
                    Value::vector(DVec3::new(10.0, 10.0, 22.5), Quantity::Length),
                ),
                KeyValue::new(
                    "Largest displacement",
                    Value::Computed(0.3452, Quantity::Length),
                ),
                KeyValue::new(
                    "Safety against yield",
                    Value::Computed(2.054, Quantity::None),
                ),
            ]),
    );
    report.push(Section::new(SectionKind::Geometry).with(vec![
        KeyValue::new("Volume", Value::Computed(68420.0, Quantity::Volume)),
        KeyValue::new("Mass", Value::Computed(0.5378, Quantity::Mass)),
    ]));
    report.push(
        Section::new(SectionKind::Materials).with(
            Table::new("Material values")
                .column(Column::text("Value"))
                .column(Column::text("Steel"))
                .column(Column::text("Source"))
                .row(vec![
                    "Young's modulus".into(),
                    Value::Given(200000.0, Quantity::Stress),
                    "Example".into(),
                ])
                .row(vec![
                    "Poisson's ratio".into(),
                    Value::Given(0.266, Quantity::None),
                    "Example".into(),
                ])
                .row(vec![
                    "Tensile strength".into(),
                    Value::Missing,
                    "Not given".into(),
                ]),
        ),
    );
    let bins = (0..10).map(|i| format!("{}–{}°", i * 7, i * 7 + 7));
    let counts = [0, 2, 41, 230, 610, 1180, 1660, 1905, 890, 229];
    report.push(
        Section::new(SectionKind::Mesh)
            .with(vec![
                KeyValue::new("Elements", Value::Count(6747)).note("parabolic tetrahedra"),
                KeyValue::new("Nodes", Value::Count(11670)),
            ])
            .with(
                BarChart::new(
                    "Smallest angle of the elements",
                    "Angle",
                    bins.collect(),
                    Axis::new("Elements", Quantity::None),
                )
                .series("Elements", counts.map(|n| Some(f64::from(n))).to_vec())
                .bins(),
            )
            .with(Note::new(
                Level::Warning,
                "2 elements have an angle below 14°, away from the loaded faces.",
            )),
    );
    report.push(
        Section::new(SectionKind::Conditions).with(
            Table::new("Loads")
                .column(Column::text("Name"))
                .column(Column::text("On"))
                .column(Column::new("X", Quantity::Force))
                .column(Column::new("Y", Quantity::Force))
                .column(Column::new("Z", Quantity::Force))
                .row(vec![
                    "Force.1".into(),
                    "Arm, upper face".into(),
                    Value::Given(0.0, Quantity::Force),
                    Value::Given(0.0, Quantity::Force),
                    Value::Given(-1500.0, Quantity::Force),
                ]),
        ),
    );
    let path = |peak: f64| -> Vec<[f64; 2]> {
        let at = |i: i32| f64::from(i) * 2.5;
        (0..=40)
            .map(|i| [at(i), 18.0 + peak * (-(at(i) - 30.0).powi(2) / 180.0).exp()])
            .collect()
    };
    report.push(
        Section::named(
            SectionKind::Results,
            "results-static-1",
            "Results of Static.1",
        )
        .with(Block::Heading("Stress".into()))
        .with(
            Picture::new("Von Mises stress, seen from the side", bracket_picture())
                .with_scale(scale),
        )
        .with(
            LineChart::new(
                "Stress along the inner corner for two meshes",
                Axis::new("Distance", Quantity::Length),
                Axis::new("von Mises stress", Quantity::Stress),
            )
            .series("Element size 4 mm", path(103.7))
            .series("Element size 8 mm", path(84.0))
            .reference("Yield strength", 250.0),
        )
        .with(Block::Heading("Compared supports".into()))
        .with(
            BarChart::new(
                "Bolt forces",
                "Bolt",
                vec!["Upper left".into(), "Upper right".into(), "Lower".into()],
                Axis::new("Axial force", Quantity::Force),
            )
            .series("Clamped", vec![Some(2210.0), Some(2185.0), Some(-640.0)])
            .series("With pretension", vec![Some(8120.0), Some(8105.0), None]),
        ),
    );
    report.push(
        Section::new(SectionKind::Reactions).with(
            Table::new("Balance of forces")
                .column(Column::text("Support"))
                .column(Column::new("X", Quantity::Force))
                .column(Column::new("Y", Quantity::Force))
                .column(Column::new("Z", Quantity::Force))
                .row(vec![
                    "Clamp.1".into(),
                    newton(0.0),
                    newton(1.2e-9),
                    newton(1500.0),
                ])
                .total(vec![
                    "Loads and reactions".into(),
                    newton(0.0),
                    newton(1.2e-9),
                    newton(-3.1e-9),
                ]),
        ),
    );
    let mut nodes = Table::new("Stress at the nodes of the path")
        .column(Column::text("Node"))
        .column(Column::new("Distance", Quantity::Length))
        .column(Column::new("Stress", Quantity::Stress));
    for (i, [x, s]) in path(103.7).into_iter().chain(path(84.0)).enumerate() {
        let node = Value::Count(1200 + i as u64);
        nodes = nodes.row(vec![node, Value::Computed(x, Quantity::Length), stress(s)]);
    }
    report.push(
        Section::new(SectionKind::Appendix)
            .with(Block::List(vec![
                "Linear elastic material".into(),
                "Small displacements".into(),
            ]))
            .with(nodes),
    );
    report
}

/// Writes the example in all forms to `target/report-example`, to be looked at:
/// `cargo test -p kangal-report write_example -- --ignored`.
#[test]
#[ignore = "writes files to look at"]
fn write_example() {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    let folder = target.join("report-example");
    fs::create_dir_all(folder.join("figures")).unwrap();
    let (report, settings) = (bracket_report(), Settings::default());
    fs::write(
        folder.join("report.html"),
        to_html(&report, &settings).unwrap(),
    )
    .unwrap();
    let markdown = to_markdown(&report, &settings).unwrap();
    fs::write(folder.join("report.md"), markdown.text).unwrap();
    let tables = to_csv(&report, &settings).unwrap();
    for file in markdown.files.into_iter().chain(tables) {
        fs::write(folder.join(file.name), file.bytes).unwrap();
    }
}
