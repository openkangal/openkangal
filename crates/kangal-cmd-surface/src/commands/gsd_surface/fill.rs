// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Fill Surface Definition dialog's boxes and rows
//! (docs/design/gsd-depth.md §2).

use super::form::{choice, chosen, one, place, row, toggle, toggle_one, which, BoxDef, Form, Want};
use crate::command::{Field, FieldValue, Unit};
use crate::doc::{FeatureKind, Reference};
use crate::gsd_surface::{EvenFill, FillContinuity, FillNet, FillSide, GsdFill};
use kangal_kernel::gsd_surface::SideReading;

const BOUNDARY: &str = "f_gsd_fill_boundary";
const SUPPORTS: &str = "f_gsd_fill_supports";
const PASSING: &str = "f_gsd_fill_passing";
const SIDE_SUPPORT: &str = "f_gsd_fill_side_support";
const FREE: &str = "f_gsd_fill_free";
const HOLES: &str = "f_gsd_fill_holes";
const COUNT: [&str; 2] = ["f_gsd_fill_count_u", "f_gsd_fill_count_v"];
const DEGREE: [&str; 2] = ["f_gsd_fill_degree_u", "f_gsd_fill_degree_v"];

/// The dialog's values.
#[derive(Clone, Debug, Default)]
pub(super) struct FillForm {
    pub data: GsdFill,
    /// The boundary curve whose own support and continuity are shown.
    pub side: usize,
    /// How the fill shown meets its supports.
    pub reading: Option<SideReading>,
}

impl FillForm {
    /// What the boundary curve shown has of its own.
    fn own(&self) -> Option<&FillSide> {
        let curve = self.data.boundary.get(self.side)?;
        self.data.sides.iter().find(|s| s.curve == *curve)
    }

    fn even_list(&mut self, key: &str) -> Option<&mut Vec<Reference>> {
        let even = self.data.even.as_mut()?;
        Some(if key == FREE {
            &mut even.free
        } else {
            &mut even.holes
        })
    }

    /// The same to change; an entry that says nothing goes away again.
    fn change(&mut self, f: impl FnOnce(&mut FillSide)) {
        let Some(curve) = self.data.boundary.get(self.side) else {
            return;
        };
        let sides = &mut self.data.sides;
        let at = sides.iter().position(|s| s.curve == *curve);
        let at = at.unwrap_or_else(|| {
            sides.push(FillSide {
                curve: curve.clone(),
                support: None,
                continuity: None,
                tension: None,
            });
            sides.len() - 1
        });
        f(&mut sides[at]);
        sides.retain(|s| s.support.is_some() || s.continuity.is_some() || s.tension.is_some());
    }
}

impl Form for FillForm {
    fn boxes(&self) -> Vec<BoxDef> {
        if self.data.light.is_some() {
            return vec![(BOUNDARY, true)];
        }
        if self.data.joint {
            return vec![(BOUNDARY, true), (SUPPORTS, true)];
        }
        let mut out = vec![(BOUNDARY, true), (SUPPORTS, true), (PASSING, true)];
        if self.data.even.is_some() {
            out.extend([(FREE, true), (HOLES, true)]);
        }
        if !self.data.boundary.is_empty() {
            out.push((SIDE_SUPPORT, false));
        }
        out
    }

    fn want(&self, key: &str) -> Want {
        match key {
            SUPPORTS | SIDE_SUPPORT => Want::Surface,
            PASSING => Want::PointOrCurve,
            BOUNDARY if self.data.light.is_some() => Want::PointOrCurve,
            _ => Want::Curve,
        }
    }

    fn optional(&self, key: &str) -> bool {
        key != BOUNDARY && !(self.data.joint && key == SUPPORTS)
    }

