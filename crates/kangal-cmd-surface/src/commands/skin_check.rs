// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks of finished skins (docs/design/judge-skins.md): Distance
//! Analysis, Light Lines, Section Combs, Skin Checklist and Height Lines. The dialog holds a
//! [`SurfaceCheck`]; what it finds is read by [`super::skin_check_read`] and its
//! rows are in [`super::skin_check_rows`]. Kept in the tree and shown, a check
//! is drawn all the time ([`standing`]).

use super::skin_check_read::{read, Found, Setup};
use super::skin_check_rows::{read_rows, set, setting_rows};
use super::surface_analysis::AnalysisCommand;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::skin_check::{LightKind, SkinCheck};
use crate::surface_check::{CheckKind, SurfaceCheck};

/// Which row of picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Elements,
    Against,
    /// A direction: of the light, of the lamps, square to the cuts, or up.
    Way,
    Lamp,
    Eye,
}

impl Slot {
    fn key(self) -> &'static str {
        match self {
            Slot::Elements => "f_an_elements",
            Slot::Against => "f_sk_against",
            Slot::Way => "f_sk_way",
            Slot::Lamp => "f_sk_lamp",
            Slot::Eye => "f_sk_eye",
        }
    }
}

pub struct SkinCheckCommand {
    x: SurfaceCheck,
    active: Slot,
    picks: Vec<Vec<Pick>>,
    /// What `found` was read from.
    read: Option<(SurfaceCheck, Setup)>,
    found: Found,
    /// The fault shown, from 0.
    fault: usize,
    keep: bool,
    editing: Option<FeatureId>,
}

impl SkinCheckCommand {
    /// The dialog of a new check; `kind` is one of the five of finished skins.
    pub fn new(kind: CheckKind) -> SkinCheckCommand {
        let mut skin = SkinCheck::default();
        if kind == CheckKind::List {
            skin.rules = SkinCheck::preset_rules();
        }
        SkinCheckCommand {
            x: SurfaceCheck {
                kind,
                shown: true,
                skin,
                ..SurfaceCheck::default()
            },
            active: Slot::Elements,
            picks: Vec::new(),
            read: None,
            found: Found::default(),
            fault: 0,
            keep: false,
            editing: None,
        }
    }

    /// The dialog on the kept check `id`.
    pub fn edit(id: FeatureId, x: &SurfaceCheck) -> SkinCheckCommand {
        SkinCheckCommand {
            x: x.clone(),
            keep: true,
            editing: Some(id),
            ..SkinCheckCommand::new(x.kind)
        }
    }

    fn boxes(&self) -> &'static [Slot] {
        match (self.x.kind, self.x.skin.light) {
            (CheckKind::Distance, _) => &[Slot::Elements, Slot::Against],
            (CheckKind::Light, LightKind::Isophotes) => &[Slot::Elements, Slot::Way],
            (CheckKind::Light, LightKind::Highlight) => &[Slot::Elements, Slot::Way, Slot::Lamp],
            (CheckKind::Light, LightKind::Reflection) => {
                &[Slot::Elements, Slot::Way, Slot::Lamp, Slot::Eye]
            }
            (CheckKind::Cuts | CheckKind::Heights, _) => &[Slot::Elements, Slot::Way],
            _ => &[Slot::Elements],
        }
    }

    fn list(&mut self, b: Slot) -> Option<&mut Vec<FeatureId>> {
        match b {
            Slot::Elements => Some(&mut self.x.elements),
            Slot::Against => Some(&mut self.x.skin.against),
            _ => None,
        }
    }

    fn reference(&mut self, b: Slot) -> Option<&mut Option<Reference>> {
        match b {
            Slot::Way => Some(&mut self.x.direction),
            Slot::Lamp => Some(&mut self.x.skin.lamp),
            Slot::Eye => Some(&mut self.x.skin.eye),
            _ => None,
        }
    }

    fn picked(&self, cx: &Cx, b: Slot) -> Vec<Pick> {
        let all = |v: &[FeatureId]| v.iter().map(|&f| Pick::Feature(f)).collect();
        let one = |r: &Option<Reference>| {
            (r.iter())
                .map(|r| crate::transformation::pick_of(cx, r))
                .collect()
        };
        match b {
            Slot::Elements => all(&self.x.elements),
            Slot::Against => all(&self.x.skin.against),
            Slot::Way => one(&self.x.direction),
            Slot::Lamp => one(&self.x.skin.lamp),
            Slot::Eye => one(&self.x.skin.eye),
        }
    }
}

