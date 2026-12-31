// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stored solids, meshes and an Artisan graph of the all-features document.

use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::import::stored::{StoredCurve, StoredEdge, StoredSolid};
use crate::naming::{FaceName, Role, SubName};
use crate::sketch::ElementId;

/// Imported solids and meshes, and an Artisan graph.
pub(super) fn imported(doc: &mut Document) {
    // An imported dead solid (a box) and an imported mesh (a
    // tetrahedron), every field with a value that is not the default.
    let block =
        kangal_kernel::primitive::make_box(&kangal_kernel::geom::Frame::WORLD, 2.0, 3.0, 4.0)
            .expect("box");
    let solid_id = doc.add(
        "Solid",
        FeatureKind::DatumSolid(crate::import::DatumSolid {
            source: "block.stp".into(),
            solid: crate::import::StoredSolid::of(&block)
                .expect("stored")
                .into(),
            link: Some(crate::import::stored::ResultLink {
                document: "c0ffee00-0000-4000-8000-000000000001".into(),
                feature: FeatureId(3),
            }),
        }),
    );
    // Every stored surface and curve, a reversed face and a seam: the
    // written form only (nothing builds this document), not a closed
    // solid.
    {
        use crate::import::stored::{
            StoredCurve, StoredEdge, StoredFace, StoredSolid, StoredSurface,
        };
        let frame = kangal_kernel::geom::Frame::WORLD;
        let face = |surface: StoredSurface, reversed: bool, loops| StoredFace {
            surface,
            reversed,
            loops,
        };
        let circle = StoredCurve::Circle {
            center: glam::DVec3::ZERO,
            x: glam::DVec3::X,
            y: glam::DVec3::Y,
            radius: 2.0,
        };
        let ellipse = StoredCurve::Ellipse {
            center: glam::DVec3::new(0.0, 0.0, 5.0),
            x: glam::DVec3::X,
            y: glam::DVec3::Y,
            a: 3.0,
            b: 2.0,
        };
        let seam = StoredCurve::Line {
            origin: glam::DVec3::new(2.0, 0.0, 0.0),
            dir: glam::DVec3::Z,
        };
        let tau = std::f64::consts::TAU;
        let v3 = glam::DVec3::new;
        // B-splines: a rational clamped curve and a periodic one; a plain
        // surface and a rational one periodic in u.
        let arc = StoredCurve::Bspline {
            degree: 2,
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            points: vec![v3(2.0, 0.0, 0.0), v3(2.0, 2.0, 0.0), v3(0.0, 2.0, 0.0)],
            weights: Some(vec![1.0, std::f64::consts::FRAC_1_SQRT_2, 1.0]),
            periodic: false,
        };
        let ring = StoredCurve::Bspline {
            degree: 2,
            knots: (0..8).map(f64::from).collect(),
            points: vec![
                v3(1.0, 0.0, 9.0),
                v3(0.0, 1.0, 9.0),
                v3(-1.0, 0.0, 9.0),
                v3(1.0, 0.0, 9.0),
                v3(0.0, 1.0, 9.0),
            ],
            weights: None,
            periodic: true,
        };
        let patch = StoredSurface::Bspline {
            degree: [1, 1],
            knots: [vec![0.0, 0.0, 1.0, 1.0], vec![0.0, 0.0, 1.0, 1.0]],
            count: [2, 2],
            points: vec![
                v3(0.0, 0.0, 9.0),
                v3(0.0, 1.0, 9.0),
                v3(1.0, 0.0, 9.0),
                v3(1.0, 1.0, 9.0),
            ],
            weights: None,
            periodic: [false, false],
        };
        let tube = {
            let ring = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(-1.0, 0.0, 0.0)];
            let mut points = Vec::new();
            for k in [0, 1, 2, 0, 1] {
                points.push(ring[k]);
                points.push(ring[k] + glam::DVec3::Z * 3.0);
            }
            StoredSurface::Bspline {
                degree: [2, 1],
                knots: [(0..8).map(f64::from).collect(), vec![0.0, 0.0, 1.0, 1.0]],
                count: [5, 2],
                points,
                weights: Some(vec![1.0, 1.0, 0.9, 0.9, 1.0, 1.0, 1.0, 1.0, 0.9, 0.9]),
                periodic: [true, false],
            }
        };
        doc.add(
            "Solid",
            FeatureKind::DatumSolid(crate::import::DatumSolid {
                source: String::new(),
                link: None,
                solid: crate::shared::Shared::new(StoredSolid {
                    vertices: vec![
                        glam::DVec3::new(2.0, 0.0, 0.0),
                        glam::DVec3::new(2.0, 0.0, 5.0),
                    ],
                    edges: vec![
                        StoredEdge {
                            curve: circle,
                            range: [0.0, tau],
                            vertices: [0, 0],
                            seam: false,
                            gap: 0.0,
                        },
                        StoredEdge {
                            curve: ellipse,
                            range: [0.0, tau],
                            vertices: [1, 1],
                            seam: false,
                            gap: 0.0,
                        },
                        StoredEdge {
                            curve: seam,
                            range: [0.0, 5.0],
                            vertices: [0, 1],
                            seam: true,
                            gap: 0.0,
                        },
                        StoredEdge {
                            curve: arc,
                            range: [0.0, 1.0],
                            vertices: [0, 1],
                            seam: false,
                            gap: 0.004,
                        },
                        StoredEdge {
                            curve: ring,
                            range: [2.0, 5.0],
                            vertices: [1, 1],
                            seam: false,
                            gap: 0.0,
                        },
                    ],
                    faces: vec![
                        face(
                            StoredSurface::Cylinder { frame, radius: 2.0 },
                            true,
                            vec![vec![(0, false), (2, false), (1, true), (2, true)]],
                        ),
                        face(
                            StoredSurface::Cone {
                                frame,
                                radius: 2.0,
                                half_angle: 0.2,
                            },
                            false,
                            vec![vec![(0, true)]],
                        ),
                        face(StoredSurface::Sphere { frame, radius: 2.0 }, false, vec![]),
                        face(
                            StoredSurface::Torus {
                                frame,
                                major: 5.0,
                                minor: 1.0,
                            },
                            false,
                            vec![],
                        ),
                        face(patch, false, vec![]),
                        face(tube, false, vec![]),
                    ],
                    shells: vec![vec![0, 1, 2, 3, 4, 5]],
                    lumps: vec![vec![0]],
                }),
            }),
        );
    }
    // A face of the imported solid, referred to by its Imported name.
    doc.add(
        "Extract",
        FeatureKind::Extract(crate::extract::Extract {
            elements: vec![Reference::Sub(SubName::Face(FaceName {
                feature: solid_id,
                role: Role::Imported,
                element: ElementId(1),
                piece: 0,
                instance: None,
                seen: None,
            }))],
            propagation: crate::wireframe::Propagation::Tangent,
            complement: true,
            angle: 0.01,
        }),
    );
    doc.add(
        "Curve",
        FeatureKind::DatumShape(crate::import::DatumShape {
            source: "lines.stp".into(),
            shape: crate::shared::Shared::new(StoredSolid {
                vertices: vec![glam::DVec3::ZERO, glam::DVec3::X],
                edges: vec![StoredEdge {
                    curve: StoredCurve::Line {
                        origin: glam::DVec3::ZERO,
                        dir: glam::DVec3::X,
                    },
                    range: [0.0, 1.0],
                    vertices: [0, 1],
                    seam: false,
                    gap: 0.0,
                }],
                ..StoredSolid::default()
            }),
            link: Some(crate::in_context::Link {
                product: "product-id".into(),
                instance: vec![2],
                source: vec![1],
                document: "source-part-id".into(),
                feature: FeatureId(3),
                element: None,
                offer: None,
                frozen: false,
                taken: None,
            }),
        }),
    );
    // A mesh in every unit.
    for (unit, source) in [
        (crate::import::LengthUnit::Inch, "tetra.stl"),
        (crate::import::LengthUnit::Mm, ""),
        (crate::import::LengthUnit::Cm, ""),
        (crate::import::LengthUnit::M, ""),
    ] {
        doc.add(
            "Mesh",
            FeatureKind::Mesh(crate::import::MeshBody {
                unit,
                source: source.into(),
                mesh: crate::shared::Shared::new(crate::import::mesh::MeshData {
                    vertices: vec![
                        glam::DVec3::ZERO,
                        glam::DVec3::X,
                        glam::DVec3::Y,
                        glam::DVec3::Z,
                    ],
                    triangles: vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]],
                }),
            }),
        );
    }
    // An Artisan graph with every member written: a constant, an option, flags,
    // matching, by order, a wire, both output kinds and a layout.
    {
        use kangal_artisan::{
            graph::{Group, Note},
            Graph, GraphDoc, Layout, Matching, Node, NodeId, OutputKind, PortFlags, PortRef,
            Published, Value as V, Wire,
        };
        let port = |node: u32, port: &str| PortRef {
            node: NodeId(node),
            port: port.into(),
        };
        let mut series = Node::new(NodeId(1), "seq.series@1");
        series
            .constants
            .insert("step".into(), vec![V::Number(10.0)]);
        series.flags.insert(
            "count".into(),
            PortFlags {
                graft: true,
                flatten: true,
                simplify: true,
                reverse: true,
            },
        );
        series.matching = Matching::Cross;
        series.by_order = true;
        let mut point = Node::new(NodeId(2), "vector.point@1");
        point.options.insert("note".into(), V::Text("kept".into()));
        let graph = GraphDoc {
            graph: Graph {
                nodes: vec![series, point],
                wires: vec![Wire {
                    from: port(1, "series"),
                    to: port(2, "x"),
                }],
                outputs: vec![
                    Published {
                        id: 3,
                        name: "holes".into(),
                        kind: OutputKind::Point,
                        from: port(2, "point"),
                    },
                    Published {
                        id: 4,
                        name: "x".into(),
                        kind: OutputKind::Number,
                        from: port(1, "series"),
                    },
                ],
                next_id: 5,
            },
            layout: Layout {
                positions: [(NodeId(1), [0.0, 0.0]), (NodeId(2), [200.0, 0.0])].into(),
                groups: vec![Group {
                    name: "circle".into(),
                    nodes: vec![NodeId(1), NodeId(2)],
                    colour: Some([200, 220, 255]),
                }],
                colours: [(NodeId(2), [255, 200, 0])].into(),
                names: [(NodeId(1), "Angle".to_owned())].into(),
                notes: vec![Note {
                    at: [0.0, -40.0],
                    text: "one turn".into(),
                }],
                hidden: [NodeId(1)].into(),
            },
        };
        doc.add(
            "Artisan",
            FeatureKind::Artisan(crate::artisan::Artisan {
                graph,
                ..Default::default()
            }),
        );
    }
}
