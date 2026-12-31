// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Healing Definition dialog of Surface Design
//! (docs/design/gsd-depth.md §4).
//!
//! Three boxes: the elements to heal, the edges to keep sharp and the frozen
//! elements (only elements already in the first box). Under the values stands
//! the report of the healing as it is now: the gaps closed and the widest,
//! the edges made tangent, those that could not be, those left sharp. Gaps
//! left open and edges not tangent are marked in the view with their size.
//!
//! Above it stand the faults of the elements as they are (docs/design/join.md,
//! "Faults of a skin"): a list to walk through, the chosen one drawn in the
//! view, and the merging distance they ask for, taken by a button.

use super::feature::{self, Outcome};
use crate::body::Body;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::i18n::Lang;
use crate::operations::{self as ops, HealContinuity, Healing};
use crate::reference::final_body;
use crate::wireframe as wf;
use kangal_kernel::geom::Mesh;
use kangal_kernel::heal::faults::{FaultKind, Skin};
use kangal_kernel::heal::HealReport;
use kangal_kernel::tess::preview_mesh;

/// The note row.
const NOTE: &str = "f_gsd_state";

const ELEMENTS: usize = 0;
const SHARP: usize = 1;
const FROZEN: usize = 2;
const BOXES: [&str; 3] = [
    "f_gsd_heal_elements",
    "f_gsd_heal_sharp",
    "f_gsd_heal_frozen",
];

/// The list of the faults.
const FAULTS: &str = "f_gsd_heal_faults";
/// Takes the merging distance the skin asks for.
const TAKE: &str = "f_gsd_heal_take";
/// The colour of the fault looked at.
const MARK: [u8; 3] = [230, 40, 40];

/// The faults of the elements, and for which elements and distance they were
/// looked for.
struct Looked {
    elements: Vec<Reference>,
    distance: f64,
    skin: Skin,
    lines: Vec<ops::Drawn>,
}

/// Surface Design > Healing.
#[derive(Default)]
pub struct HealingCommand {
    editing: Option<FeatureId>,
    data: Healing,
    active: usize,
    picks: [Vec<Pick>; 3],
    report: Option<HealReport>,
    result: Option<Outcome<Mesh>>,
    looked: Option<Looked>,
    /// The fault looked at.
    chosen: Option<usize>,
}

impl HealingCommand {
    pub fn new() -> HealingCommand {
        HealingCommand::default()
    }

    /// The dialog redefining feature `id`.
    pub fn edit(id: FeatureId, x: &Healing) -> HealingCommand {
        HealingCommand {
            editing: Some(id),
            data: x.clone(),
            ..HealingCommand::default()
        }
    }

    fn list(&self, k: usize) -> &Vec<Reference> {
        match k {
            ELEMENTS => &self.data.elements,
            SHARP => &self.data.sharp,
            _ => &self.data.frozen,
        }
    }

    fn list_mut(&mut self, k: usize) -> &mut Vec<Reference> {
        match k {
            ELEMENTS => &mut self.data.elements,
            SHARP => &mut self.data.sharp,
            _ => &mut self.data.frozen,
        }
    }

    fn outcome(&self, cx: &Cx) -> Outcome<(Body, HealReport)> {
        if self.data.elements.is_empty() {
            return Outcome::Missing("err_gsd_missing");
        }
        if self.data.references().any(|f| {
            self.editing
                .is_some_and(|me| f == me || cx.doc.is_downstream(f, me))
        }) {
            return Outcome::Failed("err_ref_later".into());
        }
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        Outcome::of(ops::healed(
            &cx.doc,
            &cx.build,
            &self.data,
            self.editing.unwrap_or(FeatureId(0)),
            &body,
        ))
    }

    /// Looks for the faults, once for the same elements and distance.
    fn look(&mut self, cx: &Cx) {
        let now = (&self.data.elements, self.data.distance);
        let same = |l: &Looked| (&l.elements, l.distance) == now;
        if self.looked.as_ref().is_some_and(same) {
            return;
        }
        self.chosen = None;
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let found = ops::skin_faults(&cx.doc, &cx.build, &self.data, &body);
        self.looked = found.map(|(skin, lines)| Looked {
            elements: self.data.elements.clone(),
            distance: self.data.distance,
            skin,
            lines,
        });
    }

    /// The distance the skin asks for, when it is wider than the one set.
    fn offered(&self) -> Option<f64> {
        let offered = self.looked.as_ref()?.skin.offered?;
        (offered > self.data.distance).then_some(offered)
    }

    /// The rows about the elements as they are.
    fn fault_rows(&self) -> Vec<Field> {
        let Some(l) = &self.looked else {
            return Vec::new();
        };
        let mut rows = vec![row(
            "f_gsd_heal_pieces",
            FieldValue::Count(l.skin.pieces.len()),
        )];
        if let [one] = &l.skin.pieces[..] {
            if let Some(v) = one.volume {
                rows.push(reading("f_gsd_heal_volume", v, Unit::Volume));
            }
        }
        if !l.skin.faults.is_empty() {
            let list = FieldValue::List {
                rows: l.skin.faults.len(),
                selected: self.chosen,
            };
            rows.push(row(FAULTS, list));
        }
        if let Some(d) = self.offered() {
            rows.push(reading("f_gsd_heal_offered", d, Unit::Length));
            rows.push(row(TAKE, FieldValue::Button { enabled: true }));
        }
        rows
    }

