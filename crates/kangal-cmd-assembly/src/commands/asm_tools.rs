// SPDX-License-Identifier: AGPL-3.0-or-later
//! Assembly tools around the constraints and the product structure
//! (docs/design/assembly.md): Fix Together, Change Constraint, Replace
//! Component, Reuse Pattern, and the Analyze dialogs (Constraints,
//! Degrees of Freedom, Dependencies). Replace Component and Reuse Pattern
//! need documents other than the product: their dialogs leave the request
//! in `Cx::constraints`, the workspace carries it out
//! (workspace_asm_tools.rs).

use crate::asm_constraint::{
    freedoms, measure, refresh, shown_in, suits, AngleMode, ConstraintId, ConstraintKind, Member,
    Orientation, State,
};
use crate::asm_doubled::{of_constraints, Doubled};
use crate::asm_flexible::AsBuilt;
use crate::asm_requests::ReuseRequest;
use crate::command::{
    Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::naming::SubName;
use crate::product::{
    component_of, constraint_item, constraint_of, part_of, view_id, ComponentId, Placement,
};
use kangal_solve::rigid::Freedom;

/// The component a pick in the view or the tree stands for, taken through
/// the one just below the active product that holds it (what moves).
pub(super) fn top_component(cx: &Cx, item: &SelItem) -> Option<ComponentId> {
    let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
        return None;
    };
    if constraint_of(*f).is_some() || crate::product::is_root_item(*f) {
        return None;
    }
    let p = cx.doc.product()?;
    p.child_in(cx.constraints.active, component_of(*f))
}

/// The constraint a selection holds, if any.
fn picked_constraint(cx: &Cx, item: &SelItem) -> Option<ConstraintId> {
    let SelItem::Feature(f) = item else {
        return None;
    };
    let id = constraint_of(*f)?;
    cx.doc.product()?.constraint(id).map(|k| k.id)
}

// ---- Fix Together ---------------------------------------------------------------------------

/// Fix Together (`asm_fix_together`): the components listed keep their
/// places relative to each other and move as one (a Manipulation, a
/// compass drag or Update moves them together). Opened on a Fix
/// Together selected, it edits its list.
#[derive(Default)]
pub struct FixTogether {
    members: Vec<ComponentId>,
    editing: Option<ConstraintId>,
}

impl FixTogether {
    pub fn new() -> Self {
        Self::default()
    }

    /// A pick adds the component, or takes it out when it is listed.
    fn toggle(&mut self, c: ComponentId) {
        match self.members.iter().position(|&m| m == c) {
            Some(i) => {
                self.members.remove(i);
            }
            None => self.members.push(c),
        }
    }
}

impl Command for FixTogether {
    fn id(&self) -> &'static str {
        "asm_fix_together"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_fix_together"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let items = cx.selection.clone();
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        // A Fix Together selected: its list is edited.
        for item in &items {
            if let Some(k) = picked_constraint(cx, item).and_then(|id| p.constraint(id)) {
                if k.kind == ConstraintKind::FixTogether {
                    self.editing = Some(k.id);
                    self.members = k.members.iter().map(|m| m.component).collect();
                    return Ok(Flow::Continue);
                }
            }
        }
        // Components already selected come as picks (`Session::run`).
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_ft_components",
                value: FieldValue::List {
                    rows: self.members.len(),
                    selected: None,
                },
            },
            Field {
                key: "f_ft_hint",
                value: FieldValue::Info("asm_ft_hint"),
            },
        ]
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != "f_ft_components" {
            return Vec::new();
        }
        self.members
            .iter()
            .map(|&c| ListRow {
                key: "asm_ft_member",
                items: vec![Pick::Feature(view_id(c, 0))],
                text: None,
            })
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        // A row clicked leaves the list (as a second pick of it does).
        if let ("f_ft_components", Some(i)) = (key, row) {
            if i < self.members.len() {
                self.members.remove(i);
            }
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(c) = top_component(cx, item) {
            self.toggle(c);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let members: Vec<ComponentId> = self
            .members
            .iter()
            .copied()
            .filter(|&c| p.component(c).is_some())
            .collect();
        if members.len() < 2 {
            return Err("err_asm_fix_together_two");
        }
        let world = |c: ComponentId| p.world(c).unwrap_or_default();
        // Editing: the members kept keep the places they were fixed at;
        // one added comes in where it is now relative to the first kept.
        let old: Vec<Member> = self
            .editing
            .and_then(|id| p.constraint(id))
            .map(|k| k.members.clone())
            .unwrap_or_default();
        let base = old.iter().find(|m| members.contains(&m.component));
        let list: Vec<Member> = members
            .iter()
            .map(|&c| {
                if let Some(m) = old.iter().find(|m| m.component == c) {
                    return m.clone();
                }
                let at = match base.and_then(|b| Some((b, b.at.transform()?))) {
                    Some((b, b_at)) => world(c).then(&world(b.component).inverse()).then(&b_at),
                    None => world(c),
                };
                Member {
                    component: c,
                    at: Placement::from_transform(&at),
                }
            })
            .collect();
        let owner = cx.constraints.active;
        cx.doc.checkpoint();
        let p = cx.doc.product_mut().ok_or("err_asm_not_product")?;
        let id = match self.editing.and_then(|id| p.constraint_mut(id)) {
            Some(k) => {
                k.members = list;
                k.id
            }
            None => {
                let id = p.add_constraint(ConstraintKind::FixTogether, Vec::new());
                if let Some(k) = p.constraint_mut(id) {
                    k.members = list;
                    k.owner = owner;
                }
                id
            }
        };
        refresh(cx);
        cx.selection = vec![SelItem::Feature(constraint_item(id))];
        Ok(Flow::Finish)
    }
}

