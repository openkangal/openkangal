// SPDX-License-Identifier: AGPL-3.0-or-later
//! What changed since a study was computed is found between two lists,
//! whatever the study is (`kangal_core::analysis_made_of`; it takes the texts).

use crate::analysis::{ItemId, MadeKind, MadeOf};
use crate::analysis_made_of::between;
use crate::i18n::Lang;

fn thing(what: MadeKind, item: Option<ItemId>, name: &str, print: &str, value: &str) -> MadeOf {
    MadeOf {
        what,
        item,
        name: name.into(),
        print: print.into(),
        value: value.into(),
    }
}

fn found(then: &[MadeOf], now: &[MadeOf]) -> Vec<(MadeKind, Option<ItemId>)> {
    let all = between(then, now, Lang::En);
    all.into_iter().map(|c| (c.what, c.item)).collect()
}

#[test]
fn only_what_is_another_now_is_named() {
    let then = [
        thing(MadeKind::Geometry, None, "Bracket", "a", ""),
        thing(MadeKind::Material, None, "Bracket", "b", "Steel"),
        thing(MadeKind::Load, Some(7), "Pressure.1", "c", "1 MPa"),
        thing(MadeKind::Load, Some(8), "Pressure.2", "d", "1 MPa"),
        thing(MadeKind::Restraint, Some(9), "Clamp.1", "e", "Clamp"),
    ];
    assert_eq!(found(&then, &then), []);
    let mut now = then.to_vec();
    // A new name is no change.
    now[0].name = "Holder".into();
    assert_eq!(found(&then, &now), []);
    now[2] = thing(MadeKind::Load, Some(7), "Pressure.1", "x", "2 MPa");
    now[3].item = Some(12);
    now.pop();
    let expected = [
        (MadeKind::Load, Some(7)),
        (MadeKind::Load, Some(12)),
        (MadeKind::Load, Some(8)),
        (MadeKind::Restraint, Some(9)),
    ];
    assert_eq!(found(&then, &now), expected);
}

/// The material and mesh of a body come and go with it.
#[test]
fn a_new_body_is_said_once() {
    let body = |what| thing(what, Some(3), "Flange.2", "a", "");
    let now = [MadeKind::Geometry, MadeKind::Material, MadeKind::Mesh].map(body);
    assert_eq!(found(&[], &now), [(MadeKind::Geometry, Some(3))]);
}