    fn failure(&self) -> Option<&crate::body::Failure> {
        self.result.as_ref().and_then(|r| r.failure())
    }

    /// The whole surface or curve a click stands for.
    fn element(cx: &Cx, r: Reference) -> Option<Reference> {
        let whole = match (&r, r.features().last()) {
            (Reference::Sub(_), Some(&owner)) => Reference::Plane(owner),
            _ => r,
        };
        let Reference::Plane(id) = whole else {
            return None;
        };
        let geometry = cx
            .doc
            .feature(id)
            .is_some_and(|f| f.kind.is_geometry_feature());
        (geometry && cx.build.body(id).is_some()).then_some(whole)
    }

    fn is_edge(cx: &Cx, r: &Reference) -> bool {
        let mut geo = wf::Geo::default();
        matches!(r, Reference::Sub(_))
            && wf::gather(&cx.doc, &cx.build, &final_body(&cx.build), r, &mut geo).is_ok()
            && !geo.curves.is_empty()
            && geo.points.is_empty()
            && !geo.has_surfaces()
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn reading(key: &'static str, value: f64, unit: Unit) -> Field {
    row(
        key,
        FieldValue::Reading {
            value,
            unit,
            approx: true,
        },
    )
}

/// What a fault is and what to do about it.
fn fault_key(kind: FaultKind) -> &'static str {
    match kind {
        FaultKind::Doubled => "fault_doubled",
        FaultKind::Turned => "fault_turned",
        FaultKind::ThirdFace => "fault_third_face",
        FaultKind::OneSided => "fault_one_sided",
        FaultKind::Gap => "fault_gap",
        FaultKind::OffFace => "fault_off_face",
        FaultKind::TinyFace => "fault_tiny_face",
        FaultKind::TinyEdge => "fault_tiny_edge",
        FaultKind::Open => "fault_open",
    }
}

fn fault_size(kind: FaultKind, size: f64) -> String {
    match kind {
        FaultKind::Turned | FaultKind::ThirdFace | FaultKind::OneSided => {
            format!("{size:.0} faces")
        }
        FaultKind::Doubled | FaultKind::Open => format!("{size:.3} mm around"),
        _ => format!("{size:.4} mm"),
    }
}

/// The rows of the report.
fn report_rows(r: &HealReport, tangent: bool) -> Vec<Field> {
    let widest = r.closed.iter().map(|g| g.gap).fold(0.0, f64::max);
    let mut rows = vec![
        row("f_gsd_heal_closed", FieldValue::Count(r.closed.len())),
        reading("f_gsd_heal_widest", widest, Unit::Length),
        row("f_gsd_heal_open", FieldValue::Count(r.open.len())),
        reading("f_gsd_heal_moved", r.moved, Unit::Length),
    ];
    if tangent {
        rows.push(row(
            "f_gsd_heal_smoothed",
            FieldValue::Count(r.smoothed.len()),
        ));
        rows.push(row("f_gsd_heal_left", FieldValue::Count(r.left.len())));
        rows.push(row("f_gsd_heal_kept", FieldValue::Count(r.sharp.len())));
    }
    rows
}

impl Command for HealingCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match &self.result {
            Some(r) => r.ready().map(|_| ()),
            None => Err("err_gsd_missing"),
        })
    }

    fn id(&self) -> &'static str {
        "gsd_healing"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            ELEMENTS => "prompt_gsd_heal",
            SHARP => "prompt_gsd_heal_sharp",
            _ => "prompt_gsd_heal_frozen",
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
        let x = &self.data;
        let tangent = x.continuity == HealContinuity::Tangent;
        let slot = |k: usize| {
            let filled = match self.picks[k].as_slice() {
                [] => None,
                [one] => Some(*one),
                many => Some(Pick::Several(many.len())),
            };
            row(
                BOXES[k],
                FieldValue::Slot {
                    filled,
                    active: self.active == k,
                },
            )
        };
        let mut rows = vec![
            slot(ELEMENTS),
            row(
                "f_gsd_heal_continuity",
                FieldValue::Choice {
                    options: HealContinuity::LABELS,
                    selected: x.continuity as usize,
                },
            ),
            row("f_gsd_merge", FieldValue::Length(x.distance)),
            row(
                "f_gsd_heal_distance",
                FieldValue::Length(x.distance_objective),
            ),
            row("f_gsd_heal_partial", FieldValue::Bool(x.partial)),
            row("f_gsd_heal_clean", FieldValue::Bool(x.clean)),
        ];
        if tangent {
            rows.push(row("f_gsd_heal_angle", FieldValue::Angle(x.tangency_angle)));
            rows.push(row(
                "f_gsd_heal_objective",
                FieldValue::Angle(x.tangency_objective),
            ));
            rows.push(slot(SHARP));
        }
        rows.push(slot(FROZEN));
        rows.extend(self.fault_rows());
        if let Some(r) = &self.report {
            rows.extend(report_rows(r, tangent));
        }
        rows.extend(feature::note_row(NOTE, self.failure()));
        rows
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let faults = match (&self.looked, key) {
            (Some(l), FAULTS) => &l.skin.faults[..],
            _ => &[],
        };
        let one = |f: &kangal_kernel::heal::faults::Fault| ListRow {
            key: fault_key(f.kind),
            items: Vec::new(),
            text: Some(fault_size(f.kind, f.size)),
        };
        faults.iter().map(one).collect()
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if let (TAKE, Some(d)) = (key, self.offered()) {
            self.data.distance = d;
        }
        Ok(Flow::Continue)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        for k in 0..BOXES.len() {
            self.picks[k] = self
                .list(k)
                .iter()
                .map(|r| crate::transformation::pick_of(cx, r))
                .collect();
        }
        self.look(cx);
        let made = self.outcome(cx);
        self.report = made.made().map(|x| x.1.clone());
        self.result = Some(made.map(|(b, _)| preview_mesh(&b.solid)));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let x = &mut self.data;
        match (key, value) {
            (_, FieldValue::Slot { filled, active }) => {
                if let Some(k) = BOXES.iter().position(|b| *b == key) {
                    if filled.is_none() {
                        self.list_mut(k).clear();
                        if k == ELEMENTS {
                            self.data.frozen.clear();
                        }
                    }
                    if active {
                        self.active = k;
                    }
                }
            }
            ("f_gsd_merge", FieldValue::Length(v)) => x.distance = v,
            ("f_gsd_heal_distance", FieldValue::Length(v)) => x.distance_objective = v,
            ("f_gsd_heal_partial", FieldValue::Bool(v)) => x.partial = v,
            ("f_gsd_heal_clean", FieldValue::Bool(v)) => x.clean = v,
            (FAULTS, FieldValue::List { selected, .. }) => {
                let count = self.looked.as_ref().map_or(0, |l| l.skin.faults.len());
                self.chosen = selected.filter(|k| *k < count);
            }
            ("f_gsd_heal_angle", FieldValue::Angle(v)) => x.tangency_angle = v,
            ("f_gsd_heal_objective", FieldValue::Angle(v)) => x.tangency_objective = v,
            ("f_gsd_heal_continuity", FieldValue::Choice { selected, .. }) => {
                if let Some(c) = HealContinuity::ALL.get(selected) {
                    x.continuity = *c;
                }
                // The sharp edges mean something for tangency only.
                if x.continuity == HealContinuity::Point {
                    x.sharp.clear();
                    if self.active == SHARP {
                        self.active = ELEMENTS;
                    }
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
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
        let k = self.active;
        let r = match k {
            SHARP => Some(r).filter(|r| Self::is_edge(cx, r)),
            ELEMENTS => Self::element(cx, r),
            _ => Self::element(cx, r).filter(|r| self.data.elements.contains(r)),
        };
        let Some(r) = r else {
            return Flow::Continue;
        };
        let list = self.list_mut(k);
        match list.iter().position(|x| *x == r) {
            Some(i) => {
                list.remove(i);
                if k == ELEMENTS {
                    self.data.frozen.retain(|x| *x != r);
                }
            }
            None => list.push(r),
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.as_ref()?.made().cloned()
    }

    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        if let Some(l) = &self.looked {
            let marked = l.skin.faults.iter().filter(|f| f.kind != FaultKind::Open);
            out.points.extend(marked.map(|f| f.at));
            if let Some(k) = self.chosen {
                let f = &l.skin.faults[k];
                out.labels.push((f.at, fault_size(f.kind, f.size)));
                let lines = l.lines[k].iter();
                out.coloured.extend(lines.map(|s| (*s, MARK)));
            }
        }
        let Some(r) = &self.report else {
            return out;
        };
        for g in &r.open {
            out.points.push(g.at);
            out.labels.push((g.at, format!("{:.4} mm", g.gap)));
        }
        for c in &r.left {
            out.points.push(c.at);
            out.labels
                .push((c.at, format!("{:.3} deg", c.after.to_degrees())));
        }
        out
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome(cx).ready()?;
        let kind = FeatureKind::Healing(self.data.clone());
        let editing = self.editing;
        feature::commit_with(cx, editing, "Healing", |cx| {
            // A new Healing hides its elements, as a Join does.
            if editing.is_none() {
                for id in ops::hidden_inputs(&kind) {
                    if let Some(f) = cx.doc.feature_mut(id) {
                        f.hidden = true;
                    }
                }
            }
            kind
        });
        Ok(Flow::Finish)
    }
}
