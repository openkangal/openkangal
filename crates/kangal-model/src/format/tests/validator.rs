// SPDX-License-Identifier: AGPL-3.0-or-later
//! The schema against documents that fit it and that do not.

use super::*;

#[test]
fn the_all_features_document_validates_against_the_schema() {
    let errs = schema_errors(&all_features().to_json_at(None));
    assert!(errs.is_empty(), "{errs:#?}");
}

#[test]
fn the_schema_rejects_what_is_wrong() {
    let good = all_features_json();
    let check = |edit: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        edit(&mut v);
        let errs = schema_errors(&v.to_string());
        assert!(!errs.is_empty(), "the schema accepted a broken file");
    };
    check(&|v| v["version"] = 5.into());
    check(&|v| v["format"] = "other".into());
    check(&|v| {
        v["document"].as_object_mut().unwrap().remove("features");
    });
    check(&|v| v["document"]["features"][0]["kind"] = json!({"Wheel": 1}));
    check(&|v| v["document"]["features"][0]["hidden"] = "no".into());
    check(&|v| v["document"]["features"][0]["kind"]["Plane"]["origin"] = json!([0, 0]));
    // Unknown members are allowed.
    let mut v = good.clone();
    v["x-vendor"] = json!({"a": 1});
    v["document"]["features"][0]["x-note"] = "hello".into();
    assert!(schema_errors(&v.to_string()).is_empty());
}