    fn prompt(&self, key: &str) -> &'static str {
        match key {
            SUPPORTS if self.data.joint => "prompt_gsd_fill_ducts",
            BOUNDARY if self.data.joint => "prompt_gsd_fill_rims",
            SUPPORTS => "prompt_gsd_fill_supports",
            SIDE_SUPPORT => "prompt_gsd_fill_side_support",
            PASSING => "prompt_gsd_fill_passing",
            FREE => "prompt_gsd_fill_free",
            HOLES => "prompt_gsd_fill_holes",
            _ if self.data.light.is_some() => "prompt_gsd_fill_light",
            _ => "prompt_gsd_fill_boundary",
        }
    }

    fn holds(&self, key: &str) -> Vec<Reference> {
        match key {
            BOUNDARY => self.data.boundary.clone(),
            SUPPORTS => self.data.supports.clone(),
            PASSING => self.data.points().cloned().collect(),
            FREE => (self.data.even.as_ref()).map_or_else(Vec::new, |e| e.free.clone()),
            HOLES => (self.data.even.as_ref()).map_or_else(Vec::new, |e| e.holes.clone()),
            SIDE_SUPPORT => self.own().map_or_else(Vec::new, |s| one(&s.support)),
            _ => Vec::new(),
        }
    }

    fn clear(&mut self, key: &str) {
        match key {
            BOUNDARY => {
                self.data.boundary.clear();
                self.data.sides.clear();
                self.side = 0;
            }
            SUPPORTS => self.data.supports.clear(),
            PASSING => self.data.set_points(Vec::new()),
            FREE | HOLES => {
                if let Some(list) = self.even_list(key) {
                    list.clear();
                }
            }
            SIDE_SUPPORT => self.change(|s| s.support = None),
            _ => {}
        }
    }

    fn put(&mut self, key: &str, r: Reference) {
        match key {
            BOUNDARY => {
                toggle(&mut self.data.boundary, r);
                let left = &self.data.boundary;
                self.data.sides.retain(|s| left.contains(&s.curve));
                self.side = left.len().saturating_sub(1);
            }
            SUPPORTS => toggle(&mut self.data.supports, r),
            PASSING => {
                let mut points: Vec<Reference> = self.data.points().cloned().collect();
                toggle(&mut points, r);
                self.data.set_points(points);
            }
            FREE | HOLES => {
                if let Some(list) = self.even_list(key) {
                    toggle(list, r);
                }
            }
            SIDE_SUPPORT => self.change(|s| toggle_one(&mut s.support, r)),
            _ => {}
        }
    }

    fn rows(&self) -> Vec<Field> {
        let x = &self.data;
        let light = row("f_gsd_fill_light", FieldValue::Bool(x.light.is_some()));
        if let Some(net) = x.light {
            let whole = |key, value: u32, min, max| {
                let value = i64::from(value);
                row(key, FieldValue::Integer { value, min, max })
            };
            let mut rows = vec![light];
            for d in 0..2 {
                rows.push(whole(COUNT[d], net.count[d], 2, 60));
                rows.push(whole(DEGREE[d], net.degree[d], 1, 9));
            }
            if let Some(r) = self.reading {
                let reading = FieldValue::Reading {
                    value: r.distance,
                    unit: Unit::Length,
                    approx: true,
                };
                rows.push(row("f_gsd_fill_gap", reading));
            }
            return rows;
        }
        let joint = row("f_gsd_fill_joint", FieldValue::Bool(x.joint));
        if x.joint {
            let curved = x.continuity == FillContinuity::Curvature;
            let mut rows = vec![
                joint,
                row("f_gsd_fill_joint_curved", FieldValue::Bool(curved)),
                row("f_gsd_fill_tension", FieldValue::Number(x.tension)),
            ];
            rows.extend(self.reading.map(|r| {
                let value = FieldValue::Reading {
                    value: r.angle,
                    unit: Unit::Angle,
                    approx: true,
                };
                row("f_gsd_fill_angle", value)
            }));
            return rows;
        }
        let mut rows = vec![choice(
            "f_gsd_fill_continuity",
            FillContinuity::LABELS,
            place(&FillContinuity::ALL, &x.continuity),
        )];
        let even = x.even.is_some();
        let held = !x.supports.is_empty() || x.sides.iter().any(|s| s.support.is_some());
        if held && !even {
            rows.push(row("f_gsd_fill_tension", FieldValue::Number(x.tension)));
        }
        if !x.boundary.is_empty() {
            rows.push(which("f_gsd_fill_side", self.side, x.boundary.len()));
            rows.push(choice(
                "f_gsd_fill_side_continuity",
                FillContinuity::SIDE_LABELS,
                self.own()
                    .and_then(|s| s.continuity)
                    .map_or(0, |c| place(&FillContinuity::ALL, &c) + 1),
            ));
            if held && !even {
                let own = self.own().and_then(|s| s.tension);
                rows.push(row(
                    "f_gsd_fill_side_tension",
                    FieldValue::Number(own.unwrap_or(x.tension)),
                ));
            }
        }
        rows.push(row("f_gsd_fill_even", FieldValue::Bool(even)));
        if !even {
            rows.push(row("f_gsd_fill_one_face", FieldValue::Bool(x.one_face)));
            rows.push(light);
            rows.push(joint);
        }
        if let Some(r) = self.reading {
            for (key, value, unit) in [
                ("f_gsd_fill_gap", r.distance, Unit::Length),
                ("f_gsd_fill_angle", r.angle, Unit::Angle),
            ] {
                rows.push(row(
                    key,
                    FieldValue::Reading {
                        value,
                        unit,
                        approx: true,
                    },
                ));
            }
        }
        rows
    }

    fn set(&mut self, key: &str, value: FieldValue) -> bool {
        match (key, value) {
            ("f_gsd_fill_continuity", FieldValue::Choice { selected, .. }) => {
                if let Some(c) = FillContinuity::ALL.get(selected) {
                    self.data.continuity = *c;
                }
            }
            ("f_gsd_fill_side", FieldValue::Integer { value, .. }) => {
                self.side = chosen(value, self.data.boundary.len());
            }
            ("f_gsd_fill_side_continuity", FieldValue::Choice { selected, .. }) => {
                let own = selected
                    .checked_sub(1)
                    .and_then(|k| FillContinuity::ALL.get(k).copied());
                self.change(|s| s.continuity = own);
            }
            ("f_gsd_fill_tension", FieldValue::Number(v)) => self.data.tension = v,
            // The fill's own again: the curve follows it.
            ("f_gsd_fill_side_tension", FieldValue::Number(v)) => {
                let own = (v != self.data.tension).then_some(v);
                self.change(|s| s.tension = own);
            }
            ("f_gsd_fill_one_face", FieldValue::Bool(b)) => self.data.one_face = b,
            ("f_gsd_fill_even", FieldValue::Bool(b)) => {
                self.data.even = b.then(EvenFill::default);
                return true;
            }
            ("f_gsd_fill_joint", FieldValue::Bool(b)) => {
                self.data.joint = b;
                if b && self.data.continuity == FillContinuity::Point {
                    self.data.continuity = FillContinuity::Tangent;
                }
                return true;
            }
            ("f_gsd_fill_joint_curved", FieldValue::Bool(b)) => {
                self.data.continuity = if b {
                    FillContinuity::Curvature
                } else {
                    FillContinuity::Tangent
                };
            }
            ("f_gsd_fill_light", FieldValue::Bool(b)) => {
                self.data.light = b.then(FillNet::default);
                return true;
            }
            (_, FieldValue::Integer { value, .. }) => {
                let Some(net) = &mut self.data.light else {
                    return false;
                };
                let value = value.clamp(1, 60) as u32;
                if let Some(d) = COUNT.iter().position(|k| *k == key) {
                    net.count[d] = value.max(2);
                } else if let Some(d) = DEGREE.iter().position(|k| *k == key) {
                    net.degree[d] = value.min(9);
                }
            }
            _ => {}
        }
        false
    }

    fn data(&self) -> FeatureKind {
        FeatureKind::Fill(self.data.clone())
    }
}
