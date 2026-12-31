// SPDX-License-Identifier: AGPL-3.0-or-later
//! The words of a failure name a feature that is not in the document yet as
//! it will be named.

use kangal_cmd_base::commands::feature::named_as_to_come;
use kangal_core::body::{face_words, Failure};
use kangal_core::doc::FeatureId;
use kangal_core::naming::{FaceName, Role};

/// The dialog of a new circular pattern named a face of a copy "#0\Side.1
/// (instance 2 of MultiSections.1)", the pattern not being in the document yet;
/// it is named as it will be.
#[test]
fn faces_of_a_feature_to_come_carry_its_name() {
    let mut s = kangal_core::session::Session::new();
    assert!(s.opened(
        include_str!("../../../kangal-core/tests/fixtures/impeller.kpart"),
        None
    ));
    let loft =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "Multi-sections Solid.1")
            .unwrap()
            .id;
    let face = FaceName {
        feature: loft,
        role: Role::Side,
        element: kangal_core::sketch::ElementId(1),
        piece: 0,
        instance: None,
        seen: None,
    }
    .copied(FeatureId(0), 2);
    let failure = Failure {
        key: "err_bool_face",
        detail: Some(face_words(&s.cx.doc, &face)),
    };
    let text = |f: &Failure| f.detail.as_ref().unwrap().text(kangal_core::i18n::Lang::En);
    assert!(text(&failure).starts_with("#0"), "{}", text(&failure));
    let named = named_as_to_come(&s.cx, None, "CircPattern", failure.clone());
    assert!(
        text(&named).starts_with("CircPattern.2\\"),
        "{}",
        text(&named)
    );
    assert!(
        text(&named).contains("Multi-sections Solid.1"),
        "{}",
        text(&named)
    );
    // Redefining, the feature exists and keeps its own name.
    let kept = named_as_to_come(&s.cx, Some(loft), "CircPattern", failure);
    assert!(text(&kept).starts_with("#0"));
}