// ---- Change Constraint ----------------------------------------------------------------------

/// The kinds Change Constraint offers, in its list.
pub const CHANGE_TO: &[&str] = &[
    "asm_coincidence",
    "asm_contact",
    "asm_offset",
    "asm_angle",
    "asm_change_parallel",
    "asm_change_perpendicular",
];

/// Change Constraint (`asm_change_constraint`): a constraint becomes
/// another kind on the same elements, its value taken from where they are
/// now (Change Constraint). The kinds the elements do not suit are
/// refused at OK with the reason.
#[derive(Default)]
pub struct ChangeConstraint {
    target: Option<ConstraintId>,
    to: usize,
}

impl ChangeConstraint {
    pub fn new() -> Self {
        Self::default()
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) -> bool {
        let Some(id) = picked_constraint(cx, item) else {
            return false;
        };
        let p = cx.doc.product().expect("a product");
        let Some(k) = p.constraint(id) else {
            return false;
        };
        let own = matches!(
            k.kind,
            ConstraintKind::Middle { .. } | ConstraintKind::Frame
        );
        if own || k.kind.elements() < 2 {
            return false;
        }
        self.target = Some(id);
        // The list starts on another kind than the constraint's.
        let now = k.kind.command();
        if CHANGE_TO.get(self.to) == Some(&now) {
            self.to = (self.to + 1) % CHANGE_TO.len();
        }
        true
    }
}

/// The constraint of kind `to` (an index into [`CHANGE_TO`]) between
/// elements `a` and `b`, with the values they have now.
fn changed_kind(
    to: usize,
    a: &crate::asm_constraint::Element,
    b: &crate::asm_constraint::Element,
) -> ConstraintKind {
    let angle = |mode| ConstraintKind::Angle {
        mode,
        angle: 0.0,
        sector: 0,
    };
    match to {
        0 => ConstraintKind::Coincidence {
            orientation: Orientation::Undefined,
        },
        1 => ConstraintKind::Contact,
        2 => {
            let probe = ConstraintKind::Offset {
                distance: 0.0,
                orientation: Orientation::Undefined,
            };
            ConstraintKind::Offset {
                distance: measure(&probe, a, b).unwrap_or(0.0),
                orientation: Orientation::Undefined,
            }
        }
        3 => {
            let probe = angle(AngleMode::Angle);
            ConstraintKind::Angle {
                mode: AngleMode::Angle,
                angle: shown_in(measure(&probe, a, b).unwrap_or(0.0), 0),
                sector: 0,
            }
        }
        4 => angle(AngleMode::Parallel),
        _ => angle(AngleMode::Perpendicular),
    }
}

