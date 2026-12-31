// SPDX-License-Identifier: AGPL-3.0-or-later
//! Graphics, properties, materials and parameters of the all-features document.

use super::{Bodies, Made};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::identity::{Properties, WrittenBy};
use crate::naming::Role;
use serde_json::json;

/// What the document holds beside its features: the In Work Object, graphics,
/// properties, materials, parameters, facts about the file.
pub(super) fn document(doc: &mut Document, made: &Made, place: FeatureId, made_bodies: Bodies) {
    let Made {
        sketch_id, pad_id, ..
    } = *made;
    let on = |role: Role, element: u32| made.on(role, element);
    let Bodies {
        face_sketch,
        bodies,
        rect_id,
    } = made_bodies;
    doc.set_in_work(*bodies.last().unwrap());
    // A deactivated feature.
    if let Some(f) = doc.feature_mut(rect_id) {
        f.deactivated = true;
    }
    // A selection set, a group and a saved search.
    let organisation = &mut doc.state.organisation;
    organisation.put_set(
        "Machined",
        vec![
            crate::organisation::SetItem {
                feature: pad_id,
                sub: None,
            },
            crate::organisation::SetItem {
                feature: pad_id,
                sub: Some(crate::naming::SubName::Face(on(Role::Side, 2))),
            },
        ],
    );
    organisation.add_group("Base", vec![pad_id]);
    organisation.put_search("Pads", "kind=pad");
    let mut template = doc.new_template("Plate", &[pad_id]);
    template.comment = "A plate on a sketch of its own".to_owned();
    template.words = "plate base".to_owned();
    template.id = "6f1c2a52-3f0e-4c57-9d0b-5a8e1c7b2d10".to_owned();
    doc.settle_template(&mut template);
    // A block that remembers where it came from.
    let head = doc.template_mark(&template);
    let block = doc.state.organisation.group_of(pad_id).map_or(0, |g| g.id);
    let as_inserted = doc.feature(pad_id).map(|f| f.kind.clone());
    let origin = crate::template::Origin {
        template: template.id.clone(),
        name: template.name.clone(),
        version: 1,
        mark: head.0,
        frame: head.1,
        inputs: vec![crate::template::OriginInput {
            name: "Profile".into(),
            element: crate::doc::Reference::Plane(sketch_id),
        }],
        values: vec![crate::template::OriginValue {
            name: "Length".into(),
            param: crate::params::ParamRef::feature(pad_id, "FirstLimit\\Length"),
        }],
        features: (as_inserted.into_iter())
            .map(|as_inserted| crate::template::OriginFeature {
                id: pad_id,
                was: pad_id,
                as_inserted,
            })
            .collect(),
    };
    doc.state.organisation.set_origins(block, vec![origin]);
    doc.state.organisation.close_group(block, true);
    doc.state.organisation.put_template(template);
    // A view under a name, with the section that was on.
    doc.state.views.push(crate::named_views::NamedView {
        arrangement: None,
        brings: Some(crate::named_views::Brings::Cut),
        name: "Inside".into(),
        target: [10.0, 0.0, 5.0],
        rotation: [0.0, 0.0, 0.6, 0.8],
        height: 120.0,
        perspective: true,
        cuts: vec![crate::named_views::ViewCut {
            origin: [0.0, 0.0, 5.0],
            normal: [0.0, 0.0, 1.0],
        }],
        corner: true,
        extra: Default::default(),
    });
    // Views that bring back less.
    for brings in [
        crate::named_views::Brings::Places,
        crate::named_views::Brings::View,
    ] {
        let mut less = doc.state.views[0].clone();
        less.name = format!("{brings:?}");
        less.brings = Some(brings);
        doc.state.views.push(less);
    }
    // A macro kept with the part.
    let kept = crate::document_macros::DocumentMacro {
        name: "Say hello".into(),
        text: "// openkangal macro 1\nprint(\"hello\");\n".into(),
        extra: Default::default(),
    };
    doc.state.macros.push(kept);
    // What the shop is told.
    let body = *bodies.last().unwrap();
    doc.state.shop.put_bends(crate::shop_notes::BendOrder {
        body,
        steps: vec![crate::shop_notes::BendStep {
            bend: 0,
            up: true,
            turn: 1.5,
            radius: 2.0,
            length: 60.0,
            reach: [20.0, 80.0],
        }],
    });
    doc.state.shop.put_ordered(crate::shop_notes::OrderedPiece {
        part: "part".into(),
        body,
        print: "0123456789abcdef".into(),
    });
    use crate::shop_notes::KeptValue as V;
    let rows = [
        ("f_a", V::Length(6.0)),
        ("f_b", V::Angle(0.05)),
        ("f_c", V::Number(60.0)),
        ("f_d", V::Integer(2)),
        ("f_e", V::Choice(1)),
        ("f_f", V::Flag(true)),
        ("f_g", V::Text("G53".into())),
    ];
    let end = crate::naming::Role::EndCap;
    let face = crate::naming::FaceName::new(pad_id, end, crate::sketch::ElementId(1), 0);
    doc.state.shop.paths.push(crate::shop_notes::KeptPath {
        name: "Holes 1".into(),
        command: "make_drill_program".into(),
        face,
        print: "fedcba9876543210".into(),
        left_out: vec![1],
        away: vec![crate::naming::SubName::Face(face)],
        most_turns: Some(2500.0),
        rows: rows.map(|(k, v)| (k.to_owned(), v)).into(),
    });
    // The sketch and the pad as if a plugin had made them.
    doc.state
        .plugin_results
        .push(result_of_a_plugin(sketch_id, pad_id));
    // A computation of one, with everything it can show.
    doc.state.computations.push(a_computation());
    doc.state.last_computation = 1;
    doc.state.set_remark(pad_id, "Thick enough for the thread.");
    doc.state.notes = super::part_notes::notes(pad_id);
    // Graphic properties: a body colour, a half transparent feature, a dashed
    // sketch, one face override.
    let g = |g: crate::graphics::Graphics| g;
    doc.state.graphics.set(
        *bodies.last().unwrap(),
        g(crate::graphics::Graphics {
            fill: Some([200, 40, 40]),
            ..Default::default()
        }),
    );
    doc.state.graphics.set(
        pad_id,
        g(crate::graphics::Graphics {
            fill: Some([20, 120, 220]),
            opacity: Some(50),
            ..Default::default()
        }),
    );
    doc.state.graphics.set(
        sketch_id,
        g(crate::graphics::Graphics {
            line_color: Some([0, 160, 0]),
            line_width: Some(crate::graphics::LineWidth::Thick),
            line_type: Some(crate::graphics::LineType::Dashed),
            ..Default::default()
        }),
    );
    doc.state.graphics.set(
        place,
        g(crate::graphics::Graphics {
            line_width: Some(crate::graphics::LineWidth::Thin),
            line_type: Some(crate::graphics::LineType::Dotted),
            ..Default::default()
        }),
    );
    doc.state.graphics.set(
        face_sketch,
        g(crate::graphics::Graphics {
            line_width: Some(crate::graphics::LineWidth::Medium),
            line_type: Some(crate::graphics::LineType::Solid),
            ..Default::default()
        }),
    );
    doc.state.graphics.set_face(
        on(Role::Side, 2),
        g(crate::graphics::Graphics {
            fill: Some([255, 255, 0]),
            ..Default::default()
        }),
    );
    doc.state.properties = Properties {
        part_number: Some("P-100".into()),
        description: Some("Test part".into()),
        material: Some("Steel".into()),
        nomenclature: Some("Bracket".into()),
        revision: Some("B".into()),
        definition: Some("Mounting bracket".into()),
        source: crate::product::SourceKind::Made,
        custom: [("Supplier".to_string(), "ACME".to_string())].into(),
    };
    // Materials: the part's, and bodies' own of the other four families (the
    // bodies first; the file keeps an entry of any id, so this document needs
    // no more bodies than it has).
    {
        use crate::material::{builtin, Target};
        let bodies: Vec<FeatureId> = doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Body))
            .chain(
                doc.state
                    .features
                    .iter()
                    .filter(|f| !matches!(f.kind, FeatureKind::Body | FeatureKind::Plane(_))),
            )
            .map(|f| f.id)
            .take(4)
            .collect();
        doc.state.materials.set(Target::Part, builtin("Steel"));
        for (&body, name) in bodies.iter().zip(["ABS", "Oak", "Glass", "Water"]) {
            doc.state.materials.set(Target::Body(body), builtin(name));
        }
    }
    // Parameters and relations: a user parameter of every kind, a formula on
    // the pad's length that keeps its value, one on a user parameter, a
    // deactivated one.
    {
        use crate::params::{ParamKind, ParamRef};
        let length = ParamRef::feature(pad_id, "FirstLimit\\Length");
        let now = doc.param_value(&length).unwrap().0;
        doc.add_user_param(ParamKind::Length, Some("Half"), now / 2.0)
            .unwrap();
        let tilt = doc.add_user_param(ParamKind::Angle, None, 0.5).unwrap();
        // Limits and a comment.
        let limits = crate::params::limits::ParamLimits {
            min: Some(0.25),
            max: Some(1.0),
            values: vec![0.25, 0.5, 1.0],
            locked: true,
        };
        doc.set_param_limits(tilt, limits).unwrap();
        doc.set_param_comment(tilt, "The tilt of the bracket")
            .unwrap();
        let k = doc.add_user_param(ParamKind::Real, Some("k"), 2.0).unwrap();
        let n = doc.add_user_param(ParamKind::Integer, None, 3.0).unwrap();
        doc.set_formula(&length, "Half * k").unwrap();
        doc.set_formula(&ParamRef::User(n), "round(k * 1.5)")
            .unwrap();
        doc.set_formula(&ParamRef::User(k), "2").unwrap();
        doc.state.parameters.relations[2].deactivated = true;
        doc.state.parameters.user[2].comment = "scale".into();
        // A design table, rules and checks.
        let size = doc
            .add_user_param(ParamKind::Length, Some("Size"), 8.0)
            .unwrap();
        let table = doc
            .add_design_table(
                vec!["Size (mm)".into()],
                vec![vec!["8".into()]],
                Some("sizes.csv".into()),
            )
            .unwrap();
        doc.link_column(table, 0, &ParamRef::User(size)).unwrap();
        doc.state.parameters.tables[0].comment = "sizes".into();
        // The first row was taken out: the one that is left keeps its number.
        doc.state.parameters.tables[0].row_ids = vec![2];
        doc.state.parameters.tables[0].rows_made = 2;
        doc.add_user_param(ParamKind::Real, Some("Ribs"), 2.0)
            .unwrap();
        doc.set_rule(None, "if Size > 5mm { Ribs = 2 }").unwrap();
        doc.state.parameters.rules[0].deactivated = true;
        for kind in crate::params::CheckKind::ALL {
            doc.set_check(None, kind, "Size > 1mm", "too small")
                .unwrap();
        }
        doc.state.parameters.checks[0].deactivated = true;
        // What the part costs: one price from a parameter, one that is missing.
        {
            use crate::params::costing::{Costing, Outcome, TOTAL};
            let mut costing = Costing::new(FeatureId(4), "mill");
            costing.coated = true;
            costing.shop = serde_json::json!({ "kshop": 2, "name": "", "values": {} });
            costing.links = [("price_light".to_owned(), ParamRef::User(k))].into();
            let first = doc.set_costing(costing.clone(), &["material"]).unwrap();
            let mut material = kangal_base::price::Sum::default();
            material.add(Some(2.0), 1.5);
            let mut total = material.clone();
            total.add(None, 1.0);
            let outcome = Outcome {
                results: [(TOTAL.to_owned(), total), ("material".to_owned(), material)].into(),
                currency: "EUR".into(),
                missing: vec!["mk_mill_rate".into()],
                stamp: "1".into(),
            };
            doc.keep_cost(first, outcome);
            // The second one counts from now on.
            doc.set_costing(costing, &[]).unwrap();
        }
        // The other kinds of values, one of them important and in a folder.
        for (kind, name, value) in [
            (ParamKind::Truth, "Coated", 1.0),
            (ParamKind::Area, "Opening", 25.0),
            (ParamKind::Volume, "Filling", 1000.0),
            (ParamKind::Mass, "Load", 2.0),
            (ParamKind::Force, "Pull", 50.0),
        ] {
            doc.add_user_param(kind, Some(name), value).unwrap();
        }
        let label = doc
            .add_user_param(ParamKind::Text, Some("Label"), 0.0)
            .unwrap();
        let words = crate::params::value::Held::Text("K-12".into());
        doc.set_param_held(&ParamRef::User(label), &words).unwrap();
        doc.set_param_folder(label, "Marking").unwrap();
        let grade = doc
            .add_user_param(ParamKind::Choice, Some("Grade"), 0.0)
            .unwrap();
        doc.set_param_options(grade, vec!["fine".into(), "coarse".into()])
            .unwrap();
        doc.set_param_shown(grade, true).unwrap();
        // A law that reads a parameter keeps the value it read.
        let body = crate::law::LawExpr::parse(&doc, "Half * t").unwrap();
        doc.add(
            "Law",
            FeatureKind::Law(crate::law::Law {
                formal: crate::law::FormalKind::Real,
                output: ParamKind::Length,
                body,
                curves: None,
            }),
        );
    }
    doc.state.origin_axes_hidden = true;
    doc.state.units = Some(crate::units::UnitSystem::Cm);
    doc.meta.origin = Some("00000000-0000-4000-8000-000000000000".into());
    doc.meta.created = Some("2026-11-17T08:00:00Z".into());
    doc.meta.revision = Some(json!({
        "label": "B", "author": "someone", "date": "2026-11-17T09:00:00Z",
        "comment": "first release", "content_hash": "sha256:00",
    }));
    doc.meta.written_by = Some(WrittenBy::this_build());
    // The part-wide constraint numbers.
    doc.state.number_constraints();
}