impl Command for SkinCheckCommand {
    fn id(&self) -> &'static str {
        match self.x.kind {
            CheckKind::Light => "gsd_light_lines",
            CheckKind::Cuts => "gsd_section_combs",
            CheckKind::List => "gsd_skin_checklist",
            CheckKind::Heights => "gsd_height_lines",
            _ => "gsd_distance_analysis",
        }
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Slot::Elements => "prompt_sk_elements",
            Slot::Against => "prompt_sk_against",
            Slot::Way => "prompt_sk_way",
            Slot::Lamp => "prompt_sk_lamp",
            Slot::Eye => "prompt_sk_eye",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        for (k, b) in self.boxes().iter().enumerate() {
            let filled = match self.picks.get(k).map(Vec::as_slice).unwrap_or(&[]) {
                [] => None,
                [one] => Some(*one),
                many => Some(Pick::Several(many.len())),
            };
            rows.push(Field {
                key: b.key(),
                value: FieldValue::Slot {
                    filled,
                    active: self.active == *b,
                },
            });
        }
        setting_rows(&self.x, &mut rows);
        read_rows(&self.x, &self.found, self.fault, &mut rows);
        let row = |key, on| Field {
            key,
            value: FieldValue::Bool(on),
        };
        if self.editing.is_none() {
            rows.push(row("f_an_keep", self.keep));
        }
        if self.keep {
            rows.push(row("f_an_shown", self.x.shown));
        }
        rows
    }

    fn sync(&mut self, cx: &mut Cx) {
        // Elements deleted meanwhile drop out.
        let there = |f: &FeatureId| cx.build.shape(*f).is_some();
        self.x.elements.retain(there);
        self.x.skin.against.retain(there);
        let picks = self.boxes().iter().map(|b| self.picked(cx, *b)).collect();
        self.picks = picks;
        let setup = match Setup::of(cx, &self.x) {
            Ok(setup) => setup,
            Err(key) => {
                self.read = None;
                self.found = Found::refused(key);
                return;
            }
        };
        let same = |r: &(SurfaceCheck, Setup)| r.0 == self.x && r.1.same(&setup);
        if !self.read.as_ref().is_some_and(same) {
            self.found = read(&self.x, &setup);
            self.read = Some((self.x.clone(), setup));
        }
        self.fault = self.fault.min(self.found.faults.len().saturating_sub(1));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (_, FieldValue::Slot { filled, active }) => {
                let Some(b) = self.boxes().iter().copied().find(|b| b.key() == key) else {
                    return;
                };
                if filled.is_none() {
                    if let Some(all) = self.list(b) {
                        all.clear();
                    }
                    if let Some(one) = self.reference(b) {
                        *one = None;
                    }
                }
                if active {
                    self.active = b;
                }
            }
            ("f_an_keep", FieldValue::Bool(on)) => self.keep = on,
            ("f_an_shown", FieldValue::Bool(on)) => self.x.shown = on,
            ("f_sk_fault", FieldValue::Integer { value, .. }) => {
                self.fault = value.max(1) as usize - 1;
            }
            (key, value) => set(&mut self.x, key, &value),
        }
        if !self.boxes().contains(&self.active) {
            self.active = Slot::Elements;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let at = self.active;
        if let Some(one) = self.reference(at) {
            if let Some(r) = crate::transformation::reference_of(item) {
                *one = if one.as_ref() == Some(&r) {
                    None
                } else {
                    Some(r)
                };
                self.active = Slot::Elements;
            }
            return Flow::Continue;
        }
        let feature = match item {
            SelItem::Feature(f) | SelItem::Sub { feature: f, .. } => *f,
            _ => return Flow::Continue,
        };
        let Some(owner) = cx.build.shape(feature).map(|s| s.feature) else {
            return Flow::Continue;
        };
        if let Some(all) = self.list(at) {
            match all.iter().position(|&f| f == owner) {
                Some(i) => {
                    all.remove(i);
                }
                None => all.push(owner),
            }
        }
        Flow::Continue
    }

    fn overlay(&self) -> Overlay {
        self.found.drawn(self.x.kind, Some(self.fault))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.keep {
            if self.x.elements.is_empty() {
                return Err("err_an_keep_empty");
            }
            if self.x.kind == CheckKind::Distance && self.x.skin.against.is_empty() {
                return Err("err_sk_against_empty");
            }
            let base = match self.x.kind {
                CheckKind::Light => "Light Lines",
                CheckKind::Cuts => "Section Combs",
                CheckKind::List => "Skin Checklist",
                CheckKind::Heights => "Height Lines",
                _ => "Distance Analysis",
            };
            let kind = FeatureKind::SurfaceCheck(self.x.clone());
            super::feature::commit(cx, self.editing, base, kind);
        }
        Ok(Flow::Finish)
    }
}

/// What the kept check `id` draws over the model as it is; `None` when
/// something it looks at has no shape any more.
pub(crate) fn standing(cx: &Cx, id: FeatureId) -> Option<Overlay> {
    let FeatureKind::SurfaceCheck(x) = &cx.doc.feature(id)?.kind else {
        return None;
    };
    if x.elements.is_empty() || x.lost(&cx.build) {
        return None;
    }
    match x.kind {
        CheckKind::Draft | CheckKind::Curvature | CheckKind::Connect => {
            Some(AnalysisCommand::edit(id, x).drawn_once(cx))
        }
        _ => {
            let found = read(x, &Setup::of(cx, x).ok()?);
            // A refusal is no picture.
            (found.refusal.is_none()).then(|| found.drawn(x.kind, None))
        }
    }
}
