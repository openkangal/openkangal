// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Develop Definition dialog's boxes and rows (docs/design/develop.md).

use super::form::{choice, one, place, row, toggle_one, BoxDef, Form, Want};
use super::readings;
use crate::command::{Field, FieldValue, Overlay};
use crate::develop::{DevelopWay, GsdDevelop, LeastStretch};
use crate::doc::{FeatureKind, Reference};
use kangal_kernel::develop::stretch::{FlatSkin, Stretched};

const CURVE: &str = "f_develop_curve";
const SURFACE: &str = "f_develop_surface";
const PLANE: &str = "f_develop_plane";
const POINT: &str = "f_develop_point";
const DIRECTION: &str = "f_develop_direction";
const KEEP: &str = "f_develop_keep";
const STRETCH: &str = "f_develop_stretch";

#[derive(Clone, Debug, Default)]
pub(super) struct DevelopForm {
    pub data: GsdDevelop,
    /// What laying the surface shown flat changes, and where.
    pub reading: Option<(Stretched, Overlay)>,
}

impl DevelopForm {
    pub(super) fn told(&mut self, skin: &FlatSkin) {
        self.reading = Some((skin.stretched, readings::stretch_picture(skin)));
    }

    fn slot(&mut self, key: &str) -> Option<&mut Option<Reference>> {
        let x = &mut self.data;
        match key {
            CURVE => Some(&mut x.curve),
            SURFACE => Some(&mut x.surface),
            PLANE => Some(&mut x.plane),
            POINT => Some(&mut x.point),
            DIRECTION => Some(&mut x.direction),
            KEEP => x.stretch.as_mut().map(|s| &mut s.keep),
            _ => None,
        }
    }
}

impl Form for DevelopForm {
    fn boxes(&self) -> Vec<BoxDef> {
        let keep = self.data.stretch.is_some().then_some(KEEP);
        ([CURVE, SURFACE].into_iter().chain(keep))
            .chain([PLANE, POINT, DIRECTION])
            .map(|key| (key, false))
            .collect()
    }

    fn want(&self, key: &str) -> Want {
        match key {
            CURVE | KEEP => Want::Curve,
            POINT => Want::Point,
            DIRECTION => Want::Direction,
            _ => Want::Surface,
        }
    }

    fn optional(&self, key: &str) -> bool {
        let x = &self.data;
        match key {
            SURFACE => false,
            // The outline of the surface is unrolled then.
            CURVE => x.stretch.is_some() && x.way != DevelopWay::Wrap,
            _ => true,
        }
    }

    fn prompt(&self, key: &str) -> &'static str {
        match key {
            CURVE => "prompt_develop_curve",
            SURFACE => "prompt_develop_surface",
            PLANE => "prompt_develop_plane",
            POINT => "prompt_develop_point",
            KEEP => "prompt_develop_keep",
            _ => "prompt_develop_direction",
        }
    }

    fn holds(&self, key: &str) -> Vec<Reference> {
        self.clone().slot(key).map_or_else(Vec::new, |r| one(r))
    }

    fn clear(&mut self, key: &str) {
        if let Some(r) = self.slot(key) {
            *r = None;
        }
    }

    fn put(&mut self, key: &str, r: Reference) {
        if let Some(slot) = self.slot(key) {
            toggle_one(slot, r);
        }
    }

    fn head(&self) -> Vec<Field> {
        vec![choice(
            "f_develop_way",
            DevelopWay::LABELS,
            place(&DevelopWay::ALL, &self.data.way),
        )]
    }

    fn rows(&self) -> Vec<Field> {
        let mut rows = vec![
            row("f_develop_mirrored", FieldValue::Bool(self.data.mirrored)),
            row(STRETCH, FieldValue::Bool(self.data.stretch.is_some())),
        ];
        if let Some((s, _)) = &self.reading {
            rows.extend(readings::stretched(s));
        }
        rows
    }

    fn set(&mut self, key: &str, value: FieldValue) -> bool {
        match (key, value) {
            ("f_develop_way", FieldValue::Choice { selected, .. }) => {
                if let Some(way) = DevelopWay::ALL.get(selected) {
                    self.data.way = *way;
                }
            }
            ("f_develop_mirrored", FieldValue::Bool(b)) => self.data.mirrored = b,
            (STRETCH, FieldValue::Bool(b)) => {
                self.data.stretch = b.then(LeastStretch::default);
                return true;
            }
            _ => {}
        }
        false
    }

    fn data(&self) -> FeatureKind {
        FeatureKind::Develop(self.data.clone())
    }

    fn overlay(&self) -> Overlay {
        (self.reading.as_ref()).map_or_else(Overlay::default, |r| r.1.clone())
    }
}
