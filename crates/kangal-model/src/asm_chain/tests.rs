// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the chain behind a gap of a product (asm_chain/).

use super::*;
use crate::asm_constraint::{ConstraintKind, Orientation};
use crate::asm_datum::{Data, Datum};
use crate::asm_flexible::{Inner, Paths};
use crate::doc::FeatureId;
use crate::product::{part_id, Link, LinkKind, Placement};

fn link(id: &str) -> Link {
    Link {
        id: id.into(),
        kind: LinkKind::Part,
        name: id.into(),
        part_number: None,
        path: None,
        revision: None,
        extra: Default::default(),
    }
}

fn plane(c: ComponentId, feature: u64) -> ElementRef {
    ElementRef {
        component: c,
        path: Vec::new(),
        name: Datum::feature(FeatureId(feature)).into(),
    }
}

/// A plate held in space and a block 15 above it, with the plane 2 of the block 20
/// above its own plane 1.
struct Stack {
    product: Product,
    data: Data,
    offset: ConstraintId,
    parts: [ComponentId; 2],
}

fn stack() -> Stack {
    let mut p = Product::new();
    let plate = p.insert_document(None, link("Plate"), Placement::IDENTITY);
    let at = Placement::translation(DVec3::Z * 15.0);
    let block = p.insert_document(None, link("Block"), at);
    let (plate, block) = (plate.unwrap(), block.unwrap());
    p.add_constraint(
        ConstraintKind::Fix {
            component: plate,
            at: None,
        },
        Vec::new(),
    );
    let offset = ConstraintKind::Offset {
        distance: 15.0,
        orientation: Orientation::Same,
    };
    let offset = p.add_constraint(offset, vec![plane(plate, 1), plane(block, 1)]);
    let up = |z: f64| Element::Plane {
        origin: DVec3::Z * z,
        normal: DVec3::Z,
    };
    let data = vec![
        (part_id(plate, 0), Datum::feature(FeatureId(1)), up(0.0)),
        (part_id(block, 0), Datum::feature(FeatureId(1)), up(15.0)),
        (part_id(block, 0), Datum::feature(FeatureId(2)), up(35.0)),
    ];
    Stack {
        product: p,
        data,
        offset,
        parts: [plate, block],
    }
}

/// The chain from the plate to the top of the block, after `change` of the product.
fn chain(s: &Stack, changed: &[Changed]) -> Result<SpaceChain, Refused> {
    let (paths, inner) = (Paths::default(), Inner::default());
    let [from, to] = [plane(s.parts[0], 1), plane(s.parts[1], 2)];
    let built = AsBuilt {
        placed: &s.product,
        shapes: &[],
        paths: &paths,
        inner: &inner,
        data: &s.data,
        changed: &[],
        threads: &Vec::new(),
    };
    let asked = Asked {
        product: &s.product,
        built,
        owner: None,
        from: &from,
        to: &to,
        way: Some(DVec3::Z),
    };
    SpaceChain::new(&asked, changed)
}

#[test]
fn an_offset_and_a_height_make_a_gap() {
    let s = stack();
    let up = |z: f64| {
        let top = Element::Plane {
            origin: DVec3::Z * z,
            normal: DVec3::Z,
        };
        vec![(plane(s.parts[1], 2), top)]
    };
    let changed = [
        Changed {
            step: 0.1,
            what: What::Value(s.offset),
        },
        Changed {
            step: 0.2,
            what: What::Elements([up(34.8), up(35.2)]),
        },
    ];
    let c = chain(&s, &changed).unwrap();
    assert!((c.value() - 35.0).abs() < 1e-9, "{}", c.value());
    for slope in c.slopes() {
        assert!((slope - 1.0).abs() < 1e-9, "{:?}", c.slopes());
    }
    let off = c.solved(&[0.1, -0.2]).unwrap();
    assert!((off - 34.9).abs() < 1e-9, "{off}");
    assert_eq!(c.joints().count(), 0);
    assert_eq!(c.play(&[(-0.1, 0.1); 2]), Ok([0.0; 2]));
}

#[test]
fn a_block_nothing_holds_is_named() {
    let mut s = stack();
    s.product.constraint_mut(s.offset).unwrap().active = false;
    let why = chain(&s, &[]).err();
    assert_eq!(why, Some(Refused::Free(s.parts[1])));
}
