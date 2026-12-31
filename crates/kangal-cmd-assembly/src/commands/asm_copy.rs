// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copy with Constraints (docs/design/quick-joining.md): the components
//! selected are copied with what holds them; each element outside them is
//! asked once.

use super::asm_pick::{choose, choose_stored, refusal_of, Chosen, Picked};
use super::kept_rows;
use crate::asm_constraint::{refresh, update, ElementRef};
use crate::asm_copy::{copy_with, partners, takes_place, Partner};
use crate::asm_flexible::AsBuilt;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::product::{component_of, constraint_item, is_root_item, view_id, ComponentId, Product};
use glam::DVec3;
use kangal_kernel::transform::Transform;

const COMPONENTS: &str = "f_asm_copy_components";
const PARTNERS: &str = "f_asm_copy_partners";
const SAME: &str = "f_asm_copy_same";
const AGAIN: &str = "f_asm_copy_again";
const AT_ONCE: &str = "f_asm_update_now";

/// One element outside the components and what takes its place.
struct Asked {
    partner: Partner,
    name: String,
    new: Option<Chosen>,
}

pub struct CopyWithConstraints {
    components: Vec<ComponentId>,
    asked: Vec<Asked>,
    /// The row the next pick answers; none: a pick is a component.
    row: Option<usize>,
    again: bool,
    at_once: bool,
    refused: Option<&'static str>,
}

impl Default for CopyWithConstraints {
    fn default() -> Self {
        CopyWithConstraints {
            components: Vec::new(),
            asked: Vec::new(),
            row: None,
            again: false,
            at_once: true,
            refused: None,
        }
    }
}

/// What the row of a partner says: its component and the constraints on it.
fn named(p: &Product, partner: &Partner) -> String {
    let of = p.component(partner.element.component);
    let of = of.map_or_else(String::new, |c| c.instance.clone());
    let on = partner
        .constraints
        .iter()
        .filter_map(|id| p.constraint(*id));
    let on: Vec<&str> = on.map(|k| k.name.as_str()).collect();
    format!("{of} ({})", on.join(", "))
}

impl CopyWithConstraints {
    /// Reads the partners of the components again.
    fn look(&mut self, cx: &Cx) {
        let Some(p) = cx.doc.product() else { return };
        self.asked = partners(p, &self.components)
            .into_iter()
            .map(|partner| Asked {
                name: named(p, &partner),
                partner,
                new: None,
            })
            .collect();
        self.row = (!self.asked.is_empty()).then_some(0);
    }

    fn add(&mut self, cx: &Cx, item: &SelItem) -> bool {
        let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
            return false;
        };
        let c = component_of(*f);
        let there = cx.doc.product().is_some_and(|p| p.component(c).is_some());
        if is_root_item(*f) || !there {
            return false;
        }
        match self.components.iter().position(|k| *k == c) {
            Some(at) => drop(self.components.remove(at)),
            None => self.components.push(c),
        }
        true
    }

    /// The pick answers the row chosen, and the next one waits.
    fn answer(&mut self, cx: &Cx, picked: Picked) {
        let Some(row) = self.row else { return };
        let checked = picked.and_then(|(chosen, _)| {
            let p = cx.doc.product().ok_or("err_asm_not_product")?;
            let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
            let at = |e: &ElementRef| built.element(e);
            takes_place(p, &self.asked[row].partner, &chosen.reference, &at)?;
            Ok(chosen)
        });
        match checked {
            Ok(chosen) => {
                self.asked[row].new = Some(chosen);
                self.next(row);
            }
            Err(key) => self.refused = Some(key),
        }
    }

    fn next(&mut self, row: usize) {
        self.row = Some((row + 1).min(self.asked.len().saturating_sub(1)));
    }

    /// How far the first element answered is from the one it replaces: the
    /// copy starts there, so that Update has little left to do.
    fn motion(&self, cx: &Cx) -> Transform {
        let shift = AsBuilt::of(cx).and_then(|built| {
            self.asked.iter().find_map(|a| {
                let to = a.new.as_ref()?.element.as_ref()?;
                let from = built.element(&a.partner.element)?;
                Some(place(to) - place(&from))
            })
        });
        Transform::translation(shift.unwrap_or(DVec3::ZERO))
    }
}

/// A point of `e`.
fn place(e: &crate::asm_constraint::Element) -> DVec3 {
    use crate::asm_constraint::Element as E;
    match *e {
        E::Point(p) => p,
        E::Line { origin, .. }
        | E::Plane { origin, .. }
        | E::Cylinder { origin, .. }
        | E::Frame { origin, .. } => origin,
        E::Sphere { center, .. } => center,
        E::Cone { tip, .. } => tip,
    }
}

