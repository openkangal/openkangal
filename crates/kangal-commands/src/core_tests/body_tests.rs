// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `body` that need the built-in modules (a command or a
//! text); the others are with the code.

use crate::body::*;
use crate::doc::{Document, FeatureId};
use crate::i18n::Lang;
use crate::naming::FaceName;
use glam::DVec3;
use kangal_kernel::boolean::{BooleanError, Operand};

/// A tool touching the body along a line inside faces that both stay is refused
/// naming both faces; a failure on faces with no names (an Up to next probe's)
/// shows no empty "()".
#[test]
fn touching_names_both_faces_and_unnamed_faces_leave_no_brackets() {
    use crate::naming::Role;
    let mut doc = Document::new();
    let pad = doc.add("Pad", crate::doc::FeatureKind::Body);
    let hole = doc.add("Hole", crate::doc::FeatureKind::Body);
    let block = |f: FeatureId| {
        let solid = kangal_kernel::primitive::make_box(
            &kangal_kernel::geom::Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap(),
            1.0,
            1.0,
            1.0,
        )
        .unwrap();
        let n = solid.faces.len();
        let names = (0..n)
            .map(|i| FaceName {
                feature: f,
                role: Role::Side,
                element: crate::sketch::ElementId(i as u32 + 1),
                piece: 0,
                instance: None,
                seen: None,
            })
            .collect();
        Body::new(solid, names)
    };
    let (a, b) = (block(pad), block(hole));
    let f = failure(&doc, &BooleanError::Touching { a: 1, b: 2 }, &a, &b);
    assert_eq!(f.key, "err_bool_touch");
    let text = f.text(Lang::En);
    assert!(
        text.contains(r"Pad.1\Side.2") && text.contains(r"Hole.1\Side.3"),
        "{text}"
    );
    let probe = Body::new(a.solid.clone(), Vec::new());
    let e = BooleanError::Classification {
        face: kangal_kernel::boolean::FaceRef {
            operand: Operand::A,
            face: 0,
        },
        what: "inconsistent classification (an intersection was missed)",
    };
    let f = failure(&doc, &e, &probe, &b);
    assert_eq!(f.text(Lang::En), "This face could not be cut or placed");
}