impl Command for ChangeConstraint {
    fn id(&self) -> &'static str {
        "asm_change_constraint"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_pick_constraint"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmConstraint),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        let items = cx.selection.clone();
        for item in &items {
            if self.take(cx, item) {
                break;
            }
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_asm_constraint",
                value: FieldValue::Slot {
                    filled: self.target.map(|id| Pick::Feature(constraint_item(id))),
                    active: true,
                },
            },
            Field {
                key: "f_change_to",
                value: FieldValue::Choice {
                    options: CHANGE_TO,
                    selected: self.to,
                },
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_asm_constraint", FieldValue::Slot { filled: None, .. }) => self.target = None,
            ("f_change_to", FieldValue::Choice { selected, .. }) if selected < CHANGE_TO.len() => {
                self.to = selected;
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.take(cx, item);
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.target.ok_or("err_asm_pick_constraint")?;
        let p = cx.doc.product().ok_or("err_asm_pick_constraint")?;
        let k = p.constraint(id).ok_or("err_asm_pick_constraint")?.clone();
        let (Some(ra), Some(rb)) = (k.elements.first(), k.elements.get(1)) else {
            return Err("err_asm_change_kind");
        };
        let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
        let (Some(a), Some(b)) = (built.element(ra), built.element(rb)) else {
            return Err("asm_broken_element");
        };
        let kind = changed_kind(self.to, &a, &b);
        suits(&kind, &a, &b)?;
        cx.doc.checkpoint();
        let p = cx.doc.product_mut().ok_or("err_asm_pick_constraint")?;
        // A name that only said the old kind follows the new one.
        let old_base = format!("{}.", k.kind.name());
        let renamed =
            k.name.starts_with(&old_base) && k.name[old_base.len()..].parse::<u32>().is_ok();
        let name = renamed.then(|| {
            (1..)
                .map(|n| format!("{}.{n}", kind.name()))
                .find(|n| !p.constraints.iter().any(|c| &c.name == n))
                .expect("a free name")
        });
        if let Some(c) = p.constraint_mut(id) {
            c.kind = kind;
            c.elements.truncate(2);
            if let Some(name) = name {
                c.name = name;
            }
        }
        refresh(cx);
        cx.selection = vec![SelItem::Feature(constraint_item(id))];
        Ok(Flow::Finish)
    }
}

// ---- Replace Component ----------------------------------------------------------------------

/// Replace Component (`asm_replace_component`): the component chosen (and,
/// when asked, every instance of the same document) becomes an instance
/// of the document chosen next in the file dialog, at the same place. The
/// constraints whose elements the new document still has keep holding;
/// the others are kept, broken, and named in a note.
#[derive(Default)]
pub struct ReplaceComponent {
    target: Option<ComponentId>,
    all: bool,
}

impl ReplaceComponent {
    pub fn new() -> Self {
        Self::default()
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) -> bool {
        let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
            return false;
        };
        let Some(p) = cx.doc.product() else {
            return false;
        };
        // The instance of a document the pick is in (a component of the
        // product's own has no document to replace).
        let c = component_of(*f);
        if !p.component(c).is_some_and(|k| k.document().is_some()) {
            return false;
        }
        self.target = Some(c);
        true
    }
}

impl Command for ReplaceComponent {
    fn id(&self) -> &'static str {
        "asm_replace_component"
    }

    fn prompt(&self) -> &'static str {
        if self.target.is_some() {
            "prompt_asm_replace_ok"
        } else {
            "prompt_asm_replace"
        }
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
        let items = cx.selection.clone();
        for item in &items {
            if self.take(cx, item) {
                break;
            }
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_component",
                value: FieldValue::Slot {
                    filled: self.target.map(|c| Pick::Feature(view_id(c, 0))),
                    active: true,
                },
            },
            Field {
                key: "f_replace_all",
                value: FieldValue::Bool(self.all),
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_component", FieldValue::Slot { filled: None, .. }) => self.target = None,
            ("f_replace_all", FieldValue::Bool(v)) => self.all = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.take(cx, item);
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let c = self.target.ok_or("err_asm_replace_pick")?;
        let p = cx.doc.product().ok_or("err_asm_replace_pick")?;
        let doc = p
            .component(c)
            .and_then(|k| k.document())
            .ok_or("err_asm_replace_pick")?
            .to_owned();
        let list: Vec<ComponentId> = if self.all {
            p.all()
                .iter()
                .filter(|k| k.document() == Some(doc.as_str()))
                .map(|k| k.id)
                .collect()
        } else {
            vec![c]
        };
        cx.constraints.replace = Some(list);
        cx.file_request = Some(FileRequest::OpenComponents);
        Ok(Flow::Finish)
    }
}

