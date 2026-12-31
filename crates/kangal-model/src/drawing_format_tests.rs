// SPDX-License-Identifier: AGPL-3.0-or-later
//! The drawing format against its table (docs/format/kdraw.md): what the
//! program writes, and the committed file of every version.

use super::*;
use crate::doc::Document;
use crate::drawing::{
    CachedEdge, CachedKind, CachedPrim, Direction, Drawing, Frame, Link, LinkKind, Paper, View,
    ViewCache, ViewKind,
};

/// A drawing with every member the format has: two sheets, a front
/// view with its cache, a projection, a section with hatch, a detail.
pub fn example() -> Document {
    let mut doc = Document::new_drawing("Bracket drawing".into());
    let mut d = Drawing::new();
    let src = "11111111-1111-4111-8111-111111111111".to_owned();
    d.documents.push(Link {
        id: src.clone(),
        kind: LinkKind::Part,
        name: "Bracket".into(),
        part_number: Some("BRK-001".into()),
        path: Some("Bracket.kpart".into()),
        revision: None,
        extra: Default::default(),
    });
    let frame = Frame {
        origin: [0.0, 0.0, 0.0],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 0.0, 1.0],
    };
    let view = |id, name: &str, kind, ident: &str| View {
        id,
        name: name.into(),
        kind,
        source: Some(src.clone()),
        frame,
        scale: 1.0,
        position: [400.0, 500.0],
        ident: ident.into(),
        hidden_lines: false,
        axes: false,
        center_marks: false,
        threads: false,
        units: None,
        drawn: None,
        house: Default::default(),
        look: Default::default(),
        shape: Default::default(),
        cache: ViewCache::default(),
        dimensions: Vec::new(),
        gdt: Vec::new(),
        annotations: Vec::new(),
        extra: Default::default(),
    };
    let mut front = view(2, "Front view", ViewKind::Front, "");
    front.hidden_lines = true;
    front.cache = ViewCache {
        fingerprint: Some("0123456789abcdef".into()),
        edges: vec![
            CachedEdge {
                prim: CachedPrim::Line {
                    a: [-50.0, -20.0],
                    b: [50.0, -20.0],
                },
                visible: true,
                kind: CachedKind::Sharp,
                source: Some([0, 3]),
                pen: Default::default(),
            },
            CachedEdge {
                prim: CachedPrim::Circle {
                    center: [0.0, 0.0],
                    radius: 8.0,
                },
                visible: false,
                kind: CachedKind::Silhouette,
                source: None,
                pen: Default::default(),
            },
        ],
        ..Default::default()
    };
    front.axes = true;
    front.center_marks = true;
    let bottom = crate::drawing_dim::GeomRef {
        edge: [0, 3],
        point: None,
        last: CachedPrim::Line {
            a: [-50.0, -20.0],
            b: [50.0, -20.0],
        },
        among: Some(12),
        crossing: None,
    };
    front.dimensions = vec![crate::drawing_dim::Dimension {
        id: 7,
        kind: crate::drawing_dim::DimKind::Linear {
            orientation: crate::drawing_dim::DimOrientation::Horizontal,
        },
        refs: vec![bottom.clone()],
        at: [0.0, -35.0],
        prefix: "2x".into(),
        value: None,
        suffix: String::new(),
        below: String::new(),
        tolerance: crate::drawing_dim::StoredTolerance::Class {
            class: "h7".into(),
            values: true,
        },
        arrow: crate::drawing_dim::StoredArrow::Filled,
        look: Default::default(),
        lost: false,
        text_shift: Some(4.0),
        generated: Some("Pad.1\\FirstLimit".into()),
        gaps: vec![crate::drawing_dim_gaps::DimGap {
            line: 1,
            from: 3.0,
            to: 5.0,
        }],
        above: String::new(),
        count: None,
        was: None,
    }];
    front.gdt = vec![
        crate::drawing_dim::GdtNote {
            id: 8,
            kind: crate::drawing_dim::NoteKind::Frame {
                characteristic: "Parallelism".into(),
                diameter_zone: false,
                value: "0.05".into(),
                datums: vec!["A".into(), "B(M)".into()],
                modifier: Some("M".into()),
                all_around: false,
                second: None,
                marks: Vec::new(),
                ball_zone: false,
                above: String::new(),
                below: String::new(),
            },
            attach: crate::drawing_dim::Attach::Dimension(7),
            at: [20.0, -50.0],
            lost: false,
        },
        crate::drawing_dim::GdtNote {
            id: 9,
            kind: crate::drawing_dim::NoteKind::Datum { letter: "A".into() },
            attach: crate::drawing_dim::Attach::Edge {
                edge: bottom.clone(),
                near: [-30.0, -20.0],
            },
            at: [-30.0, -32.0],
            lost: true,
        },
    ];
    {
        use crate::drawing_annot::{AnnotKind, Annotation, StoredProcess, Target};
        let on_bottom = Target::Edge {
            edge: bottom.clone(),
            near: [10.0, -20.0],
        };
        let note = |id, kind, at| Annotation {
            id,
            kind,
            at,
            lost: false,
            pen: None,
        };
        front.annotations = vec![
            note(
                10,
                AnnotKind::Text {
                    text: "Break the edges".into(),
                    leader: Some(on_bottom.clone()),
                    frame: Default::default(),
                    links: Default::default(),
                    height: 0.0,
                    width: 0.0,
                },
                [30.0, -30.0],
            ),
            note(
                11,
                AnnotKind::Balloon {
                    text: "1".into(),
                    target: on_bottom.clone(),
                    part: Some("brk-001".into()),
                    more: Vec::new(),
                },
                [40.0, 30.0],
            ),
            note(
                12,
                AnnotKind::Roughness {
                    process: StoredProcess::Removal,
                    a: "Ra 1.6".into(),
                    c: String::new(),
                    all_around: false,
                    target: on_bottom.clone(),
                    leader: true,
                    b: String::new(),
                    d: String::new(),
                    e: String::new(),
                },
                [0.0, -30.0],
            ),
            note(
                17,
                AnnotKind::Text {
                    text: "<PartNumber>".into(),
                    leader: Some(on_bottom.clone()),
                    frame: crate::drawing_annot::TextFrame::Flag,
                    links: [("PartNumber".to_owned(), "BRK-001".to_owned())].into(),
                    height: 0.0,
                    width: 0.0,
                },
                [-30.0, -30.0],
            ),
            note(
                18,
                AnnotKind::Arrow {
                    from: [-40.0, 20.0],
                },
                [-25.0, 10.0],
            ),
            note(
                19,
                AnnotKind::DatumTarget {
                    label: "A1".into(),
                    area: "Ø6".into(),
                    radius: 3.0,
                    target: on_bottom.clone(),
                },
                [20.0, -35.0],
            ),
            note(
                20,
                AnnotKind::Weld {
                    weld: crate::drawing_annot::StoredWeld::Fillet,
                    side: crate::drawing_annot::StoredWeldSide::Both,
                    size: "a5".into(),
                    length: "100".into(),
                    finish: crate::drawing_annot::StoredFinish::Concave,
                    all_around: true,
                    field: true,
                    tail: "111".into(),
                    seam: Some(3),
                    target: on_bottom.clone(),
                },
                [50.0, -40.0],
            ),
            note(
                21,
                AnnotKind::Coordinate {
                    target: Target::Point([10.0, -20.0]),
                },
                [25.0, -45.0],
            ),
            note(
                13,
                AnnotKind::AreaFill {
                    points: vec![[-10.0, -20.0], [10.0, -20.0], [0.0, -10.0]],
                    pattern: Some([45.0, 2.5]),
                    holes: vec![vec![[-2.0, -18.0], [0.0, -14.0], [2.0, -18.0]]],
                },
                [-10.0, -20.0],
            ),
        ];
    }
    front.cache.marks = vec![crate::drawing::CachedMark {
        kind: crate::drawing::CachedMarkKind::Center,
        lines: vec![
            CachedPrim::Line {
                a: [-11.0, 0.0],
                b: [11.0, 0.0],
            },
            CachedPrim::Line {
                a: [0.0, -11.0],
                b: [0.0, 11.0],
            },
        ],
        center: [0.0, 0.0],
        radius: 8.0,
        bend: None,
    }];
    front.cache.marks.push(crate::drawing::CachedMark {
        kind: crate::drawing::CachedMarkKind::Bend,
        lines: vec![CachedPrim::Line {
            a: [-11.0, 20.0],
            b: [11.0, 20.0],
        }],
        center: [0.0, 20.0],
        radius: 2.0,
        bend: Some(crate::drawing::BendNote {
            up: true,
            angle: 90.0,
            radius: 2.0,
        }),
    });
    let mut section = view(
        4,
        "Section view A-A",
        ViewKind::Section {
            parent: 2,
            from: [-60.0, 0.0],
            to: [60.0, 0.0],
            flip: true,
            steps: Vec::new(),
            aligned: false,
            pins: Vec::new(),
        },
        "A",
    );
    section.cache.hatch = vec![vec![vec![[-50.0, 0.0], [50.0, 0.0], [50.0, 40.0]]]];
    d.sheets[0].views = vec![
        front,
        view(
            3,
            "Left view",
            ViewKind::Projection {
                parent: 2,
                direction: Direction::Left,
            },
            "",
        ),
        section,
        view(
            5,
            "Detail B",
            ViewKind::Detail {
                parent: 2,
                center: [40.0, 10.0],
                radius: 15.0,
                half: None,
                outline: Vec::new(),
                pin: None,
            },
            "B",
        ),
    ];
    d.sheets[0].blocks = vec![crate::drawing_block::Block {
        id: 6,
        name: "logo.dxf".into(),
        position: [20.0, 20.0],
        scale: 1.0,
        size: [30.0, 10.0],
        strokes: vec![crate::drawing_block::StoredStroke {
            prim: crate::drawing_block::StoredPrim::Polyline {
                points: vec![[0.0, 0.0], [30.0, 0.0], [30.0, 10.0], [0.0, 10.0]],
                closed: true,
            },
            pen: crate::drawing_block::StoredPen {
                line: crate::drawing_block::StoredLine::Continuous,
                width: 0.35,
                color: [0, 0, 0],
            },
        }],
    }];
    d.sheets[0].annotations = vec![crate::drawing_annot::Annotation {
        id: 14,
        kind: crate::drawing_annot::AnnotKind::Text {
            text: "Unless stated: ISO 2768-m".into(),
            leader: None,
            frame: crate::drawing_annot::TextFrame::Rectangle,
            links: Default::default(),
            height: 0.0,
            width: 0.0,
        },
        at: [30.0, 40.0],
        lost: false,
        pen: None,
    }];
    d.sheets[0].tables = vec![
        crate::drawing_annot::SheetTable {
            id: 15,
            content: crate::drawing_annot::TableContent::Cells {
                rows: vec![
                    vec!["Rev".into(), "Change".into()],
                    vec!["A".into(), "First issue".into()],
                ],
                header: true,
                file: Some("C:/tables/revisions.csv".into()),
                look: Default::default(),
            },
            at: [30.0, 280.0],
        },
        crate::drawing_annot::SheetTable {
            id: 16,
            content: crate::drawing_annot::TableContent::Bom {
                view: 2,
                rows: vec![crate::drawing_annot::BomRow {
                    part_number: "BRK-001".into(),
                    quantity: 1,
                    key: "brk-001".into(),
                    number: Some("P-101".into()),
                    level: 1,
                    texts: [("Material".to_owned(), "S235".to_owned())].into(),
                    ..Default::default()
                }],
                recap: Some(vec![crate::drawing_annot::BomRow {
                    part_number: "BRK-001".into(),
                    quantity: 1,
                    ..Default::default()
                }]),
                columns: vec!["Material".into()],
                cells: [("BRK-001".to_owned(), vec!["S235".to_owned()])].into(),
                look: crate::drawing_annot::BomLook {
                    columns: crate::drawing_annot::BomLook::read_columns(
                        "Number, Part Number = Name : 40",
                    )
                    .unwrap(),
                    levels: true,
                    order: crate::drawing_annot::BomOrder::Number,
                    split: 20,
                    down: true,
                },
            },
            at: [230.0, 46.0],
        },
        crate::drawing_annot::SheetTable {
            id: 22,
            content: crate::drawing_annot::TableContent::Holes {
                view: 2,
                origin: [-40.0, -20.0],
                rows: vec![
                    crate::drawing_annot::HoleRow {
                        label: "A1".into(),
                        center: [-20.0, 0.0],
                        diameter: 8.0,
                        hole: None,
                    },
                    crate::drawing_annot::HoleRow {
                        label: "A2".into(),
                        center: [20.0, 0.0],
                        diameter: 8.0,
                        hole: None,
                    },
                ],
                look: Default::default(),
            },
            at: [30.0, 200.0],
        },
        crate::drawing_annot::SheetTable {
            id: 23,
            content: crate::drawing_annot::TableContent::Points {
                view: 2,
                origin: [0.0, 0.0],
                rows: vec![crate::drawing_points::PointRow {
                    label: "P1".into(),
                    point: crate::drawing_dim::GeomRef {
                        point: Some(crate::drawing_dim::RefPoint::Start),
                        ..bottom.clone()
                    },
                    lost: true,
                }],
            },
            at: [30.0, 150.0],
        },
    ];
    d.callouts = 2;
    d.next_id = 24;
    let second = d.add_sheet();
    d.sheet_mut(second).unwrap().paper = Paper::A3;
    d.active_sheet = 1;
    refine(&mut d);
    doc.state.drawing = Some(d.into());
    doc.state.properties.part_number = Some("DRW-001".into());
    doc.state.properties.description = Some("Bracket".into());
    doc.state
        .properties
        .custom
        .insert("Created by".into(), "A. Designer".into());
    doc
}

