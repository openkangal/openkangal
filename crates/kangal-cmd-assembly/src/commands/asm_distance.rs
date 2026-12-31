// SPDX-License-Identifier: AGPL-3.0-or-later
//! Distance and Band Analysis (`asm_distance`, Space Analysis, docs/design/
//! assembly-structure.md): the minimum distance between the parts of two
//! selections (or of one selection, or one against all the others), with the
//! closest points drawn and one row per pair; or the band analysis: the areas
//! of the first selection's parts that lie between a minimum and a maximum
//! distance from the other parts, shaded in the view with their area. Like
//! a Distance and Band Analysis, the result shows while the dialog is
//! open; nothing is kept in the product.

use super::absent_rows::{AbsentRows, ABSENT};
use crate::clash::{self, Gap};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::doc::FeatureId;
use crate::product::{component_of, is_root_item, root_item, view_id, ComponentId};
use glam::DVec3;
use std::sync::Arc;

/// The types (Minimum, Band analysis).
pub const TYPES: &[&str] = &["asm_dist_minimum", "asm_dist_band"];
/// Which pairs are measured.
pub const SCOPES: &[&str] = &[
    "asm_dist_inside_one",
    "asm_dist_against_all",
    "asm_dist_between_two",
];

/// The colour band zones are shaded in.
const BAND_COLOUR: [u8; 3] = [40, 170, 90];

/// One pair measured.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    a: ComponentId,
    b: ComponentId,
    gap: Gap,
}

pub struct DistanceAnalysis {
    band: bool,
    /// 0 inside one selection, 1 against all, 2 between two.
    scope: usize,
    one: Option<FeatureId>,
    two: Option<FeatureId>,
    active: usize,
    min: f64,
    max: f64,
    rows: Vec<Row>,
    chosen: Option<usize>,
    /// Band analysis: the triangles in the band and their area.
    zone: Vec<[DVec3; 3]>,
    area: f64,
    names: Vec<(ComponentId, String)>,
    /// What could not be measured.
    absent: AbsentRows,
    dirty: bool,
}

impl Default for DistanceAnalysis {
    fn default() -> Self {
        DistanceAnalysis {
            band: false,
            scope: 2,
            one: None,
            two: None,
            active: 0,
            min: 0.0,
            max: 5.0,
            rows: Vec::new(),
            chosen: None,
            zone: Vec::new(),
            area: 0.0,
            names: Vec::new(),
            absent: AbsentRows::default(),
            dirty: true,
        }
    }
}

impl DistanceAnalysis {
    pub fn new() -> Self {
        Self::default()
    }

    fn needs_two(&self) -> bool {
        self.scope == 2
    }

    fn ready(&self) -> bool {
        self.one.is_some() && (!self.needs_two() || self.two.is_some())
    }

