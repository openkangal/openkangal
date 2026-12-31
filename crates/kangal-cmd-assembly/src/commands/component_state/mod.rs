// SPDX-License-Identifier: AGPL-3.0-or-later
//! Component State (`asm_component_state`, docs/design/component-state.md):
//! switches the components chosen off, out of the lists or out of the mass,
//! lets a sub-product's parts count one level up, and takes a mass typed by
//! hand. What the switches do is in `kangal-model/src/component_state.rs`.

mod loading;
mod move_into;

pub use loading::LoadedComponents;
pub use move_into::MoveInto;

use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::product::{
    component_of, is_root_item, view_id, Component, ComponentId, LinkKind, Product, Source,
};

const COMPONENTS: &str = "f_asm_state_components";
const OFF: &str = "f_asm_state_off";
const NOT_LISTED: &str = "f_asm_state_not_listed";
const WEIGHTLESS: &str = "f_asm_state_weightless";
const LIFTED: &str = "f_asm_state_lifted";
const TYPED: &str = "f_asm_state_typed";
const MASS: &str = "f_asm_state_mass";
const COLOUR: &str = "f_asm_state_colour";
const CLEAR: &str = "f_asm_state_clear";

/// The component of the session's product a pick stands for.
fn picked(cx: &Cx, item: &SelItem) -> Option<ComponentId> {
    let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
        return None;
    };
    if is_root_item(*f) {
        return None;
    }
    Some(cx.doc.product()?.component(component_of(*f))?.id)
}