// ---- Reuse Pattern --------------------------------------------------------------------------

/// Reuse Pattern (`asm_reuse_pattern`): a component placed on a feature
/// of a part (a bolt in a hole) gets one more instance on every copy of
/// the pattern that copies that feature (Reuse Pattern), placed
/// by the pattern's own motions; with "Re-use constraints" each new
/// instance gets the constraints the first has with the part, on the
/// copies' faces.
pub struct ReusePattern {
    pattern: Option<(FeatureId, SubName)>,
    components: Vec<ComponentId>,
    /// A row that follows the pattern, and not loose copies.
    follow: bool,
    constraints: bool,
    /// The box the next pick fills (0: pattern, 1: components).
    active: usize,
    /// Why the last click was refused (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl Default for ReusePattern {
    fn default() -> Self {
        ReusePattern {
            pattern: None,
            components: Vec::new(),
            follow: true,
            constraints: true,
            active: 0,
            refused: None,
        }
    }
}

impl ReusePattern {
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts `item` in the active box, or says why it does not take it.
    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        if self.active == 0 {
            // A face (or an edge, by one of its faces) of a part.
            let SelItem::Sub { feature, name } = item else {
                return Err("err_asm_reuse_face");
            };
            face_of(name).ok_or("err_asm_reuse_face")?;
            p.component(component_of(*feature))
                .and_then(|k| k.document())
                .ok_or("err_asm_reuse_part")?;
            self.pattern = Some((*feature, name.clone()));
            if self.components.is_empty() {
                self.active = 1;
            }
            return Ok(());
        }
        let c = top_component(cx, item).ok_or("err_asm_outside_active")?;
        if self
            .pattern
            .as_ref()
            .is_some_and(|(f, _)| p.child_in(cx.constraints.active, component_of(*f)) == Some(c))
        {
            return Err("err_asm_same_component");
        }
        match self.components.iter().position(|k| *k == c) {
            Some(i) => drop(self.components.remove(i)),
            None => self.components.push(c),
        }
        Ok(())
    }
}

/// The face a picked element names for Reuse Pattern: a face, or the face
/// of a pattern copy (else the first) among an edge's or vertex's.
fn face_of(name: &SubName) -> Option<crate::naming::FaceName> {
    match name {
        SubName::Face(f) => Some(*f),
        SubName::Edge(m) | SubName::Vertex(m) => m
            .faces
            .iter()
            .find(|f| f.instance.is_some())
            .or(m.faces.first())
            .copied(),
    }
}

impl Command for ReusePattern {
    fn id(&self) -> &'static str {
        "asm_reuse_pattern"
    }

    fn prompt(&self) -> &'static str {
        if self.active == 0 {
            "prompt_asm_reuse_pattern"
        } else {
            "prompt_asm_reuse_component"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(if self.active == 0 {
                SelFilter::AsmElement
            } else {
                SelFilter::Component
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // What is already selected comes as picks (`Session::run`).
        cx.doc.product().ok_or("err_asm_not_product")?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_reuse_pattern",
                value: FieldValue::Slot {
                    filled: self.pattern.as_ref().map(|(f, _)| Pick::Feature(*f)),
                    active: self.active == 0,
                },
            },
            Field {
                key: "f_reuse_component",
                value: FieldValue::Slot {
                    filled: super::asm_multi::components_shown(&self.components),
                    active: self.active == 1,
                },
            },
            Field {
                key: "f_reuse_follow",
                value: FieldValue::Bool(self.follow),
            },
            Field {
                key: "f_reuse_constraints",
                value: FieldValue::Bool(self.constraints),
            },
        ]
    }

    fn field_enabled(&self, key: &str) -> bool {
        // A row holds its copies itself.
        key != "f_reuse_constraints" || !self.follow
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_reuse_follow", FieldValue::Bool(v)) => self.follow = v,
            ("f_reuse_pattern", FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.pattern = None;
                }
                self.active = 0;
            }
            ("f_reuse_component", FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.components.clear();
                }
                self.active = 1;
            }
            ("f_reuse_constraints", FieldValue::Bool(v)) => self.constraints = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.take(cx, item).err();
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn refusal(&self, _cx: &Cx, _item: &SelItem) -> Option<&'static str> {
        Some("err_asm_reuse_face")
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let (f, name) = self.pattern.clone().ok_or("err_asm_reuse_pick")?;
        if self.components.is_empty() {
            return Err("err_asm_reuse_pick");
        }
        let face = face_of(&name).ok_or("err_asm_reuse_pick")?;
        let part = component_of(f);
        cx.constraints.reuse = Some(ReuseRequest {
            part,
            leaf: crate::product::leaf_of(FeatureId(part_of(f))),
            face,
            components: self.components.clone(),
            follow: self.follow,
            constraints: self.constraints,
        });
        Ok(Flow::Finish)
    }
}