    /// The pairs measured, from the parts of the selections.
    fn compute(&mut self, cx: &Cx) {
        self.dirty = false;
        self.rows.clear();
        self.zone.clear();
        self.area = 0.0;
        self.chosen = None;
        self.absent = AbsentRows::default();
        let Some(p) = cx.doc.product() else {
            return;
        };
        if !self.ready() {
            return;
        }
        let chosen: Vec<FeatureId> = match self.scope {
            0 => self.one.into_iter().collect(),
            1 => Vec::new(),
            _ => self.one.into_iter().chain(self.two).collect(),
        };
        self.absent = AbsentRows::of(cx, &chosen);
        let shapes = &cx.build.shapes;
        let parts = |item: Option<FeatureId>| match item {
            Some(f) if is_root_item(f) => clash::parts_below(p, shapes, root_item().0),
            Some(f) => clash::parts_below(p, shapes, component_of(f)),
            None => Vec::new(),
        };
        let all = parts(Some(root_item()));
        let scope = match self.scope {
            0 => clash::Scope::InsideOne,
            1 => clash::Scope::AgainstAll,
            _ => clash::Scope::BetweenTwo,
        };
        let pairs = clash::pairs(&all, scope, &parts(self.one), &parts(self.two));
        self.names = all
            .iter()
            .map(|&c| {
                let top = p
                    .component(component_of(FeatureId(c)))
                    .map_or_else(String::new, |k| k.instance.clone());
                let name = match cx.build.part_names.iter().find(|n| n.0 == c) {
                    Some((_, leaf)) => format!("{top}/{leaf}"),
                    None => top,
                };
                (c, name)
            })
            .collect();
        if self.band {
            let (lo, hi) = (self.min.min(self.max), self.min.max(self.max));
            for &(a, b) in &pairs {
                let (tris, area) = clash::band(shapes, a, b, lo, hi);
                self.zone.extend(tris);
                self.area += area;
            }
            return;
        }
        for (a, b) in pairs {
            if let Some(gap) = clash::min_distance(shapes, a, b) {
                self.rows.push(Row { a, b, gap });
            }
        }
        // The nearest first: the first row is the minimum.
        self.rows
            .sort_by(|x, y| x.gap.distance.total_cmp(&y.gap.distance));
        if !self.rows.is_empty() {
            self.chosen = Some(0);
        }
    }

    fn name(&self, c: ComponentId) -> &str {
        self.names
            .iter()
            .find(|n| n.0 == c)
            .map_or("?", |n| n.1.as_str())
    }

    fn row(&self) -> Option<&Row> {
        self.rows.get(self.chosen?)
    }

    /// The minimum over every pair measured.
    pub fn minimum(&self) -> Option<f64> {
        self.rows.first().map(|r| r.gap.distance)
    }

    /// The area in the band (band analysis).
    pub fn band_area(&self) -> f64 {
        self.area
    }
}

