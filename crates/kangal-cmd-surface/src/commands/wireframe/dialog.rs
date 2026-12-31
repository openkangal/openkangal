// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialog as a command: rows, picks, preview and OK.

use super::super::feature;
use super::result::split_elements;
use super::tool::{
    boundary_choice, extract_choice, ListMode, Need, BOUNDARY_PROPAGATION, CIRCLE_TYPES,
    DISASSEMBLE_MODES, EXTRACT_PROPAGATION, INTERSECT_RESULTS, LIST_MODES, MAX_INSTANCES,
    PARALLEL_CORNERS, PARALLEL_MODES, PROJECT_SMOOTHING, PROJECT_TYPES, SPLINE_INSERT,
};
use super::{Tool, WireCommand, NOTE};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, Reference, RotationMode, TranslationMode};
use crate::gsd_curve::HelixType;
use crate::i18n::Lang;
use crate::operations as ops;
use crate::operations::{Disassemble, Moved};
use crate::reference::final_body;
use crate::spline_ways::SplineWay;
use crate::wireframe as wf;
use crate::wireframe::{CircleMode, CornerRadius, Propagation};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

impl Command for WireCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        self.tool.id()
    }

    fn prompt(&self) -> &'static str {
        match self.defs().get(self.active).map(|d| d.need) {
            Some(Need::Point) if self.tool == Tool::Boundary => "prompt_boundary_limit",
            Some(Need::Subs) if self.tool == Tool::Join => "prompt_join_left_out",
            Some(Need::Point) => "prompt_gsd_point",
            Some(Need::Points) => "prompt_gsd_points",
            Some(Need::Curve) if self.tool == Tool::Helix => "prompt_helix_profile",
            Some(Need::Curve) => "prompt_spline_neighbour",
            Some(Need::Plane | Need::Support | Need::Face) => "prompt_gsd_support",
            Some(Need::Direction) => "prompt_gsd_along",
            Some(Need::Subs) => "prompt_gsd_subs",
            Some(Need::Elements) => "prompt_gsd_projected",
            Some(Need::Shape) => "prompt_gsd_shape",
            Some(Need::Shapes) if self.tool == Tool::Disassemble => "prompt_gsd_shape",
            Some(Need::Shapes) if self.tool == Tool::Join => "prompt_gsd_shapes",
            Some(Need::Shapes) => "prompt_gsd_moved",
            Some(Need::Axis) => "prompt_rot_axis",
            Some(Need::SymmetryElement) => "prompt_sym_reference",
            Some(Need::ScalingReference) => "prompt_scale_reference",
            Some(Need::AxisSystem) => "prompt_gsd_axis_system",
            Some(Need::Law) => "prompt_gsd_law",
            Some(Need::RefPoint) => "prompt_gsd_point",
            Some(Need::RotationElement) => "prompt_rot_elements",
            Some(Need::Touched) => "prompt_circle_element",
            Some(Need::Element | Need::Many) | None => "prompt_gsd_element",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        let filter = match self.defs().get(self.active).map(|d| d.need) {
            Some(Need::Direction) => SelFilter::Direction,
            Some(Need::Axis) => SelFilter::Axis,
            Some(Need::SymmetryElement) => SelFilter::SymmetryElement,
            Some(Need::ScalingReference) => SelFilter::ScalingReference,
            Some(Need::RefPoint) => SelFilter::RefPoint,
            Some(Need::RotationElement) => SelFilter::RotationElement,
            _ => SelFilter::Wireframe,
        };
        Request {
            pick: Some(filter),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        let choice = |key, options, selected| Field {
            key,
            value: FieldValue::Choice { options, selected },
        };
        match self.tool {
            Tool::Circle => rows.push(choice(
                "f_gsd_circle_type",
                CIRCLE_TYPES,
                self.mode as usize,
            )),
            Tool::Projection => rows.push(choice(
                "f_gsd_project_type",
                PROJECT_TYPES,
                usize::from(self.along),
            )),
            Tool::Translate => rows.push(choice(
                "f_tr_mode",
                super::super::choices::PART_TRANSLATION_MODES,
                TranslationMode::ALL
                    .iter()
                    .position(|m| *m == self.tr_mode)
                    .unwrap_or(0),
            )),
            Tool::Rotate => rows.push(choice(
                "f_rot_mode",
                super::super::choices::ROTATION_MODES,
                RotationMode::ALL
                    .iter()
                    .position(|m| *m == self.rot_mode)
                    .unwrap_or(0),
            )),
            _ => {}
        }
        for (k, def) in self.defs().iter().enumerate() {
            let filled = match self.picks[k].as_slice() {
                [] => None,
                [one] => Some(*one),
                many => Some(Pick::Several(many.len())),
            };
            rows.push(Field {
                key: def.key,
                value: FieldValue::Slot {
                    filled,
                    active: self.active == k,
                },
            });
        }
        match self.tool {
            Tool::Circle => {
                if matches!(
                    self.mode,
                    CircleMode::CenterRadius | CircleMode::TwoElements
                ) {
                    rows.push(Field {
                        key: "f_gsd_radius",
                        value: FieldValue::Length(self.radius),
                    });
                    rows.push(Field {
                        key: "f_circle_diameter",
                        value: FieldValue::Length(2.0 * self.radius),
                    });
                }
                if self.mode.touched() > 0 {
                    rows.push(Field {
                        key: "f_circle_solution",
                        value: FieldValue::Integer {
                            value: i64::from(self.solution) + 1,
                            min: 1,
                            max: 99,
                        },
                    });
                }
                rows.push(Field {
                    key: "f_gsd_whole",
                    value: FieldValue::Bool(self.whole),
                });
                if !self.whole && self.mode.touched() > 1 {
                    rows.push(Field {
                        key: "f_circle_other_part",
                        value: FieldValue::Bool(self.other_part),
                    });
                } else if !self.whole && self.mode != CircleMode::ThreePoints {
                    rows.push(Field {
                        key: "f_gsd_start",
                        value: FieldValue::Angle(self.start),
                    });
                    rows.push(Field {
                        key: "f_gsd_end",
                        value: FieldValue::Angle(self.end),
                    });
                }
            }
            Tool::Polyline => {
                rows.push(Field {
                    key: "f_gsd_radius",
                    value: FieldValue::Length(self.radius),
                });
                // A radius per point: the corner, counted from 1 as
                // the points are listed, and its radius.
                let range = self.corner_range();
                if !range.is_empty() {
                    let corner = self.corner.clamp(range.start, range.end - 1);
                    rows.push(Field {
                        key: "f_gsd_corner",
                        value: FieldValue::Integer {
                            value: corner as i64 + 1,
                            min: range.start as i64 + 1,
                            max: range.end as i64,
                        },
                    });
                    rows.push(Field {
                        key: "f_gsd_corner_radius",
                        value: FieldValue::Length(self.corner_radius(corner)),
                    });
                }
                rows.push(Field {
                    key: "f_gsd_closed",
                    value: FieldValue::Bool(self.closed),
                });
            }
            Tool::Helix => {
                let kind = self.helix.kind;
                rows.push(choice("f_gsd_helix_type", HelixType::OPTIONS, kind.index()));
                let parts = kind == HelixType::Parts;
                if parts {
                    rows.extend(self.coil_rows());
                }
                if !parts && kind != HelixType::HeightRevolutions {
                    rows.push(Field {
                        key: "f_gsd_pitch",
                        value: FieldValue::Length(self.helix.pitch),
                    });
                }
                if !parts && kind != HelixType::PitchRevolutions {
                    rows.push(Field {
                        key: "f_gsd_height",
                        value: FieldValue::Length(self.helix.height),
                    });
                }
                if parts {
                    // Each part has its own.
                } else if kind != HelixType::HeightPitch {
                    rows.push(Field {
                        key: "f_gsd_revolutions",
                        value: FieldValue::Number(self.helix.revolutions),
                    });
                } else {
                    // The Law row: Constant or S type (to an end pitch).
                    rows.push(Field {
                        key: "f_gsd_s_law",
                        value: FieldValue::Bool(self.helix.end_pitch.is_some()),
                    });
                    if let Some(p) = self.helix.end_pitch {
                        rows.push(Field {
                            key: "f_gsd_end_pitch",
                            value: FieldValue::Length(p),
                        });
                    }
                }
                rows.push(Field {
                    key: "f_gsd_clockwise",
                    value: FieldValue::Bool(self.helix.clockwise),
                });
                for (key, v) in [
                    ("f_gsd_starting_angle", self.helix.start_angle),
                    ("f_gsd_taper", self.helix.taper),
                ] {
                    rows.push(Field {
                        key,
                        value: FieldValue::Angle(v),
                    });
                }
                rows.push(Field {
                    key: "f_gsd_inward",
                    value: FieldValue::Bool(self.helix.inward),
                });
            }
            Tool::Spline if self.ways.way != SplineWay::Through => rows.extend(self.way_rows()),
            Tool::Spline => {
                rows.extend(self.way_rows());
                let inner = self.inner_points();
                if inner > 0 {
                    // Which point the fourth box's tangent belongs to,
                    // counted from 1 as the points are listed.
                    rows.push(Field {
                        key: "f_gsd_tangent_point",
                        value: FieldValue::Integer {
                            value: self.tangent_point.clamp(1, inner) as i64 + 1,
                            min: 2,
                            max: inner as i64 + 1,
                        },
                    });
                }
                if !self.boxes[0].is_empty() {
                    let shape = self.shape();
                    rows.push(Field {
                        key: "f_spline_point",
                        value: FieldValue::Integer {
                            value: shape.point as i64 + 1,
                            min: 1,
                            max: self.boxes[0].len() as i64,
                        },
                    });
                    rows.push(choice("f_spline_insert", SPLINE_INSERT, self.insert));
                    if !self.closed {
                        rows.push(Field {
                            key: "f_spline_tension",
                            value: FieldValue::Number(shape.tension),
                        });
                        rows.push(Field {
                            key: "f_spline_radius",
                            value: FieldValue::Length(shape.radius.unwrap_or(0.0)),
                        });
                    }
                }
                rows.push(Field {
                    key: "f_gsd_close_spline",
                    value: FieldValue::Bool(self.closed),
                });
            }
            Tool::Parallel => {
                rows.push(Field {
                    key: "f_gsd_offset",
                    value: FieldValue::Length(self.parallel.distance),
                });
                rows.push(choice(
                    "f_gsd_parallel_mode",
                    PARALLEL_MODES,
                    usize::from(self.parallel.geodesic),
                ));
                rows.push(Field {
                    key: "f_gsd_reverse",
                    value: FieldValue::Bool(self.parallel.reversed),
                });
                rows.push(choice(
                    "f_parallel_corners",
                    PARALLEL_CORNERS,
                    usize::from(self.parallel.sharp),
                ));
                rows.push(Field {
                    key: "f_gsd_parallel_both",
                    value: FieldValue::Bool(self.parallel.both_sides),
                });
            }
            Tool::Projection => {
                rows.push(Field {
                    key: "f_gsd_project_nearest",
                    value: FieldValue::Bool(self.nearest),
                });
                rows.push(choice(
                    "f_gsd_project_smoothing",
                    PROJECT_SMOOTHING,
                    self.smoothing,
                ));
                if self.smoothing > 0 {
                    rows.push(Field {
                        key: "f_gsd_project_smooth",
                        value: FieldValue::Length(self.deviation),
                    });
                }
            }
            Tool::Intersection => {
                rows.push(choice(
                    "f_isect_result",
                    INTERSECT_RESULTS,
                    usize::from(self.area),
                ));
                if !self.area {
                    for (key, v) in [
                        ("f_isect_extend1", self.extend[0]),
                        ("f_isect_extend2", self.extend[1]),
                        ("f_isect_passing", self.passing),
                    ] {
                        rows.push(Field {
                            key,
                            value: FieldValue::Bool(v),
                        });
                    }
                }
            }
            Tool::Sphere => {
                rows.push(Field {
                    key: "f_gsd_radius",
                    value: FieldValue::Length(self.radius),
                });
                if !self.sphere.whole {
                    for (key, v) in [
                        ("f_gsd_parallel_start", self.sphere.parallel_start),
                        ("f_gsd_parallel_end", self.sphere.parallel_end),
                        ("f_gsd_meridian_start", self.sphere.meridian_start),
                        ("f_gsd_meridian_end", self.sphere.meridian_end),
                    ] {
                        rows.push(Field {
                            key,
                            value: FieldValue::Angle(v),
                        });
                    }
                }
                rows.push(Field {
                    key: "f_gsd_whole_sphere",
                    value: FieldValue::Bool(self.sphere.whole),
                });
            }
            Tool::Cylinder => {
                rows.push(Field {
                    key: "f_gsd_radius",
                    value: FieldValue::Length(self.radius),
                });
                rows.push(Field {
                    key: "f_gsd_length1",
                    value: FieldValue::Length(self.cylinder.first),
                });
                rows.push(Field {
                    key: "f_gsd_length2",
                    value: FieldValue::Length(self.cylinder.second_length()),
                });
                rows.push(Field {
                    key: "f_gsd_mirrored",
                    value: FieldValue::Bool(self.cylinder.mirrored),
                });
            }
            Tool::Boundary => {
                rows.push(choice(
                    "f_gsd_propagation",
                    BOUNDARY_PROPAGATION,
                    boundary_choice(self.propagation),
                ));
                if self.boxes[1..3].iter().any(|b| !b.is_empty()) {
                    rows.push(Field {
                        key: "f_boundary_other_part",
                        value: FieldValue::Bool(self.other_part),
                    });
                }
            }
            Tool::Extract => {
                rows.push(choice(
                    "f_gsd_propagation",
                    EXTRACT_PROPAGATION,
                    extract_choice(self.propagation),
                ));
                if self.propagation == Propagation::Tangent {
                    rows.push(Field {
                        key: "f_extract_angle",
                        value: FieldValue::Angle(self.turn),
                    });
                }
                rows.push(Field {
                    key: "f_extract_complement",
                    value: FieldValue::Bool(self.complement),
                });
            }
            Tool::Join => {
                rows.push(Field {
                    key: "f_gsd_connexity",
                    value: FieldValue::Bool(self.connexity),
                });
                rows.push(Field {
                    key: "f_gsd_tangency",
                    value: FieldValue::Bool(self.tangency),
                });
                if self.tangency {
                    rows.push(Field {
                        key: "f_join_angle",
                        value: FieldValue::Angle(self.tangent),
                    });
                }
                rows.push(Field {
                    key: "f_gsd_merge",
                    value: FieldValue::Length(self.merge),
                });
                rows.push(Field {
                    key: "f_gsd_simplify",
                    value: FieldValue::Bool(self.simplify),
                });
                if self.simplify {
                    rows.push(Field {
                        key: "f_gsd_simplify_curved",
                        value: FieldValue::Bool(self.simplify_curved),
                    });
                }
                rows.push(choice(
                    "f_gsd_list_mode",
                    LIST_MODES,
                    self.list_mode as usize,
                ));
            }
            Tool::Disassemble => rows.push(choice(
                "f_gsd_disassemble_mode",
                DISASSEMBLE_MODES,
                usize::from(!self.cells),
            )),
            Tool::Translate => match self.tr_mode {
                TranslationMode::Direction => rows.push(Field {
                    key: "f_tr_distance",
                    value: FieldValue::Length(self.distance),
                }),
                TranslationMode::PointToPoint => {}
                TranslationMode::Coordinates => {
                    for (key, v) in [
                        ("f_tr_x", self.vector.x),
                        ("f_tr_y", self.vector.y),
                        ("f_tr_z", self.vector.z),
                    ] {
                        rows.push(Field {
                            key,
                            value: FieldValue::Length(v),
                        });
                    }
                }
            },
            Tool::Rotate => {
                if self.rot_mode == RotationMode::AxisAngle {
                    rows.push(Field {
                        key: "f_rot_angle",
                        value: FieldValue::Angle(self.angle),
                    })
                }
            }
            Tool::Scaling => rows.push(Field {
                key: "f_scale_ratio",
                value: FieldValue::Number(self.ratio),
            }),
            Tool::Invert | Tool::Symmetry => {}
        }
        if self.moves() && self.editing.is_none() {
            rows.push(Field {
                key: "f_gsd_hide_initial",
                value: FieldValue::Bool(self.hide_initial),
            });
            // Repeat object after OK and its Instance(s) count.
            rows.push(Field {
                key: "f_gsd_repeat",
                value: FieldValue::Bool(self.repeat),
            });
            if self.repeat {
                rows.push(Field {
                    key: "f_gsd_instances",
                    value: FieldValue::Integer {
                        value: self.instances as i64,
                        min: 1,
                        max: MAX_INSTANCES as i64,
                    },
                });
            }
        }
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        for k in 0..self.boxes.len() {
            self.picks[k] = self.boxes[k]
                .iter()
                .map(|r| crate::transformation::pick_of(cx, r))
                .collect();
        }
        self.result = self.result(cx).map(|b| preview_mesh(&b.solid));
    }

    fn field_enabled(&self, key: &str) -> bool {
        match (self.tool, key) {
            // Mirrored extent: the second length is the first.
            (Tool::Cylinder, "f_gsd_length2") => !self.cylinder.mirrored,
            // A law or a point says how far.
            (Tool::Parallel, "f_gsd_offset") => {
                self.boxes[2].is_empty() && self.boxes[3].is_empty()
            }
            (Tool::Parallel, "f_gsd_reverse") => {
                self.boxes[3].is_empty() || !self.boxes[2].is_empty()
            }
            (Tool::Parallel, "f_parallel_corners") => self.boxes[2].is_empty(),
            // A closed spline has no end tangents.
            (
                Tool::Spline,
                "f_gsd_start_tangent"
                | "f_gsd_end_tangent"
                | "f_spline_start_curve"
                | "f_spline_end_curve",
            ) => !self.closed,
            // A profile says how wide the coil is.
            (Tool::Helix, "f_gsd_taper" | "f_gsd_inward") => {
                self.helix.kind != HelixType::Parts || self.boxes[2].is_empty()
            }
            // A whole surface or a face gives its complete boundary: the
            // propagation only means something from an edge.
            (Tool::Boundary, "f_gsd_propagation") => self.boxes.first().is_some_and(|b| {
                b.iter()
                    .any(|r| matches!(r, Reference::Sub(crate::naming::SubName::Edge(_))))
            }),
            _ => true,
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let defs = self.defs();
        if let FieldValue::Slot { filled, active } = value {
            if let Some(k) = defs.iter().position(|d| d.key == key) {
                if filled.is_none() {
                    self.boxes[k].clear();
                    self.picks[k].clear();
                }
                if active {
                    self.active = k;
                }
            }
            return;
        }
        match (key, value) {
            ("f_gsd_circle_type", FieldValue::Choice { selected, .. }) => {
                let mode = CircleMode::ALL.get(selected).copied().unwrap_or_default();
                if mode != self.mode {
                    // The centre and support carry over between the centre
                    // modes; the points do not.
                    let centred =
                        |m| matches!(m, CircleMode::CenterRadius | CircleMode::CenterPoint);
                    if !(centred(mode) && centred(self.mode)) {
                        self.boxes = Default::default();
                        self.picks = Default::default();
                    } else {
                        self.boxes[2].clear();
                        self.picks[2].clear();
                    }
                    self.mode = mode;
                    self.active = 0;
                }
            }
            ("f_gsd_project_type", FieldValue::Choice { selected, .. }) => {
                self.along = selected == 1;
                if !self.along {
                    self.boxes[2].clear();
                    self.picks[2].clear();
                    self.active = self.active.min(1);
                }
            }
            ("f_gsd_propagation", FieldValue::Choice { selected, .. }) => {
                self.propagation = match (self.tool, selected) {
                    (Tool::Boundary, 0) => Propagation::Complete,
                    (Tool::Boundary, 1) | (Tool::Extract, 0) => Propagation::Point,
                    (Tool::Boundary, 2) | (Tool::Extract, 1) => Propagation::Tangent,
                    _ => Propagation::None,
                };
            }
            ("f_gsd_radius", FieldValue::Length(v)) => self.radius = v,
            ("f_circle_diameter", FieldValue::Length(v)) => self.radius = 0.5 * v,
            ("f_gsd_parallel_start", FieldValue::Angle(v)) => self.sphere.parallel_start = v,
            ("f_gsd_parallel_end", FieldValue::Angle(v)) => self.sphere.parallel_end = v,
            ("f_gsd_meridian_start", FieldValue::Angle(v)) => self.sphere.meridian_start = v,
            ("f_gsd_meridian_end", FieldValue::Angle(v)) => self.sphere.meridian_end = v,
            ("f_gsd_whole_sphere", FieldValue::Bool(v)) => self.sphere.whole = v,
            ("f_gsd_length1", FieldValue::Length(v)) => self.cylinder.first = v,
            ("f_gsd_length2", FieldValue::Length(v)) => self.cylinder.second = v,
            ("f_gsd_mirrored", FieldValue::Bool(v)) => self.cylinder.mirrored = v,
            ("f_gsd_pitch", FieldValue::Length(v)) => self.helix.pitch = v,
            ("f_gsd_helix_type", FieldValue::Choice { selected, .. }) => {
                self.helix.kind = HelixType::from_index(selected);
                if self.helix.kind == HelixType::Parts {
                    self.first_coils();
                }
            }
            ("f_gsd_revolutions", FieldValue::Number(v)) => self.helix.revolutions = v,
            ("f_gsd_s_law", FieldValue::Bool(v)) => {
                self.helix.end_pitch =
                    v.then_some(self.helix.end_pitch.unwrap_or(self.helix.pitch));
            }
            ("f_gsd_end_pitch", FieldValue::Length(v)) => self.helix.end_pitch = Some(v),
            ("f_gsd_tangent_point", FieldValue::Integer { value, .. }) => {
                let inner = self.inner_points().max(1);
                self.show_tangent((value - 1).clamp(1, inner as i64) as usize);
            }
            (
                "f_spline_way" | "f_spline_degree" | "f_spline_parameter" | "f_spline_start_as"
                | "f_spline_end_as",
                value,
            ) => self.set_way_row(key, &value),
            (
                "f_helix_wire"
                | "f_helix_parts"
                | "f_helix_part"
                | "f_helix_turns"
                | "f_helix_part_pitch"
                | "f_helix_part_end_pitch",
                value,
            ) => self.set_coil_row(key, &value),
            ("f_spline_point", FieldValue::Integer { value, .. }) => {
                self.shape_point = (value - 1).max(0) as usize;
            }
            ("f_spline_insert", FieldValue::Choice { selected, .. }) => self.insert = selected,
            ("f_spline_tension", FieldValue::Number(v)) => self.set_shape(|s| s.tension = v),
            // 0: as the spline bends.
            ("f_spline_radius", FieldValue::Length(v)) => {
                self.set_shape(|s| s.radius = (v != 0.0).then_some(v));
            }
            ("f_gsd_offset", FieldValue::Length(v)) => self.parallel.distance = v,
            ("f_gsd_parallel_mode", FieldValue::Choice { selected, .. }) => {
                self.parallel.geodesic = selected == 1
            }
            ("f_gsd_reverse", FieldValue::Bool(v)) => self.parallel.reversed = v,
            ("f_parallel_corners", FieldValue::Choice { selected, .. }) => {
                self.parallel.sharp = selected == 1
            }
            ("f_gsd_parallel_both", FieldValue::Bool(v)) => self.parallel.both_sides = v,
            ("f_gsd_project_nearest", FieldValue::Bool(v)) => self.nearest = v,
            ("f_gsd_project_smoothing", FieldValue::Choice { selected, .. }) => {
                self.smoothing = selected;
            }
            ("f_gsd_project_smooth", FieldValue::Length(v)) => self.deviation = v,
            ("f_isect_result", FieldValue::Choice { selected, .. }) => self.area = selected == 1,
            ("f_isect_extend1", FieldValue::Bool(v)) => self.extend[0] = v,
            ("f_isect_extend2", FieldValue::Bool(v)) => self.extend[1] = v,
            ("f_isect_passing", FieldValue::Bool(v)) => self.passing = v,
            ("f_extract_angle", FieldValue::Angle(v)) => self.turn = v,
            ("f_gsd_height", FieldValue::Length(v)) => self.helix.height = v,
            ("f_gsd_clockwise", FieldValue::Bool(v)) => self.helix.clockwise = v,
            ("f_gsd_starting_angle", FieldValue::Angle(v)) => self.helix.start_angle = v,
            ("f_gsd_taper", FieldValue::Angle(v)) => self.helix.taper = v,
            ("f_gsd_inward", FieldValue::Bool(v)) => self.helix.inward = v,
            ("f_gsd_close_spline", FieldValue::Bool(v)) => self.closed = v,
            ("f_circle_solution", FieldValue::Integer { value, .. }) => {
                self.solution = (value - 1).clamp(0, 98) as u32;
            }
            ("f_circle_other_part", FieldValue::Bool(v)) => self.other_part = v,
            ("f_gsd_start", FieldValue::Angle(v)) => self.start = v,
            ("f_gsd_end", FieldValue::Angle(v)) => self.end = v,
            ("f_gsd_whole", FieldValue::Bool(v)) => self.whole = v,
            ("f_gsd_closed", FieldValue::Bool(v)) => self.closed = v,
            ("f_gsd_corner", FieldValue::Integer { value, .. }) => {
                self.corner = (value - 1).max(0) as usize
            }
            ("f_gsd_corner_radius", FieldValue::Length(v)) => {
                let range = self.corner_range();
                if !range.is_empty() {
                    let point = self.corner.clamp(range.start, range.end - 1);
                    self.corners.retain(|c| c.point != point);
                    self.corners.push(CornerRadius { point, radius: v });
                    self.corners.sort_by_key(|c| c.point);
                }
            }
            ("f_gsd_connexity", FieldValue::Bool(v)) => self.connexity = v,
            ("f_gsd_tangency", FieldValue::Bool(v)) => self.tangency = v,
            ("f_join_angle", FieldValue::Angle(v)) => self.tangent = v,
            ("f_extract_complement", FieldValue::Bool(v)) => self.complement = v,
            ("f_boundary_other_part", FieldValue::Bool(v)) => self.other_part = v,
            ("f_gsd_merge", FieldValue::Length(v)) => self.merge = v,
            ("f_gsd_simplify", FieldValue::Bool(v)) => self.simplify = v,
            ("f_gsd_simplify_curved", FieldValue::Bool(v)) => self.simplify_curved = v,
            ("f_gsd_list_mode", FieldValue::Choice { selected, .. }) => {
                self.list_mode = match selected {
                    1 => ListMode::Add,
                    2 => ListMode::Remove,
                    _ => ListMode::Standard,
                }
            }
            ("f_gsd_disassemble_mode", FieldValue::Choice { selected, .. }) => {
                self.cells = selected == 0
            }
            ("f_tr_mode", FieldValue::Choice { selected, .. }) => {
                let mode = TranslationMode::ALL
                    .get(selected)
                    .copied()
                    .unwrap_or_default();
                if mode != self.tr_mode {
                    self.tr_mode = mode;
                    self.clear_motion_boxes();
                }
            }
            ("f_rot_mode", FieldValue::Choice { selected, .. }) => {
                let mode = RotationMode::ALL.get(selected).copied().unwrap_or_default();
                if mode != self.rot_mode {
                    // The axis carries over between the two axis modes;
                    // points and elements are other boxes.
                    let axis = (mode != RotationMode::ThreePoints
                        && self.rot_mode != RotationMode::ThreePoints)
                        .then(|| self.boxes[1].clone());
                    self.rot_mode = mode;
                    self.clear_motion_boxes();
                    if let Some(axis) = axis {
                        self.boxes[1] = axis;
                    }
                }
            }
            ("f_gsd_repeat", FieldValue::Bool(v)) => self.repeat = v,
            ("f_gsd_instances", FieldValue::Integer { value, .. }) => {
                self.instances = value.clamp(1, MAX_INSTANCES as i64) as u32
            }
            ("f_tr_distance", FieldValue::Length(v)) => self.distance = v,
            ("f_tr_x", FieldValue::Length(v)) => self.vector.x = v,
            ("f_tr_y", FieldValue::Length(v)) => self.vector.y = v,
            ("f_tr_z", FieldValue::Length(v)) => self.vector.z = v,
            ("f_rot_angle", FieldValue::Angle(v)) => self.angle = v,
            ("f_scale_ratio", FieldValue::Number(v)) => self.ratio = v,
            ("f_gsd_hide_initial", FieldValue::Bool(v)) => self.hide_initial = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let defs = self.defs();
        let Some(def) = defs.get(self.active).copied() else {
            return Flow::Continue;
        };
        let Some(r) = crate::transformation::reference_of(item) else {
            return Flow::Continue;
        };
        // The feature being redefined and what comes after it cannot be
        // inputs.
        if let Some(me) = self.editing {
            if r.features()
                .iter()
                .any(|&f| f == me || cx.doc.is_downstream(f, me))
            {
                return Flow::Continue;
            }
        }
        // A transformation's element list keeps taking whole surfaces and
        // curves; any other pick (a face or an edge, a plane) goes on to the
        // next box when that box takes it. A sketch, a reference line or point
        // is an element too, but after the first element it goes to the
        // next box when that box takes it (a direction, an axis, a centre).
        let k = self.active;
        let curve_or_point = matches!(r, Reference::Plane(id)
            if wf::element_body(&cx.doc, &cx.build, &final_body(&cx.build), id).is_some());
        if matches!(def.need, Need::Shapes)
            && matches!(
                self.tool,
                Tool::Translate | Tool::Rotate | Tool::Symmetry | Tool::Scaling
            )
            && !self.boxes[k].is_empty()
            && k + 1 < defs.len()
            && (curve_or_point || !Self::is_shape(cx, &r))
        {
            let before = self.boxes[k + 1].clone();
            self.active = k + 1;
            let flow = self.pick(cx, item);
            if self.boxes[k + 1] != before || !curve_or_point {
                if self.boxes[k + 1] == before {
                    self.active = k;
                }
                return flow;
            }
            self.active = k;
        }
        let r = match def.need {
            Need::Shape | Need::Shapes => Self::whole(cx, r),
            Need::Support => Self::support(cx, r),
            _ => r,
        };
        let ok = match def.need {
            Need::Direction => cx.accepts(SelFilter::Direction, item),
            Need::Axis => cx.accepts(SelFilter::Axis, item),
            Need::SymmetryElement => cx.accepts(SelFilter::SymmetryElement, item),
            Need::ScalingReference => cx.accepts(SelFilter::ScalingReference, item),
            Need::RefPoint => cx.accepts(SelFilter::RefPoint, item),
            Need::RotationElement => cx.accepts(SelFilter::RotationElement, item),
            Need::Subs => matches!(r, Reference::Sub(_)),
            need => Self::suits(cx, self.tool, need, &r),
        };
        if !ok {
            return Flow::Continue;
        }
        let k = self.active;
        match def.need {
            Need::Points | Need::Elements | Need::Many | Need::Subs | Need::Shapes => {
                // A second click on a held element takes it out; Join's
                // Add Mode only adds, its Remove Mode only takes out.
                let mode = if self.tool == Tool::Join {
                    self.list_mode
                } else {
                    ListMode::Standard
                };
                match (self.boxes[k].iter().position(|x| *x == r), mode) {
                    (Some(i), ListMode::Standard | ListMode::Remove) => {
                        if self.tool == Tool::Spline {
                            self.points_moved(i, -1);
                        }
                        self.boxes[k].remove(i);
                    }
                    (None, ListMode::Standard | ListMode::Add) => {
                        let shown = self.shape_at();
                        if self.tool != Tool::Spline || self.insert == 0 || self.boxes[k].is_empty()
                        {
                            self.boxes[k].push(r);
                        } else if self.insert == 1 {
                            // The next one goes after this one.
                            self.boxes[k].insert(shown + 1, r);
                            self.points_moved(shown + 1, 1);
                            self.shape_point = shown + 1;
                        } else {
                            self.boxes[k][shown] = r;
                        }
                        // The first element of a new Intersection's list
                        // goes on to the other list while it is empty.
                        if def.need == Need::Many && self.boxes[k].len() == 1 {
                            if let Some(next) =
                                (0..defs.len()).find(|&j| j != k && self.boxes[j].is_empty())
                            {
                                self.active = next;
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {
                self.boxes[k] = vec![r];
                // On to the next empty box; a Boundary needs no limits.
                let next = (0..defs.len()).find(|&j| self.boxes[j].is_empty());
                if let Some(next) = next.filter(|_| self.tool != Tool::Boundary || k > 0) {
                    self.active = next;
                }
            }
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().cloned()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.result(cx).ready()?;
        let kind = self.data().ok_or("err_gsd_missing")?;
        let editing = self.editing;
        let base = self.tool.base();
        // A new transformation of several elements makes one feature per
        // element, all with the same motion (from the element list).
        let mut split = split_elements(&kind, editing, &self.boxes);
        let others: Vec<FeatureKind> = match (&kind, editing) {
            _ if split.len() > 1 => split.split_off(1),
            (FeatureKind::Moved(x), None) => self.boxes[0]
                .iter()
                .skip(1)
                .map(|e| {
                    FeatureKind::Moved(Moved {
                        element: e.clone(),
                        ..x.clone()
                    })
                })
                .collect(),
            // A feature per piece of each element.
            (FeatureKind::Disassemble(x), None) => {
                let body = |f: FeatureId| cx.build.body(cx.build.home(f));
                let mut all = Vec::new();
                for element in &self.boxes[0] {
                    let (_, cells) = ops::pieces(&cx.doc, &cx.build, element, x.cells, &body)
                        .map_err(|e| e.key)?;
                    all.extend((0..cells.len() as u32).map(|index| {
                        FeatureKind::Disassemble(Disassemble {
                            element: element.clone(),
                            index,
                            ..x.clone()
                        })
                    }));
                }
                all.split_off(1.min(all.len()))
            }
            _ => Vec::new(),
        };
        let first = split.pop().unwrap_or_else(|| kind.clone());
        let hide: Vec<FeatureId> = if self.moves() && !self.hide_initial {
            Vec::new()
        } else {
            std::iter::once(&first)
                .chain(&others)
                .flat_map(ops::hidden_inputs)
                .collect()
        };
        // Repeat object after OK: the motion of each new transformation,
        // applied again to its result.
        let repeat = match (&first, editing) {
            (FeatureKind::Moved(m), None) if self.repeat => Some(m.motion.clone()),
            _ => None,
        };
        let first_id = feature::commit_with(cx, editing, base, |cx| {
            // A new Join, Invert or Disassemble hides its inputs; a
            // transformation only with Hide initial element.
            if editing.is_none() {
                for id in hide {
                    if let Some(f) = cx.doc.feature_mut(id) {
                        f.hidden = true;
                    }
                }
            }
            first
        });
        let mut chains = vec![first_id];
        for other in others {
            chains.push(cx.doc.add(base, other));
        }
        if let Some(motion) = repeat {
            for mut previous in chains {
                for _ in 0..self.instances {
                    previous = cx.doc.add(
                        base,
                        FeatureKind::Moved(Moved {
                            element: Reference::Plane(previous),
                            motion: motion.clone(),
                        }),
                    );
                }
            }
        }
        Ok(Flow::Finish)
    }
}
