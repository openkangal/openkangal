// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the parts of a Helix and of the ways of a Spline
//! (docs/design/surface-options.md §24).

use super::tool::{BoxDef, Need};
use super::WireCommand;
use crate::command::{Field, FieldValue, Unit};
use crate::spline_ways::{SplineEnd, SplineWay, DEGREE, PARAMETER};
use crate::spring::{self, HelixPart};

/// The most parts of a Helix.
const PARTS: i64 = 40;

/// What a Spline is beside its points, as the dialog holds it.
#[derive(Clone, Debug)]
pub(super) struct Ways {
    pub way: SplineWay,
    pub degree: u32,
    pub parameter: f64,
    /// What the boxes of the start and of the end hold.
    pub ends: [SplineEnd; 2],
}

impl Default for Ways {
    fn default() -> Ways {
        Ways {
            way: SplineWay::Through,
            degree: DEGREE,
            parameter: PARAMETER,
            ends: [SplineEnd::Direction; 2],
        }
    }
}

const END_BOXES: [[&str; 2]; 2] = [
    ["f_gsd_start_tangent", "f_spline_start_curve"],
    ["f_gsd_end_tangent", "f_spline_end_curve"],
];
const END_ROWS: [&str; 2] = ["f_spline_start_as", "f_spline_end_as"];

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn choice(key: &'static str, options: &'static [&'static str], selected: usize) -> Field {
    row(key, FieldValue::Choice { options, selected })
}

fn place<T: PartialEq>(all: &[T], x: &T) -> usize {
    all.iter().position(|y| y == x).unwrap_or(0)
}

impl WireCommand {
    /// Which box holds the support of a spline.
    pub(super) fn support_box(&self) -> usize {
        if self.ways.way == SplineWay::Shortest {
            1
        } else {
            3
        }
    }

    /// The boxes of a spline.
    pub(super) fn spline_boxes(&self) -> Vec<BoxDef> {
        let b = |key, need| BoxDef { key, need };
        let end = |k: usize| match self.ways.ends[k] {
            SplineEnd::Direction => b(END_BOXES[k][0], Need::Direction),
            _ => b(END_BOXES[k][1], Need::Curve),
        };
        let mut v = vec![b("f_gsd_points", Need::Points)];
        match self.ways.way {
            SplineWay::Through | SplineWay::Control => {
                v.extend([end(0), end(1), b("f_spline_support", Need::Support)]);
            }
            SplineWay::Shortest => v.push(b("f_spline_face", Need::Face)),
            SplineWay::Conic => {}
        }
        if self.ways.way == SplineWay::Through && self.inner_points() > 0 {
            v.push(b("f_gsd_point_tangent", Need::Direction));
        }
        v
    }

    /// The rows before those of a curve through the points.
    pub(super) fn way_rows(&self) -> Vec<Field> {
        let x = &self.ways;
        let way = place(&SplineWay::ALL, &x.way);
        let mut rows = vec![choice("f_spline_way", SplineWay::LABELS, way)];
        if x.way == SplineWay::Control {
            rows.push(row(
                "f_spline_degree",
                FieldValue::Integer {
                    value: i64::from(x.degree),
                    min: 1,
                    max: 7,
                },
            ));
        }
        if self.conic_of_three() {
            rows.push(row("f_spline_parameter", FieldValue::Number(x.parameter)));
        }
        if matches!(x.way, SplineWay::Through | SplineWay::Control) && !self.closed {
            for (key, end) in END_ROWS.into_iter().zip(&x.ends) {
                rows.push(choice(key, SplineEnd::LABELS, place(&SplineEnd::ALL, end)));
            }
        }
        rows
    }

    pub(super) fn conic_of_three(&self) -> bool {
        self.ways.way == SplineWay::Conic && self.boxes[0].len() == 3
    }

    /// Takes a value of [`way_rows`](Self::way_rows).
    pub(super) fn set_way_row(&mut self, key: &str, value: &FieldValue) {
        match (key, value) {
            ("f_spline_way", FieldValue::Choice { selected, .. }) => {
                let way = SplineWay::ALL.get(*selected).copied().unwrap_or_default();
                self.set_way(way);
            }
            ("f_spline_degree", FieldValue::Integer { value, .. }) => {
                self.ways.degree = (*value).clamp(1, 7) as u32;
            }
            ("f_spline_parameter", FieldValue::Number(v)) => self.ways.parameter = *v,
            (_, FieldValue::Choice { selected, .. }) => {
                let Some(k) = END_ROWS.iter().position(|r| *r == key) else {
                    return;
                };
                let end = SplineEnd::ALL.get(*selected).copied().unwrap_or_default();
                // A direction is no neighbour, and the other way round.
                if (end == SplineEnd::Direction) != (self.ways.ends[k] == SplineEnd::Direction) {
                    self.boxes[k + 1].clear();
                    self.picks[k + 1].clear();
                    self.active = k + 1;
                }
                self.ways.ends[k] = end;
            }
            _ => {}
        }
    }

    fn set_way(&mut self, way: SplineWay) {
        if way == self.ways.way {
            return;
        }
        // The tangent shown belongs to its point, not to the box.
        self.tangents = self.all_tangents();
        self.boxes[4].clear();
        let support = std::mem::take(&mut self.boxes[self.support_box()]);
        if SplineWay::Shortest == way || SplineWay::Shortest == self.ways.way {
            for held in &mut self.boxes[1..] {
                held.clear();
            }
        }
        self.ways.way = way;
        let k = self.support_box();
        self.boxes[k] = support;
        if way != SplineWay::Through {
            self.closed = false;
        }
        self.active = 0;
        let shown = self.tangent_point;
        self.tangent_point = usize::MAX;
        self.show_tangent(shown);
    }

    fn part(&self) -> usize {
        self.coil.min(self.helix.coils.len().saturating_sub(1))
    }

    /// The rows of a Helix of several parts.
    pub(super) fn coil_rows(&self) -> Vec<Field> {
        let k = self.part();
        let (_, rise) = spring::whole(&self.helix);
        let whole = |value: usize, max: i64| FieldValue::Integer {
            value: value as i64,
            min: 1,
            max,
        };
        let count = self.helix.coils.len();
        let mut rows = vec![
            row("f_helix_wire", FieldValue::Length(self.wire)),
            row("f_helix_parts", whole(count, PARTS)),
            row("f_helix_part", whole(k + 1, count as i64)),
        ];
        if let Some(p) = self.helix.coils.get(k) {
            rows.push(row("f_helix_turns", FieldValue::Number(p.turns)));
            rows.push(row("f_helix_part_pitch", FieldValue::Length(p.pitch)));
            rows.push(row(
                "f_helix_part_end_pitch",
                FieldValue::Length(p.pitch_end),
            ));
        }
        rows.push(row(
            "f_helix_rise",
            FieldValue::Reading {
                value: rise,
                unit: Unit::Length,
                approx: false,
            },
        ));
        rows
    }

    /// A Helix that has just become one of several parts starts as a pressure
    /// spring.
    pub(super) fn first_coils(&mut self) {
        if self.helix.coils.is_empty() {
            let pitch = self.helix.pitch.max(3.0 * self.wire);
            self.helix.coils = spring::pressure_spring(self.wire, pitch);
        }
    }

    /// Takes a value of [`coil_rows`](Self::coil_rows).
    pub(super) fn set_coil_row(&mut self, key: &str, value: &FieldValue) {
        let k = self.part();
        match (key, value) {
            ("f_helix_wire", FieldValue::Length(v)) if *v > 0.0 => {
                // The turns at rest go with the wire.
                let (old, new) = (spring::AT_REST * self.wire, spring::AT_REST * v);
                for p in &mut self.helix.coils {
                    for pitch in [&mut p.pitch, &mut p.pitch_end] {
                        if (*pitch - old).abs() <= 1e-9 * old {
                            *pitch = new;
                        }
                    }
                }
                self.wire = *v;
            }
            ("f_helix_parts", FieldValue::Integer { value, .. }) => {
                let count = (*value).clamp(1, PARTS) as usize;
                let last = self.helix.coils.last().copied();
                let next = last.map(|p| HelixPart {
                    turns: 1.0,
                    pitch: p.pitch_end,
                    pitch_end: p.pitch_end,
                });
                if let Some(next) = next {
                    self.helix.coils.resize(count, next);
                }
            }
            ("f_helix_part", FieldValue::Integer { value, .. }) => {
                self.coil = (*value - 1).max(0) as usize;
            }
            (key, FieldValue::Number(v) | FieldValue::Length(v)) => {
                if let Some(p) = self.helix.coils.get_mut(k) {
                    match key {
                        "f_helix_turns" => p.turns = *v,
                        "f_helix_part_pitch" => p.pitch = *v,
                        "f_helix_part_end_pitch" => p.pitch_end = *v,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}