// ---- Analyze ---------------------------------------------------------------------------------

/// Analyze > Constraints (`asm_analyze_constraints`): how the constraints
/// of the product stand (Constraints Analysis): the active
/// components, the counts by state and the list of those that do not
/// hold. A row chosen selects its constraint.
#[derive(Default)]
pub struct AnalyzeConstraints {
    counts: [usize; 6],
    /// The constraints that need attention, with their state's key and
    /// their residual in words.
    rows: Vec<(ConstraintId, &'static str, Option<String>)>,
    chosen: Option<usize>,
    /// What is held twice, and the names of the constraints.
    doubled: Doubled,
    names: Vec<(ConstraintId, String)>,
}

impl AnalyzeConstraints {
    fn named(&self, ids: &[ConstraintId]) -> String {
        let name = |id: &ConstraintId| self.names.iter().find(|(k, _)| k == id);
        let names: Vec<&str> = (ids.iter().filter_map(name))
            .map(|(_, n)| n.as_str())
            .collect();
        names.join(", ")
    }

    pub fn new() -> Self {
        Self::default()
    }

    fn compute(&mut self, cx: &Cx) {
        let Some(p) = cx.doc.product() else {
            return;
        };
        let status = &cx.constraints.status;
        let mut counts = [0; 6];
        counts[0] = p.constraints.len();
        let mut rows = Vec::new();
        for k in &p.constraints {
            let state = status.state(k.id).cloned().unwrap_or(State::NotSatisfied);
            let i = match state {
                State::Satisfied => 1,
                State::NotSatisfied => 2,
                State::Conflicting => 3,
                State::Broken(_) => 4,
                State::Inactive => 5,
            };
            counts[i] += 1;
            let key = match state {
                State::NotSatisfied => "asm_state_not_satisfied",
                State::Conflicting => "asm_state_conflicting",
                State::Broken(why) => why,
                _ => "",
            };
            if matches!(i, 2..=4) {
                let residual = status.residual(k.id).filter(|_| i != 4);
                rows.push((k.id, key, residual.map(|r| format!("({r:.6})"))));
            }
        }
        self.counts = counts;
        self.rows = rows;
        self.names = (p.constraints.iter())
            .map(|k| (k.id, k.name.clone()))
            .collect();
        self.doubled = AsBuilt::of(cx).map_or_else(Doubled::default, |b| of_constraints(p, &b));
    }
}

impl Command for AnalyzeConstraints {
    fn id(&self) -> &'static str {
        "asm_analyze_constraints"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_analyze"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        self.compute(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.compute(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let count = |key, n| Field {
            key,
            value: FieldValue::Count(n),
        };
        let mut out = vec![
            count("f_ac_total", self.counts[0]),
            count("f_ac_satisfied", self.counts[1]),
            count("f_ac_not_satisfied", self.counts[2]),
            count("f_ac_conflicting", self.counts[3]),
            count("f_ac_broken", self.counts[4]),
            count("f_ac_inactive", self.counts[5]),
        ];
        out.push(if self.rows.is_empty() {
            Field {
                key: "f_ac_result",
                value: FieldValue::Info("asm_ac_all_hold"),
            }
        } else {
            Field {
                key: "f_ac_list",
                value: FieldValue::List {
                    rows: self.rows.len(),
                    selected: self.chosen,
                },
            }
        });
        if !self.doubled.spare.is_empty() {
            out.push(Field {
                key: "f_ac_spare",
                value: FieldValue::List {
                    rows: self.doubled.spare.len(),
                    selected: None,
                },
            });
        }
        if !self.doubled.partly.is_empty() {
            out.push(Field {
                key: "f_ac_partly",
                value: FieldValue::Text,
            });
        }
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key != "f_ac_partly" {
            return String::new();
        }
        tr(lang, "asm_ac_partly")
            .replacen("{}", &self.named(&self.doubled.partly), 1)
            .replacen("{}", &self.doubled.directions.to_string(), 1)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == "f_ac_spare" {
            let row = |(id, with): &(ConstraintId, Vec<ConstraintId>)| ListRow {
                key: "asm_ac_spare",
                items: vec![Pick::Feature(constraint_item(*id))],
                text: Some(self.named(with)),
            };
            return self.doubled.spare.iter().map(row).collect();
        }
        if key != "f_ac_list" {
            return Vec::new();
        }
        self.rows
            .iter()
            .map(|(id, state, residual)| ListRow {
                key: state,
                items: vec![Pick::Feature(constraint_item(*id))],
                text: residual.clone(),
            })
            .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == "f_ac_spare" {
            if let Some((id, _)) = row.and_then(|i| self.doubled.spare.get(i)) {
                cx.selection = vec![SelItem::Feature(constraint_item(*id))];
            }
            return;
        }
        if key != "f_ac_list" {
            return;
        }
        self.chosen = row.filter(|&i| i < self.rows.len());
        if let Some(i) = self.chosen {
            cx.selection = vec![SelItem::Feature(constraint_item(self.rows[i].0))];
        }
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

/// Analyze > Degrees of Freedom (`asm_dof_analysis`): the freedom a component keeps
/// with the others held where they are, as the translations and the
/// rotation axes it can move along (Degrees of Freedom; the axes
/// are drawn in the view).
#[derive(Default)]
pub struct DegreesOfFreedom {
    target: Option<ComponentId>,
    freedoms: Vec<Freedom>,
    fixed: bool,
}

impl DegreesOfFreedom {
    pub fn new() -> Self {
        Self::default()
    }