/// Of a plugin's dialog with every kind of row.
fn result_of_a_plugin(sketch: FeatureId, pad: FeatureId) -> crate::plugin_result::PluginResult {
    use crate::plugin_result::{MadeFeature, MadeParameter, Picked, PluginResult, RowValue};
    use crate::reference::{FramePart, FrameRef};
    let value = |row: &str, value| RowValue {
        row: row.into(),
        value: Some(value),
        ..RowValue::default()
    };
    let pick = |row: &str, pick| RowValue {
        row: row.into(),
        pick: Some(pick),
        ..RowValue::default()
    };
    let face = crate::naming::FaceName::new(pad, Role::EndCap, crate::sketch::ElementId(1), 0);
    let mut table = value("table", json!("a,b\n1,2\n"));
    table.file = Some("sizes.csv".into());
    let made = |feature, kind: &str| MadeFeature {
        feature,
        kind: kind.into(),
        name: format!("{kind}.1"),
        look: crate::graphics::Graphics {
            fill: Some([20, 120, 220]),
            ..Default::default()
        },
        state: "00c0ffee00c0ffee".into(),
    };
    PluginResult {
        plugin: "plates".into(),
        plugin_name: "Plates".into(),
        version: "1.2.0".into(),
        command: "plate".into(),
        command_name: "Plate...".into(),
        rows: vec![
            value("width", json!(80.0)),
            value("round", json!(true)),
            table,
            pick("on", Picked::Feature(FeatureId(1))),
            pick(
                "face",
                Picked::Sub {
                    feature: pad,
                    name: crate::naming::SubName::Face(face),
                },
            ),
            pick(
                "line",
                Picked::Element {
                    sketch,
                    element: crate::sketch::ElementId(1),
                },
            ),
            pick("axis", Picked::Frame(FrameRef::origin(FramePart::X))),
            RowValue {
                row: "free".into(),
                picks: vec![Picked::Feature(FeatureId(1)), Picked::Feature(pad)],
                ..RowValue::default()
            },
        ],
        made: vec![made(sketch, "Sketch"), made(pad, "Pad")],
        parameters: vec![MadeParameter {
            id: crate::params::ParamId(1),
            name: "Width".into(),
            state: "00c0ffee00c0ffee".into(),
        }],
        extra: Default::default(),
    }
}