/// Optional members on the sheets of `example`.
fn refine(d: &mut Drawing) {
    use crate::drawing_dim_look::{DimLook, StoredChamfer, StoredFrame, StoredSide};
    use crate::drawing_view_look::{HatchLook, TangentEdges, ViewLook};
    d.sheets[1].custom = Some([700.0, 300.0]);
    d.sheets[1].no_frame = true;
    d.sheets[1].no_title_block = true;
    let views = &mut d.sheets[0].views;
    views[0].dimensions[0].look = DimLook {
        decimals: Some(1),
        keep_zeros: true,
        inches: Some(3),
        frame: StoredFrame::Reference,
        arrows: StoredSide::Outside,
        chamfer: StoredChamfer::Length,
        spacing: Some(9.0),
        ..Default::default()
    };
    if let crate::drawing_dim::NoteKind::Frame {
        all_around, second, ..
    } = &mut views[0].gdt[0].kind
    {
        *all_around = true;
        *second = Some(crate::drawing_dim::FrameLine {
            characteristic: "Flatness".into(),
            diameter_zone: false,
            value: "0.02".into(),
            datums: Vec::new(),
            marks: Vec::new(),
        });
    }
    if let crate::drawing_annot::AnnotKind::Text { height, .. } = &mut views[0].annotations[0].kind
    {
        *height = 5.0;
    }
    views[1].look.tangent = TangentEdges::Thin;
    views[1].look.free = true;
    if let ViewKind::Section { steps, .. } = &mut views[2].kind {
        *steps = vec![[80.0, 12.0]];
    }
    views[2].cache.hatch_parts = vec![1];
    views[2].look = ViewLook {
        no_label: true,
        hatch: HatchLook {
            angle: 30.0,
            spacing: 2.0,
            per_part: true,
            thin_black: false,
        },
        cut_only: true,
        depth: Some(25.0),
        uncut: vec!["BOLT-M8".into()],
        unfolded: true,
        ..Default::default()
    };
    if let ViewKind::Detail { half, .. } = &mut views[3].kind {
        *half = Some([20.0, 10.0]);
    }
}