    fn compute(&mut self, cx: &Cx) {
        self.freedoms.clear();
        let (Some(c), Some(p)) = (self.target, cx.doc.product()) else {
            return;
        };
        let Some(built) = AsBuilt::of(cx) else {
            return;
        };
        let owner = cx.constraints.active;
        self.fixed = p.fixed_in(owner, c);
        self.freedoms = freedoms(p, &built, owner, c).unwrap_or_default();
    }
}

/// A direction or a point as text: `(1, 0, 0)`.
fn triple(v: [f64; 3]) -> String {
    let n = |x: f64| crate::command::number_text(if x.abs() < 1e-9 { 0.0 } else { x }, 3);
    format!("({}, {}, {})", n(v[0]), n(v[1]), n(v[2]))
}

impl Command for DegreesOfFreedom {
    fn id(&self) -> &'static str {
        "asm_dof_analysis"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_dof"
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
        let items = cx.selection.clone();
        if let Some(c) = items.iter().find_map(|i| top_component(cx, i)) {
            self.target = Some(c);
        }
        self.compute(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.compute(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_component",
            value: FieldValue::Slot {
                filled: self.target.map(|c| Pick::Feature(view_id(c, 0))),
                active: true,
            },
        }];
        if self.target.is_some() {
            out.push(Field {
                key: "f_dof_count",
                value: FieldValue::Count(self.freedoms.len()),
            });
            out.push(if self.fixed {
                Field {
                    key: "f_dof_result",
                    value: FieldValue::Info("asm_dof_fixed"),
                }
            } else if self.freedoms.is_empty() {
                Field {
                    key: "f_dof_result",
                    value: FieldValue::Info("asm_dof_none"),
                }
            } else {
                Field {
                    key: "f_dof_list",
                    value: FieldValue::List {
                        rows: self.freedoms.len(),
                        selected: None,
                    },
                }
            });
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_component", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.target = None;
            self.freedoms.clear();
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != "f_dof_list" {
            return Vec::new();
        }
        self.freedoms
            .iter()
            .map(|f| match *f {
                Freedom::Translation(d) => ListRow {
                    key: "asm_dof_translation",
                    items: Vec::new(),
                    text: Some(triple(d)),
                },
                Freedom::Rotation { point, axis } => ListRow {
                    key: "asm_dof_rotation",
                    items: Vec::new(),
                    text: Some(format!("{} @ {}", triple(axis), triple(point))),
                },
            })
            .collect()
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(c) = top_component(cx, item) {
            self.target = Some(c);
            self.compute(cx);
        }
        Flow::Continue
    }