fn a_computation() -> crate::computation::Computation {
    use crate::computation::{
        Computation, Computed, Head, Shown, ShownAxis, ShownCell, ShownChart, ShownLine, ShownTable,
    };
    use crate::plugin_result::{PluginResult, RowValue};
    let head = |name: &str, quantity: &str| Head {
        name: name.into(),
        quantity: quantity.into(),
    };
    let axis = |name: &str, quantity: &str, logarithmic| ShownAxis {
        head: head(name, quantity),
        logarithmic,
    };
    let line = ShownLine {
        name: "cold".into(),
        points: vec![[1.0, 0.5], [10.0, 2.0]],
    };
    Computation {
        id: 1,
        name: "Flow".into(),
        of: PluginResult {
            plugin: "pipes".into(),
            plugin_name: "Pipes".into(),
            version: "1.0.0".into(),
            command: "flow".into(),
            command_name: "Flow...".into(),
            rows: vec![RowValue {
                row: "pressure".into(),
                value: Some(json!(0.5)),
                ..RowValue::default()
            }],
            ..PluginResult::default()
        },
        as_parameters: true,
        shown: Shown {
            results: vec![Computed {
                head: head("Speed", "speed"),
                value: 1500.0,
                parameter: Some(crate::params::ParamId(1)),
            }],
            tables: vec![ShownTable {
                name: "Pieces".into(),
                heads: vec![head("Piece", ""), head("Loss", "pressure")],
                rows: vec![vec![
                    ShownCell::Text("bend".into()),
                    ShownCell::Number(0.01),
                ]],
            }],
            charts: vec![ShownChart {
                name: "Loss over the speed".into(),
                x: axis("Speed", "speed", true),
                y: axis("Loss", "pressure", false),
                lines: vec![line],
            }],
        },
        extra: Default::default(),
    }
}