/// The components a selection stands for, each once.
fn chosen(cx: &Cx) -> Vec<ComponentId> {
    let mut out = Vec::new();
    for c in cx.selection.iter().filter_map(|item| picked(cx, item)) {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// A pick again takes the component out.
fn toggle(list: &mut Vec<ComponentId>, c: ComponentId) {
    match list.iter().position(|x| *x == c) {
        Some(i) => {
            list.remove(i);
        }
        None => list.push(c),
    }
}

fn slot(key: &'static str, list: &[ComponentId], active: bool) -> Field {
    Field {
        key,
        value: FieldValue::Slot {
            filled: match list {
                [] => None,
                [one] => Some(Pick::Feature(view_id(*one, 0))),
                several => Some(Pick::Several(several.len())),
            },
            active,
        },
    }
}

fn held(list: &[ComponentId]) -> Vec<SelItem> {
    let item = |c: &ComponentId| SelItem::Feature(view_id(*c, 0));
    list.iter().map(item).collect()
}

/// Does `c` hold components, or a product document?
fn is_product(p: &Product, c: &Component) -> bool {
    match &c.source {
        Source::Component { .. } => true,
        Source::Document(id) => p.link(id).is_some_and(|l| l.kind == LinkKind::Product),
    }
}

/// The switches and the mass of a component as the dialog shows them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shown {
    off: bool,
    not_listed: bool,
    weightless: bool,
    lifted: bool,
    mass: Option<f64>,
    color: Option<[u8; 3]>,
    opacity: Option<u8>,
}

impl Shown {
    fn of(c: &Component) -> Shown {
        Shown {
            off: c.off,
            not_listed: c.not_listed,
            weightless: c.weightless,
            lifted: c.lifted,
            mass: c.typed_mass(),
            color: c.color,
            opacity: c.opacity,
        }
    }
}

/// What the dialog changes; the rest stays as each component has it.
#[derive(Clone, Copy, Debug, Default)]
struct Changes {
    off: Option<bool>,
    not_listed: Option<bool>,
    weightless: Option<bool>,
    lifted: Option<bool>,
    mass: Option<Option<f64>>,
    color: Option<Option<[u8; 3]>>,
    opacity: Option<Option<u8>>,
}

impl Changes {
    fn on(&self, s: Shown) -> Shown {
        Shown {
            off: self.off.unwrap_or(s.off),
            not_listed: self.not_listed.unwrap_or(s.not_listed),
            weightless: self.weightless.unwrap_or(s.weightless),
            lifted: self.lifted.unwrap_or(s.lifted),
            mass: self.mass.unwrap_or(s.mass),
            color: self.color.unwrap_or(s.color),
            opacity: self.opacity.unwrap_or(s.opacity),
        }
    }
}

#[derive(Default)]
pub struct ComponentState {
    components: Vec<ComponentId>,
    /// Of the first component chosen, as it is in the product.
    first: Shown,
    /// All chosen ones hold components.
    products: bool,
    changes: Changes,
}

impl ComponentState {
    pub fn new() -> Self {
        Self::default()
    }

    fn look(&mut self, cx: &Cx) {
        let Some(p) = cx.doc.product() else {
            return;
        };
        self.components.retain(|c| p.component(*c).is_some());
        let mut all = self.components.iter().filter_map(|c| p.component(*c));
        self.products = !self.components.is_empty() && all.clone().all(|c| is_product(p, c));
        self.first = all.next().map(Shown::of).unwrap_or_default();
    }
}

impl Command for ComponentState {
    fn id(&self) -> &'static str {
        "asm_component_state"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_component_state"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn reads_selection(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        self.components = chosen(cx);
        self.look(cx);
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        held(&self.components)
    }

    fn fields(&self) -> Vec<Field> {
        let now = self.changes.on(self.first);
        let flag = |key, on| Field {
            key,
            value: FieldValue::Bool(on),
        };
        let mut out = vec![
            slot(COMPONENTS, &self.components, true),
            flag(OFF, now.off),
            flag(NOT_LISTED, now.not_listed),
            flag(WEIGHTLESS, now.weightless),
        ];
        if self.products {
            out.push(flag(LIFTED, now.lifted));
        }
        out.push(flag(TYPED, now.mass.is_some()));
        if let Some(mass) = now.mass {
            out.push(Field {
                key: MASS,
                value: FieldValue::Number(mass),
            });
        }
        out.push(Field {
            key: COLOUR,
            value: FieldValue::Colour {
                rgb: now.color.unwrap_or(crate::graphics::DEFAULT_FILL),
                default: now.color.is_none(),
                mixed: false,
                can_default: true,
            },
        });
        out.push(Field {
            key: CLEAR,
            value: FieldValue::Integer {
                value: 100 - i64::from(now.opacity.unwrap_or(100)),
                min: 0,
                max: 95,
            },
        });
        out
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        let changes = &mut self.changes;
        match (key, value) {
            (COMPONENTS, FieldValue::Slot { filled: None, .. }) => {
                self.components.clear();
                self.look(cx);
            }
            (OFF, FieldValue::Bool(b)) => changes.off = Some(b),
            (NOT_LISTED, FieldValue::Bool(b)) => changes.not_listed = Some(b),
            (WEIGHTLESS, FieldValue::Bool(b)) => changes.weightless = Some(b),
            (LIFTED, FieldValue::Bool(b)) => changes.lifted = Some(b),
            (TYPED, FieldValue::Bool(b)) => {
                let had = self.first.mass.unwrap_or(0.0);
                changes.mass = Some(b.then_some(had));
            }
            (MASS, FieldValue::Number(kg)) => changes.mass = Some(Some(kg)),
            (COLOUR, FieldValue::Colour { rgb, default, .. }) => {
                changes.color = Some((!default).then_some(rgb));
            }
            (CLEAR, FieldValue::Integer { value, .. }) => {
                let left = 100 - value.clamp(0, 95) as u8;
                changes.opacity = Some((left < 100).then_some(left));
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(c) = picked(cx, item) {
            toggle(&mut self.components, c);
            self.look(cx);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut trial = cx.doc.product().ok_or("err_asm_not_product")?.clone();
        if self.components.is_empty() {
            return Err("err_asm_state_none");
        }
        let mass = self.changes.mass.flatten();
        if mass.is_some_and(|m| !(m.is_finite() && m >= 0.0)) {
            return Err("err_asm_state_mass");
        }
        for id in &self.components {
            let products = (trial.component(*id)).is_some_and(|c| is_product(&trial, c));
            let Some(c) = trial.component_mut(*id) else {
                continue;
            };
            let new = self.changes.on(Shown::of(c));
            c.off = new.off;
            c.not_listed = new.not_listed;
            c.weightless = new.weightless;
            c.lifted = new.lifted && products;
            c.mass = new.mass;
            (c.color, c.opacity) = (new.color, new.opacity);
        }
        if Some(&trial) != cx.doc.product() {
            let resting = |p: &Product| p.constraints.iter().filter(|k| p.rests(k)).count();
            let rest = resting(&trial);
            if rest > cx.doc.product().map_or(0, resting) {
                cx.note = Some(("note_asm_resting", rest.to_string()));
            }
            cx.doc.checkpoint();
            if let Some(p) = cx.doc.product_mut() {
                *p = trial;
            }
        }
        Ok(Flow::Finish)
    }
}