    fn overlay(&self) -> crate::command::Overlay {
        // The rotation axes and the translation directions, from the
        // component's origin.
        let mut o = crate::command::Overlay::default();
        for f in &self.freedoms {
            if let Freedom::Rotation { point, axis } = *f {
                let p = glam::DVec3::from_array(point);
                let d = glam::DVec3::from_array(axis) * 60.0;
                o.lines.push([p - d, p + d]);
                o.points.push(p);
            }
        }
        o
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

/// Analyze > Dependencies (`asm_dependencies`): the constraints of a
/// component and the components each ties it to (the Dependencies
/// tree, as a list).
#[derive(Default)]
pub struct Dependencies {
    target: Option<ComponentId>,
    /// Each constraint of the component and the others it relates.
    rows: Vec<(ConstraintId, Vec<ComponentId>)>,
}

impl Dependencies {
    pub fn new() -> Self {
        Self::default()
    }

    fn compute(&mut self, cx: &Cx) {
        self.rows.clear();
        let (Some(c), Some(p)) = (self.target, cx.doc.product()) else {
            return;
        };
        // The component stands for what is below it too.
        let mine = |k: ComponentId| k == c || p.child_in(Some(c), k).is_some();
        for k in &p.constraints {
            let comps = k.components();
            if !comps.iter().any(|&x| mine(x)) {
                continue;
            }
            let mut others: Vec<ComponentId> = Vec::new();
            for x in comps {
                if !mine(x) && !others.contains(&x) {
                    others.push(x);
                }
            }
            self.rows.push((k.id, others));
        }
    }
}

impl Command for Dependencies {
    fn id(&self) -> &'static str {
        "asm_dependencies"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_dependencies"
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
        let items = cx.selection.clone();
        if let Some(c) = items.iter().find_map(|i| match i {
            SelItem::Feature(f) | SelItem::Sub { feature: f, .. }
                if constraint_of(*f).is_none() && !crate::product::is_root_item(*f) =>
            {
                Some(component_of(*f))
            }
            _ => None,
        }) {
            self.target = Some(c);
        }
        self.compute(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.compute(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_component",
            value: FieldValue::Slot {
                filled: self.target.map(|c| Pick::Feature(view_id(c, 0))),
                active: true,
            },
        }];
        if self.target.is_some() {
            out.push(if self.rows.is_empty() {
                Field {
                    key: "f_dep_result",
                    value: FieldValue::Info("asm_dep_none"),
                }
            } else {
                Field {
                    key: "f_dep_list",
                    value: FieldValue::List {
                        rows: self.rows.len(),
                        selected: None,
                    },
                }
            });
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_component", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.target = None;
            self.rows.clear();
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != "f_dep_list" {
            return Vec::new();
        }
        self.rows
            .iter()
            .map(|(id, others)| ListRow {
                key: "asm_dep_row",
                items: std::iter::once(Pick::Feature(constraint_item(*id)))
                    .chain(others.iter().map(|&c| Pick::Feature(view_id(c, 0))))
                    .collect(),
                text: None,
            })
            .collect()
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) | SelItem::Sub { feature: f, .. } = item {
            let c = component_of(*f);
            if constraint_of(*f).is_none()
                && cx.doc.product().is_some_and(|p| p.component(c).is_some())
            {
                self.target = Some(c);
                self.compute(cx);
            }
        }
        Flow::Continue
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_change_list_names_existing_commands_and_kinds() {
        assert_eq!(CHANGE_TO.len(), 6);
        let a = crate::asm_constraint::Element::Plane {
            origin: glam::DVec3::ZERO,
            normal: glam::DVec3::Z,
        };
        let b = crate::asm_constraint::Element::Plane {
            origin: glam::DVec3::new(0.0, 0.0, 5.0),
            normal: glam::DVec3::Z,
        };
        // Offset takes the distance there is now.
        match changed_kind(2, &a, &b) {
            ConstraintKind::Offset { distance, .. } => assert!((distance.abs() - 5.0).abs() < 1e-9),
            k => panic!("{k:?}"),
        }
        assert!(matches!(
            changed_kind(4, &a, &b),
            ConstraintKind::Angle {
                mode: AngleMode::Parallel,
                ..
            }
        ));
    }
}