/// The example with more optional members: what views show of their model, what
/// cut lines and details follow, slope, taper and curve dimensions and a title
/// block read from a file.
fn shaped() -> Document {
    let mut doc = example();
    let mut d = doc.drawing().unwrap().clone();
    shape(&mut d);
    d.next_id = 1000;
    doc.state.drawing = Some(d.into());
    doc
}

/// The style, notes and changes of the drawing, and what symbols and tables
/// say beyond the usual.
fn dressed(d: &mut Drawing, hole: &crate::drawing_dim::GeomRef) {
    use crate::drawing_annot::{AnnotKind, Annotation, BalloonPart, StoredProcess, TableContent};
    use crate::drawing_dim::NoteKind;
    let text = |key: &str, said: &str| (key.to_owned(), said.to_owned());
    d.style = Some(crate::drawing_style::DrawingStyle {
        thick: 0.7,
        letters: 5.0,
        dimensions: Some(3.5),
        arrow: Some(3.0),
    });
    d.sheet_notes = [text("Edges", "broken 0.3")].into();
    d.changes = vec![crate::sheet_lists::Change {
        letter: "A".into(),
        zone: "C7".into(),
        text: "Hole moved".into(),
        date: "2026-12-30".into(),
        who: "A. Designer".into(),
        approved: "B. Chief".into(),
        version: "B.1".into(),
    }];
    let sheet = &mut d.sheets[0];
    sheet.notes = [text("Edges", "sharp")].into();
    let note = |id, kind| Annotation {
        id,
        kind,
        at: [60.0, 60.0],
        lost: false,
        pen: None,
    };
    sheet.annotations.push(note(
        920,
        AnnotKind::GeneralRoughness {
            process: StoredProcess::Removal,
            a: "Ra 3.2".into(),
        },
    ));
    if let TableContent::Cells { look, .. } = &mut sheet.tables[0].content {
        look.read_columns("20 middle, 0 right").unwrap();
        look.formulas = true;
    }
    let view = &mut sheet.views[0];
    view.annotations.push(note(
        921,
        AnnotKind::HoleRing {
            holes: vec![hole.clone(), hole.clone(), hole.clone()],
        },
    ));
    for a in &mut view.annotations {
        match &mut a.kind {
            AnnotKind::Text { width, .. } => *width = 60.0,
            AnnotKind::Balloon { more, .. } => more.push(BalloonPart {
                text: "2".into(),
                part: Some("nut".into()),
            }),
            AnnotKind::Roughness { b, d, e, .. } => {
                (*b, *d, *e) = ("Rz 6".into(), "=".into(), "0.5".into())
            }
            _ => {}
        }
    }
    if let NoteKind::Frame {
        second,
        marks,
        ball_zone,
        above,
        below,
        ..
    } = &mut view.gdt[0].kind
    {
        *marks = vec!["P10".into(), "CZ".into()];
        *ball_zone = true;
        (*above, *below) = ("4x".into(), "both sides".into());
        if let Some(second) = second {
            second.marks = vec!["F".into()];
        }
    }
    d.dress();
}