impl Command for DistanceAnalysis {
    fn id(&self) -> &'static str {
        "asm_distance"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_distance"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        if let Some(SelItem::Feature(f)) = cx.selection.first() {
            self.one = Some(*f);
            self.active = 1;
        }
        if let Some(SelItem::Feature(f)) = cx.selection.get(1) {
            self.two = Some(*f);
        }
        self.compute(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if self.dirty {
            self.compute(cx);
        }
    }

    fn fields(&self) -> Vec<Field> {
        let slot = |key, f: Option<FeatureId>, active| Field {
            key,
            value: FieldValue::Slot {
                filled: f.map(Pick::Feature),
                active,
            },
        };
        let mut out = vec![
            Field {
                key: "f_dist_type",
                value: FieldValue::Choice {
                    options: TYPES,
                    selected: usize::from(self.band),
                },
            },
            Field {
                key: "f_dist_scope",
                value: FieldValue::Choice {
                    options: SCOPES,
                    selected: self.scope,
                },
            },
            slot("f_dist_one", self.one, self.active == 0),
        ];
        if self.needs_two() {
            out.push(slot("f_dist_two", self.two, self.active == 1));
        }
        if self.band {
            out.push(Field {
                key: "f_dist_min",
                value: FieldValue::Length(self.min),
            });
            out.push(Field {
                key: "f_dist_max",
                value: FieldValue::Length(self.max),
            });
        }
        if !self.ready() {
            out.push(Field {
                key: "f_dist_result",
                value: FieldValue::Info("asm_dist_none"),
            });
            return out;
        }
        if self.band {
            out.push(Field {
                key: "f_dist_area",
                value: FieldValue::Reading {
                    value: self.area,
                    unit: Unit::Area,
                    approx: true,
                },
            });
            out.extend(self.absent.field());
            return out;
        }
        if let Some(r) = self.row() {
            if r.gap.overlap {
                out.push(Field {
                    key: "f_dist_result",
                    value: FieldValue::Info("asm_dist_overlap"),
                });
            }
            out.push(Field {
                key: "f_dist_value",
                value: FieldValue::Reading {
                    value: r.gap.distance,
                    unit: Unit::Length,
                    approx: r.gap.accuracy.is_some(),
                },
            });
            if let Some(off) = r.gap.accuracy {
                out.push(Field {
                    key: "f_dist_accuracy",
                    value: FieldValue::Reading {
                        value: off,
                        unit: Unit::Length,
                        approx: true,
                    },
                });
            }
            if let Some((a, b)) = r.gap.points {
                out.push(Field {
                    key: "f_dist_point_a",
                    value: FieldValue::ReadingPoint {
                        v: a.to_array(),
                        approx: false,
                    },
                });
                out.push(Field {
                    key: "f_dist_point_b",
                    value: FieldValue::ReadingPoint {
                        v: b.to_array(),
                        approx: false,
                    },
                });
            }
        }
        out.push(Field {
            key: "f_dist_list",
            value: FieldValue::List {
                rows: self.rows.len(),
                selected: self.chosen,
            },
        });
        out.extend(self.absent.field());
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_dist_type", FieldValue::Choice { selected, .. }) => {
                self.band = selected == 1;
                self.dirty = true;
            }
            ("f_dist_scope", FieldValue::Choice { selected, .. }) if selected < SCOPES.len() => {
                self.scope = selected;
                self.active = 0;
                self.dirty = true;
            }
            ("f_dist_one", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.one = None;
                    self.dirty = true;
                }
                if active {
                    self.active = 0;
                }
            }
            ("f_dist_two", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.two = None;
                    self.dirty = true;
                }
                if active {
                    self.active = 1;
                }
            }
            ("f_dist_min", FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => {
                self.min = v;
                self.dirty = true;
            }
            ("f_dist_max", FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => {
                self.max = v;
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Feature(f) = item else {
            return Flow::Continue;
        };
        let ok = is_root_item(*f)
            || cx
                .doc
                .product()
                .is_some_and(|p| crate::product::component_at(p, *f).is_some());
        if !ok {
            return Flow::Continue;
        }
        if self.active == 1 && self.needs_two() {
            self.two = Some(*f);
        } else {
            self.one = Some(*f);
            if self.needs_two() && self.two.is_none() {
                self.active = 1;
            }
        }
        self.dirty = true;
        Flow::Continue
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == ABSENT {
            return self.absent.rows();
        }
        if key != "f_dist_list" {
            return Vec::new();
        }
        self.rows
            .iter()
            .map(|r| ListRow {
                key: "",
                items: vec![
                    Pick::Feature(view_id(r.a, 0)),
                    Pick::Feature(view_id(r.b, 0)),
                ],
                text: Some(format!(
                    "{} - {}: {}{} mm",
                    self.name(r.a),
                    self.name(r.b),
                    crate::command::number_text(r.gap.distance, crate::command::READING_DECIMALS),
                    clash::accuracy_text(r.gap.accuracy)
                )),
            })
            .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key != "f_dist_list" {
            return;
        }
        self.chosen = row.filter(|&i| i < self.rows.len());
        if let Some(r) = self.row() {
            cx.selection = vec![
                SelItem::Feature(view_id(r.a, 0)),
                SelItem::Feature(view_id(r.b, 0)),
            ];
        }
    }

    fn overlay(&self) -> Overlay {
        let mut o = Overlay::default();
        let gap = self.row().map(|r| &r.gap);
        if let Some((gap, (a, b))) = gap.and_then(|g| Some((g, g.points?))) {
            o.points.push(a);
            o.points.push(b);
            if a.distance(b) > 1e-9 {
                o.lines.push([a, b]);
                o.labels.push((
                    (a + b) / 2.0,
                    format!(
                        "{}{} mm",
                        crate::command::number_text(
                            a.distance(b),
                            crate::command::READING_DECIMALS
                        ),
                        clash::accuracy_text(gap.accuracy)
                    ),
                ));
            }
        }
        o.shaded = Arc::new(self.zone.iter().map(|t| (*t, [BAND_COLOUR; 3])).collect());
        o
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
