// SPDX-License-Identifier: AGPL-3.0-or-later
//! The specification tree of a product and the list of its constraints
//! (docs/design/assembly.md).

use super::super::{DocumentId, Workspace};
use super::{ConstraintInfo, ProductRow, RowKind, Under};
use crate::asm_constraint::{AngleMode, ConstraintKind, Orientation, State as KState};
use crate::doc::FeatureId;
use crate::i18n::tr;
use crate::product::{self, ComponentId, LinkKind, Product, Source};
use crate::product_lines::Names as RowNames;
use crate::standard_part::{self, whole_part};

impl Workspace {
    /// The specification tree of the active product: the product, its
    /// components (`Bracket (Bracket.1)`), below a part instance the part's
    /// own tree (read-only), below a product instance its components.
    pub fn product_tree(&self) -> Vec<ProductRow> {
        let Some(s) = self.active() else {
            return Vec::new();
        };
        let Some(p) = s.cx.doc.product() else {
            return Vec::new();
        };
        // The version it stands as, where it has several.
        let versions = p.versions.as_ref();
        let version = versions.and_then(|v| v.version(v.active));
        let version = version.map_or_else(String::new, |v| format!(" [{}]", v.name));
        let mut rows = vec![ProductRow {
            depth: 0,
            kind: RowKind::Product,
            text: format!("{}{version}", crate::part_number::of(&s.cx.doc)),
            component: None,
            document: None,
            problem: None,
            fixed: false,
            active: s.cx.constraints.active.is_none(),
            hidden: false,
            flexible: false,
            path: Vec::new(),
            datum: None,
            names: None,
        }];
        let mut under = Under {
            visiting: vec![s.cx.doc.meta.id.clone()],
            ..Default::default()
        };
        self.tree_rows(p, &p.components, 1, None, &mut under, &mut rows);
        if !p.constraints.is_empty() {
            rows.push(ProductRow {
                depth: 1,
                kind: RowKind::Constraints,
                text: tr(s.lang, "asm_constraints").to_owned(),
                component: None,
                document: None,
                problem: None,
                fixed: false,
                active: false,
                hidden: false,
                flexible: false,
                path: Vec::new(),
                datum: None,
                names: None,
            });
            let doc = self.active_document().expect("an active document");
            for info in self.constraints(doc) {
                let command = p
                    .constraint(info.id)
                    .map_or("asm_fix", |k| k.kind.command());
                rows.push(ProductRow {
                    depth: 2,
                    kind: RowKind::Constraint {
                        id: info.id,
                        command,
                        state: info.state,
                    },
                    text: format!("{} ({})", info.name, info.components.join(", ")),
                    component: None,
                    document: None,
                    problem: info.problem,
                    fixed: false,
                    active: false,
                    hidden: false,
                    flexible: false,
                    path: Vec::new(),
                    datum: None,
                    names: None,
                });
            }
        }
        rows.extend(crate::follow_rows::tree_rows(s, p));
        rows.extend(crate::kinematics_rows::tree_rows(s, p));
        rows.extend(crate::product_cut_rows::tree_rows(s, p));
        rows.extend(crate::product_weld_rows::tree_rows(s, p));
        rows.extend(crate::looks_rows::tree_rows(s.lang, p));
        rows
    }

    /// The constraints of product `doc`, in tree order, with how each
    /// stands.
    pub fn constraints(&self, doc: DocumentId) -> Vec<ConstraintInfo> {
        let Some(s) = self.document(doc) else {
            return Vec::new();
        };
        let Some(p) = s.cx.doc.product() else {
            return Vec::new();
        };
        let status = &s.cx.constraints.status;
        p.constraints
            .iter()
            .map(|k| {
                let state = status.state(k.id).cloned().unwrap_or(KState::NotSatisfied);
                let problem = match &state {
                    KState::Broken(key) => Some(tr(s.lang, key).to_owned()),
                    KState::Conflicting => Some(tr(s.lang, "asm_state_conflicting").to_owned()),
                    _ => None,
                };
                let (orientation, mode) = match k.kind {
                    ConstraintKind::Coincidence { orientation }
                    | ConstraintKind::Middle { orientation }
                    | ConstraintKind::Offset { orientation, .. } => {
                        (Some(Orientation::KEYS[orientation.index()]), None)
                    }
                    ConstraintKind::Angle { mode, .. } => {
                        (None, Some(AngleMode::KEYS[mode.index()]))
                    }
                    _ => (None, None),
                };
                ConstraintInfo {
                    id: k.id,
                    name: k.name.clone(),
                    kind: match k.kind {
                        ConstraintKind::Coincidence { .. } => "coincidence",
                        ConstraintKind::Contact => "contact",
                        ConstraintKind::Offset { .. } => "offset",
                        ConstraintKind::Angle { .. } => "angle",
                        ConstraintKind::Middle { .. } => "middle",
                        ConstraintKind::Frame => "frame",
                        ConstraintKind::Fix { .. } => "fix",
                        ConstraintKind::FixTogether => "fix_together",
                    },
                    value: k.value(),
                    orientation,
                    mode,
                    active: k.active,
                    state: state.key(),
                    problem,
                    components: k
                        .components()
                        .iter()
                        .filter_map(|c| p.component(*c).map(|c| c.instance.clone()))
                        .collect(),
                    elements: k
                        .elements
                        .iter()
                        .map(|e| {
                            serde_json::json!({
                                "component": e.component,
                                "name": serde_json::to_value(&e.name).unwrap_or_default(),
                            })
                        })
                        .collect(),
                }
            })
            .collect()
    }