/// What the shop reads: a hole note, a table of kinds, dimensions with all
/// their lines and texts, and the words of the drawing.
fn shop(d: &mut Drawing, hole: &crate::drawing_dim::GeomRef) {
    use crate::drawing_annot::{AnnotKind, Annotation, TableContent, Target};
    use crate::drawing_check::{Given, GivenSize};
    use crate::drawing_dim::{RefPoint, StoredArrow, StoredTolerance};
    use crate::drawing_dim_look::StoredRadius;
    use crate::drawing_hole::{
        HoleHead, HoleNoteLook, HoleSpec, HoleTableLook, HoleThread, NotePart,
    };
    d.words = crate::drawing_words::DrawingWords {
        decimals: Some(1),
        keep_zeros: true,
        comma: true,
        inches: Some(3),
        arrow: Some(StoredArrow::Filled),
        gap: Some(1.0),
        overrun: Some(2.5),
    };
    let sizes = [
        GivenSize::Place {
            along: [1.0, 0.0, 0.0],
            at: 50.0,
        },
        GivenSize::Radius(4.0),
    ];
    let of = |what| Given {
        source: "11111111-1111-4111-8111-111111111111".into(),
        what,
    };
    d.given = sizes.map(of).into();
    let data = HoleSpec {
        feature: "Hole.1".into(),
        diameter: 6.8,
        tolerance: StoredTolerance::Symmetric(0.1),
        depth: Some(20.0),
        through: false,
        thread: Some(HoleThread {
            name: "M8".into(),
            left: true,
            depth: Some(16.0),
        }),
        head: Some(HoleHead::Bore {
            diameter: 15.0,
            depth: 8.6,
        }),
        count: 4,
    };
    let sheet = &mut d.sheets[0];
    for t in &mut sheet.tables {
        if let TableContent::Holes { rows, look, .. } = &mut t.content {
            *look = HoleTableLook {
                details: true,
                by_kind: true,
            };
            rows[0].hole = Some(data.clone());
            rows[1].hole = Some(HoleSpec {
                through: true,
                depth: None,
                thread: None,
                head: Some(HoleHead::Sink {
                    diameter: 12.0,
                    angle: 90.0,
                }),
                ..data.clone()
            });
        }
    }
    let view = &mut sheet.views[0];
    view.annotations.push(Annotation {
        id: 930,
        kind: AnnotKind::HoleNote {
            target: Target::Edge {
                edge: hole.clone(),
                near: [8.0, 0.0],
            },
            look: HoleNoteLook {
                left_out: vec![NotePart::Core],
                through: true,
                head_first: true,
                class: "6H".into(),
                after: "deburred".into(),
            },
            hole: data,
            was: Some("M10".into()),
        },
        at: [30.0, 30.0],
        lost: false,
        pen: None,
    });
    let x = &mut view.dimensions[0];
    (x.above, x.count, x.was) = ("all round".into(), Some(3), Some("48".into()));
    x.look.slant = Some(60.0);
    x.look.no_extension = [true, false];
    x.look.beside = true;
    x.look.radius = StoredRadius::Kinked;
    x.look.one_unit = true;
    let mut corner = x.refs[0].clone();
    corner.crossing = Some(Box::new(x.refs[0].clone()));
    let mut side = hole.clone();
    side.point = Some(RefPoint::Left);
    x.refs = vec![corner, side];
    d.dress();
}