impl Command for CopyWithConstraints {
    fn id(&self) -> &'static str {
        "asm_copy_constraints"
    }

    fn prompt(&self) -> &'static str {
        match (self.components.is_empty(), self.row) {
            (true, _) | (_, None) => "prompt_asm_copy_components",
            _ => "prompt_asm_copy_partner",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.row {
                Some(_) => SelFilter::AsmElement,
                None => SelFilter::Component,
            }),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let of = |c: &ComponentId| SelItem::Feature(view_id(*c, 0));
        self.components.iter().map(of).collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        // What is selected comes as picks (`Session::run`).
        kept_rows::recall(cx, self, &[AGAIN, AT_ONCE]);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        vec![
            row(
                COMPONENTS,
                FieldValue::Slot {
                    filled: match self.components[..] {
                        [] => None,
                        [c] => Some(Pick::Feature(view_id(c, 0))),
                        ref more => Some(Pick::Several(more.len())),
                    },
                    active: self.row.is_none(),
                },
            ),
            row(
                PARTNERS,
                FieldValue::List {
                    rows: self.asked.len(),
                    selected: self.row,
                },
            ),
            row(
                SAME,
                FieldValue::Button {
                    enabled: self.row.is_some(),
                },
            ),
            row(AGAIN, FieldValue::Bool(self.again)),
            row(AT_ONCE, FieldValue::Bool(self.at_once)),
        ]
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != PARTNERS {
            return Vec::new();
        }
        let of = |a: &Asked| ListRow {
            key: match a.new {
                Some(_) => "asm_copy_to",
                None => "asm_copy_kept",
            },
            items: (a.new.iter())
                .map(|c| Pick::Feature(view_id(c.reference.component, 0)))
                .collect(),
            text: a.new.is_none().then(|| a.name.clone()),
        };
        self.asked.iter().map(of).collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == PARTNERS {
            self.row = row.filter(|r| *r < self.asked.len());
        }
    }

    fn set_field_in(&mut self, _cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (COMPONENTS, FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.components.clear();
                    self.asked.clear();
                }
                self.row = None;
            }
            (AGAIN, FieldValue::Bool(on)) => self.again = on,
            (AT_ONCE, FieldValue::Bool(on)) => self.at_once = on,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        if self.row.is_some() {
            self.answer(cx, choose(cx, item));
        } else if self.add(cx, item) {
            self.look(cx);
            // More components may follow: the list is answered when it is
            // clicked or Enter is pressed.
            self.row = None;
        }
        Flow::Continue
    }

    fn pick_element(&mut self, cx: &mut Cx, element: &ElementRef) -> bool {
        if self.row.is_none() {
            return false;
        }
        self.refused = None;
        self.answer(cx, choose_stored(cx, element));
        true
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn refusal(&self, cx: &Cx, item: &SelItem) -> Option<&'static str> {
        match self.row {
            Some(_) => refusal_of(cx, item),
            None => Some("err_asm_mi_component"),
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if let (SAME, Some(row)) = (key, self.row) {
            self.asked[row].new = None;
            self.next(row);
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.components.is_empty() {
            return Err("err_asm_mi_component");
        }
        let motion = self.motion(cx);
        let mut trial = cx.doc.product().ok_or("err_asm_not_product")?.clone();
        let partner = |e: &ElementRef| {
            let asked = self.asked.iter().find(|a| a.partner.element == *e);
            let new = asked.and_then(|a| a.new.as_ref());
            new.map_or_else(|| e.clone(), |c| c.reference.clone())
        };
        let made = copy_with(&mut trial, &self.components, &partner, &motion)
            .ok_or("err_asm_mi_component")?;
        cx.doc.checkpoint();
        if let Some(p) = cx.doc.product_mut() {
            *p = trial;
        }
        // A value a formula gives is given by the same formula in the copy.
        for (old, new) in &made.constraints {
            let k = cx.doc.product().and_then(|p| p.constraint(*old));
            let Some((path, ..)) = k.and_then(|k| k.param()) else {
                continue;
            };
            let of = |id| crate::params::ParamRef::feature(constraint_item(id), path);
            if let Some(text) = cx.doc.formula_of(&of(*old)) {
                // A formula that cannot be read any more stays behind: the
                // copy keeps the value.
                let _ = cx.doc.set_formula(&of(*new), &text);
            }
        }
        refresh(cx);
        kept_rows::remember(cx, self, &[AGAIN, AT_ONCE]);
        let copies = made.components.iter();
        let tops: Vec<ComponentId> = copies
            .filter(|(o, _)| self.components.contains(o))
            .map(|(_, n)| *n)
            .collect();
        cx.note = Some(if self.asked.iter().any(|a| a.new.is_some()) {
            ("note_asm_instances_made", tops.len().to_string())
        } else {
            ("note_asm_copy_same", tops.len().to_string())
        });
        if self.at_once {
            let note = cx.note.take();
            let _ = update(cx);
            cx.note = cx.note.take().or(note);
        }
        let of = |c: &ComponentId| SelItem::Feature(view_id(*c, 0));
        cx.selection = tops.iter().map(of).collect();
        Ok(Flow::Finish)
    }

    fn go_on(&mut self, cx: &mut Cx) -> bool {
        if self.again {
            self.look(cx);
        }
        self.again
    }
}