    /// What the tree calls component `c` of `p`.
    fn names_of(&self, p: &Product, c: &product::Component) -> RowNames {
        use standard_part::library::{is_designation, short_name};
        let part_number = self.reference_of(p, c);
        let part = self.index_shown(c);
        let part = part.and_then(|i| whole_part(&self.docs[i].session.cx.doc));
        let choice = part.map(|(_, standard)| &standard.choice);
        let designated = choice.filter(|c| is_designation(&part_number, c));
        let note = match (c.off, c.not_listed, c.lifted) {
            (true, ..) => "asm_row_off",
            _ if c.unloaded => "asm_row_unloaded",
            (_, true, _) => "asm_row_not_listed",
            (.., true) => "asm_row_lifted",
            _ => "",
        };
        RowNames {
            note: match note {
                "" => String::new(),
                key => format!(" [{}]", tr(self.holder().lang, key)),
            },
            instance: c.instance.clone(),
            standard: choice.is_some(),
            short: designated.and_then(short_name),
            part_number,
        }
    }

    fn tree_rows(
        &self,
        p: &Product,
        list: &[product::Component],
        depth: usize,
        owner: Option<ComponentId>,
        under: &mut Under,
        rows: &mut Vec<ProductRow>,
    ) {
        let before = under.clone();
        for c in list {
            under.state = before.state.below(c);
            let hidden = !under.state.drawn;
            under.path.truncate(before.path.len());
            if owner.is_some() {
                under.path.push(c.id);
            }
            let component = Some(owner.unwrap_or(c.id));
            let names = self.names_of(p, c);
            let text = format!("{} ({}){}", names.part_number, names.instance, names.note);
            let problem = owner
                .is_none()
                .then(|| self.component_problem(c.id))
                .flatten();
            let fixed = p.is_fixed(c.id);
            let active = owner.is_none()
                && self
                    .active()
                    .is_some_and(|s| s.cx.constraints.active == Some(c.id));
            match &c.source {
                Source::Component { components, .. } => {
                    rows.push(ProductRow {
                        depth,
                        kind: RowKind::Component,
                        text,
                        component,
                        document: None,
                        problem,
                        fixed,
                        active,
                        hidden,
                        flexible: c.flexible,
                        path: under.path.clone(),
                        datum: None,
                        names: Some(names),
                    });
                    self.tree_rows(p, components, depth + 1, owner, under, rows);
                }
                Source::Document(id) => {
                    let kind = match p.link(id).map(|l| l.kind) {
                        Some(LinkKind::Product) => RowKind::Product,
                        _ => RowKind::Part,
                    };
                    let index = self.index_permanent(id);
                    rows.push(ProductRow {
                        depth,
                        kind,
                        text,
                        component,
                        document: index.map(|i| self.docs[i].id),
                        problem,
                        fixed,
                        active,
                        hidden,
                        flexible: c.flexible,
                        path: under.path.clone(),
                        datum: None,
                        names: Some(names),
                    });
                    let Some(i) = index else { continue };
                    if under.visiting.iter().any(|v| v == id) {
                        continue;
                    }
                    let doc_id = self.docs[i].id;
                    // Below a version its own components are listed.
                    let shown = self.index_shown(c).unwrap_or(i);
                    let sub = &self.docs[shown].session.cx.doc;
                    match sub.product() {
                        Some(sp) => {
                            under.visiting.push(id.clone());
                            self.tree_rows(sp, &sp.components, depth + 1, component, under, rows);
                            under.visiting.pop();
                        }
                        None => {
                            for (feature, d) in sub.tree() {
                                let Some(f) = sub.feature(feature) else {
                                    continue;
                                };
                                let row = ProductRow {
                                    depth: depth + d,
                                    kind: RowKind::Feature {
                                        document: doc_id,
                                        feature,
                                    },
                                    text: f.name.clone(),
                                    component,
                                    document: Some(doc_id),
                                    problem: None,
                                    fixed: false,
                                    active: false,
                                    hidden,
                                    flexible: false,
                                    path: under.path.clone(),
                                    datum: None,
                                    names: None,
                                };
                                self.feature_rows(sub, feature, row, rows);
                            }
                        }
                    }
                }
            }
        }
    }

    /// The row of a part's feature with the plane, axis or point it
    /// stands for; an axis system has its axes and planes below it.
    fn feature_rows(
        &self,
        part: &crate::doc::Document,
        feature: FeatureId,
        row: ProductRow,
        rows: &mut Vec<ProductRow>,
    ) {
        let lang = self.holder().lang;
        let data = crate::asm_datum::rows_of(part, feature);
        let own = data.iter().find(|(_, name)| name.is_none()).map(|d| d.0);
        rows.push(ProductRow {
            datum: own,
            ..row.clone()
        });
        for (datum, name) in &data {
            if let Some(name) = name {
                rows.push(ProductRow {
                    depth: row.depth + 1,
                    text: tr(lang, name).to_owned(),
                    datum: Some(*datum),
                    ..row.clone()
                });
            }
        }
    }
}