fn shape(d: &mut Drawing) {
    use crate::drawing_cut::CutPin;
    use crate::drawing_dim::DimKind;
    use crate::drawing_shape::{
        BreakAxis, BreakLine, Limit, Opening, Region, Side, ViewBreak, ViewShape,
    };
    let views = &mut d.sheets[0].views;
    views[0].dimensions[0].below = "ground".into();
    views[0].dimensions[0].look.slope = crate::drawing_dim_look::StoredSlope::Percent;
    views[0].dimensions[0].look.half = true;
    let hole = crate::drawing_dim::GeomRef {
        edge: [0, 4],
        point: None,
        last: CachedPrim::Circle {
            center: [0.0, 0.0],
            radius: 8.0,
        },
        among: None,
        crossing: None,
    };
    let base = views[0].dimensions[0].clone();
    for (i, kind) in [DimKind::Slope, DimKind::Taper, DimKind::Curve]
        .into_iter()
        .enumerate()
    {
        let mut x = base.clone();
        (x.id, x.kind) = (900 + i as u64, kind);
        x.refs = match kind {
            DimKind::Taper => vec![base.refs[0].clone(), base.refs[0].clone()],
            DimKind::Curve => vec![hole.clone()],
            _ => x.refs,
        };
        views[0].dimensions.push(x);
    }
    let triangle = vec![[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
    views[0].shape = ViewShape {
        breaks: vec![ViewBreak {
            axis: BreakAxis::Y,
            from: -5.0,
            to: 5.0,
        }],
        turn: 30.0,
        gap: Some(3.0),
        line: BreakLine::Wavy,
        limit: Some(Limit {
            region: Region::Half {
                keep: Side::Top,
                at: -20.0,
            },
            no_edge: true,
        }),
        openings: vec![
            Opening {
                region: Region::Circle {
                    center: [0.0, 0.0],
                    radius: 12.0,
                },
                depth: Some(4.0),
            },
            Opening {
                region: Region::Outline {
                    points: triangle.clone(),
                },
                depth: None,
            },
        ],
    };
    views[0].cache.borders = vec![CachedPrim::Polyline {
        points: triangle.clone(),
        closed: true,
    }];
    if let ViewKind::Section { aligned, pins, .. } = &mut views[2].kind {
        *aligned = true;
        *pins = [false, true]
            .map(|leg| CutPin {
                on: 1,
                leg,
                at: hole.clone(),
            })
            .into();
    }
    if let ViewKind::Detail { outline, pin, .. } = &mut views[3].kind {
        *outline = triangle;
        *pin = Some(hole.clone());
    }
    dressed(d, &hole);
    shop(d, &hole);
    let views = &mut d.sheets[0].views;
    let mut aux = views[1].clone();
    (aux.id, aux.name) = (990, "Auxiliary view".into());
    aux.kind = ViewKind::Auxiliary {
        parent: views[0].id,
        angle: 0.0,
        flip: true,
        edge: Some(base.refs[0].clone()),
    };
    aux.dimensions.clear();
    aux.gdt.clear();
    aux.annotations.clear();
    views.push(aux);
    let block = crate::export::dxf_import::DxfDrawing {
        strokes: crate::export::sheet2d::sample_sheet().strokes,
        min: glam::DVec2::ZERO,
        max: glam::DVec2::new(180.0, 40.0),
        skipped: Vec::new(),
    };
    let sheet = &mut d.sheets[1];
    let mut t = crate::drawing_template::SheetTemplate::of_dxf("company.dxf", &block, sheet);
    t.whole = true;
    t.strokes.truncate(2);
    sheet.template = Some(t);
}

fn check(file: &Value) -> Vec<String> {
    let schema = schema();
    let mut errs = Vec::new();
    crate::test_support::schema_validator::validate(&schema, &schema, file, "", &mut errs);
    errs.extend(crate::test_support::described::undescribed(TYPES, file));
    errs
}

#[test]
fn what_the_program_writes_fits_the_schema_and_reads_back() {
    let doc = example();
    let text = doc.to_json_at(Some("2026-12-10T10:00:00Z"));
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    assert_eq!(file["format"], "kdraw");
    let back = Document::read(&text).unwrap();
    assert!(back.is_drawing());
    assert_eq!(back.state.drawing, doc.state.drawing);
    assert_eq!(
        back.state.properties.part_number.as_deref(),
        Some("DRW-001")
    );
    assert_eq!(
        back.state
            .properties
            .custom
            .get("Created by")
            .map(String::as_str),
        Some("A. Designer")
    );
    assert_eq!(back.meta.id, doc.meta.id);
    let doc = shaped();
    let text = doc.to_json_at(None);
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.state.drawing, doc.state.drawing);
    // An empty new drawing fits too.
    let empty = Document::new_drawing("Drawing1".into());
    let file: Value = serde_json::from_str(&empty.to_json_at(None)).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    assert_eq!(file["document"]["sheets"][0]["name"], "Sheet.1");
}

#[test]
fn unknown_members_survive_and_bad_files_are_refused() {
    let doc = example();
    let mut file: Value = serde_json::from_str(&doc.to_json_at(None)).unwrap();
    file["vault"] = "x".into();
    file["document"]["layer"] = 3.into();
    file["document"]["sheets"][0]["border"] = "thick".into();
    file["document"]["sheets"][0]["views"][0]["colour"] = "red".into();
    let back = Document::read(&file.to_string()).unwrap();
    let again: Value = serde_json::from_str(&back.to_json_at(None)).unwrap();
    assert_eq!(again["vault"], "x");
    assert_eq!(again["document"]["layer"], 3);
    assert_eq!(again["document"]["sheets"][0]["border"], "thick");
    assert_eq!(again["document"]["sheets"][0]["views"][0]["colour"], "red");

    let problem = |f: &Value| {
        Document::read(&f.to_string())
            .err()
            .and_then(|e| e.problem)
            .map(|p| p.key())
    };
    let mut newer = file.clone();
    newer["version"] = 99.into();
    assert_eq!(
        Document::read(&newer.to_string()).err().map(|e| e.key),
        Some("err_file_version")
    );
    let mut orphan = file.clone();
    orphan["document"]["sheets"][0]["views"][1]["kind"]["Projection"]["parent"] = 42.into();
    assert_eq!(problem(&orphan), Some("chk_drawing_parent"));
    let mut skew = file.clone();
    skew["document"]["sheets"][0]["views"][0]["frame"]["y"] = serde_json::json!([1.0, 0.0, 0.0]);
    assert_eq!(problem(&skew), Some("chk_drawing_frame"));
    let mut twice = file.clone();
    twice["document"]["sheets"][0]["views"][1]["id"] = 2.into();
    assert_eq!(problem(&twice), Some("chk_drawing_id"));
    let mut no_sheet = file.clone();
    no_sheet["document"]["active_sheet"] = 99.into();
    assert_eq!(problem(&no_sheet), Some("chk_drawing_active"));
    let mut dangling = file.clone();
    dangling["document"]["documents"] = Value::Array(vec![]);
    assert_eq!(problem(&dangling), Some("chk_drawing_source"));
}

#[test]
fn the_sample_is_the_example() {
    let text = include_str!("../../kangal-core/tests/samples/drawing.kdraw");
    let file: Value = serde_json::from_str(text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let doc = Document::read(text).unwrap();
    assert_eq!(doc.drawing(), example().drawing());
    // Written back the same.
    let again: Value = serde_json::from_str(&crate::drawing::to_json_at(&doc, None)).unwrap();
    assert_eq!(again["document"], file["document"]);
}

#[cfg(not(target_arch = "wasm32"))]
fn doc_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/format")
        .join(name)
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_drawing_specification_and_schema_are_up_to_date() {
    let path = doc_path("kdraw.md");
    let stored = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    let wanted = crate::format::splice_reference_with(&stored, &reference_markdown())
        .expect("docs/format/kdraw.md has the generated-reference markers");
    let schema_path = doc_path("kdraw.schema.json");
    let schema_stored = std::fs::read_to_string(&schema_path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    if std::env::var_os("UPDATE_FORMAT_DOC").is_some() {
        std::fs::write(&path, &wanted).expect("the specification can be written");
        std::fs::write(&schema_path, schema_text()).expect("the schema can be written");
        return;
    }
    assert!(
        stored == wanted,
        "docs/format/kdraw.md is not what drawing_format.rs generates; run \
         UPDATE_FORMAT_DOC=1 cargo test -p kangal-model format:: and commit the file"
    );
    assert!(
        schema_stored == schema_text(),
        "docs/format/kdraw.schema.json is not what drawing_format.rs generates; run \
         UPDATE_FORMAT_DOC=1 cargo test -p kangal-model format:: and commit the file"
    );
    assert_eq!(SPEC_MD.replace("\r\n", "\n"), stored);
    assert_eq!(SCHEMA_JSON.replace("\r\n", "\n"), schema_stored);
}
