// SPDX-License-Identifier: AGPL-3.0-or-later
//! Picking an element of a component (docs/design/assembly.md
//! "Constraints", "What a click takes"): what the boxes of the constraint
//! dialogs, Snap and Smart Move hold, why a click is refused, and which of
//! the elements under the cursor a box would rather have.

use crate::asm_constraint::{element_of_item, is_corner, suits, AngleMode, ConstraintKind};
use crate::asm_constraint::{Element, ElementRef, Orientation};
use crate::asm_flexible::AsBuilt;
use crate::command::{Cx, FieldValue, Pick, SelItem};
use crate::naming::SubRef;
use crate::product::ComponentId;
use glam::DVec3;

/// One element picked: the item (for the box), its reference and what it
/// is. `element` is `None` for one read from a stored constraint that no
/// longer resolves (Reconnect replaces it).
#[derive(Clone, Debug)]
pub struct Chosen {
    pub item: SelItem,
    pub reference: ElementRef,
    pub element: Option<Element>,
}

impl Chosen {
    pub fn is_plane(&self) -> bool {
        matches!(self.element, Some(Element::Plane { .. }))
    }
}

/// An element picked and the component just below the active product it
/// belongs to; or why it is none.
pub type Picked = Result<(Chosen, ComponentId), &'static str>;

/// `item` as an element of a component below the active product, with the
/// component just below that product it belongs to; or why it is none.
pub fn choose(cx: &Cx, item: &SelItem) -> Picked {
    let p = cx.doc.product().ok_or("err_asm_not_product")?;
    let (reference, element) = element_of_item(p, &cx.build.shapes, &cx.constraints.paths, item)
        .ok_or_else(|| refused_item(item))?;
    // Only the components below the active product take part, each through
    // the one just below it that holds it.
    let child = p
        .child_in(cx.constraints.active, p.seat(&reference))
        .ok_or("err_asm_outside_active")?;
    Ok((
        Chosen {
            item: item.clone(),
            reference,
            element: Some(element),
        },
        child,
    ))
}

/// Element `reference` picked by its name (a plane or an axis of a part,
/// from the tree).
pub fn choose_stored(cx: &Cx, reference: &ElementRef) -> Picked {
    let p = cx.doc.product().ok_or("err_asm_not_product")?;
    let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
    let element = built.element(reference).ok_or("err_asm_pick_element")?;
    let child = p
        .child_in(cx.constraints.active, p.seat(reference))
        .ok_or("err_asm_outside_active")?;
    Ok((
        Chosen {
            item: built.item_of(reference),
            reference: reference.clone(),
            element: Some(element),
        },
        child,
    ))
}

/// Why `item` is no element of a component at all.
pub(super) fn refused_item(item: &SelItem) -> &'static str {
    match item {
        SelItem::Sub { .. } => "err_asm_element_shape",
        _ => "err_asm_pick_element",
    }
}

/// Why a click on `item` is refused by an element box; `None` for what is
/// passed over in silence: the vertex where a full circle starts is nothing
/// the user made or sees ([`is_corner`]), so there is nothing to explain.
pub fn refusal_of(cx: &Cx, item: &SelItem) -> Option<&'static str> {
    if let SelItem::Sub { feature, name } = item {
        let shape = cx.build.shapes.iter().find(|s| s.feature == *feature);
        if let Some(shape) = shape {
            if let Ok(SubRef::Vertex(v)) = shape.resolve(name) {
                if !is_corner(shape, v) {
                    return None;
                }
            }
        }
    }
    Some(refused_item(item))
}

/// The component just below the active product that holds `c`.
pub fn child_of(cx: &Cx, c: &Chosen) -> Option<ComponentId> {
    let p = cx.doc.product()?;
    p.child_in(cx.constraints.active, p.seat(&c.reference))
}

/// The value of a box holding `chosen`.
pub fn slot(chosen: Option<&Chosen>, active: bool) -> FieldValue {
    FieldValue::Slot {
        filled: chosen.map(|c| match &c.item {
            SelItem::Sub { feature, .. } | SelItem::Feature(feature) => Pick::Feature(*feature),
            _ => Pick::Several(1),
        }),
        active,
    }
}

/// Whether a constraint of `kind` can relate `element` to anything at
/// all: tried with one element of each sort (a cylinder with its own
/// radius). Its reason when it cannot.
pub fn can_suit(kind: &ConstraintKind, element: &Element) -> Result<(), &'static str> {
    let radius = match *element {
        Element::Cylinder { radius, .. } | Element::Sphere { radius, .. } => radius,
        _ => 1.0,
    };
    let (origin, dir) = (DVec3::ZERO, DVec3::Z);
    let samples = [
        Element::Plane {
            origin,
            normal: dir,
        },
        Element::Line { origin, dir },
        Element::Point(origin),
        Element::Cylinder {
            origin,
            dir,
            radius,
        },
        Element::Sphere {
            center: origin,
            radius,
        },
        // Cones and frames go with their like.
        *element,
    ];
    let mut why = None;
    for other in &samples {
        match suits(kind, element, other) {
            Ok(()) => return Ok(()),
            Err(key) => why = why.or(Some(key)),
        }
    }
    Err(why.unwrap_or("err_asm_pick_element"))
}

/// The kinds Quick Constraint, Snap and Smart Move choose among: an
/// element none of them can use is refused.
pub fn can_suit_any(element: &Element) -> Result<(), &'static str> {
    let kinds = [
        ConstraintKind::Coincidence {
            orientation: Orientation::Undefined,
        },
        ConstraintKind::Contact,
        ConstraintKind::Angle {
            mode: AngleMode::Parallel,
            angle: 0.0,
            sector: 0,
        },
    ];
    kinds
        .iter()
        .find_map(|k| can_suit(k, element).ok())
        .ok_or("err_asm_pick_element")
}
