// SPDX-License-Identifier: AGPL-3.0-or-later
//! Diagnostics (docs/design/diagnostics.md): failure records in the log,
//! the log filter and the trail. The bug report and the records of a part
//! are tested in `kangal-commands`, where the session can build one.

use super::logger::{self, Filter};
use super::*;
use log::{Level, LevelFilter};

#[test]
fn every_failure_key_has_a_stage_of_its_family() {
    let cases = [
        ("err_formula", Stage::Formula),
        ("err_ref_missing", Stage::References),
        ("err_ref_later", Stage::References),
        ("err_dress_up_edges_lost", Stage::References),
        ("err_fillet_no_body", Stage::References),
        ("err_upstream", Stage::References),
        ("err_sketch_unsolved", Stage::Sketch),
        ("err_open_profile", Stage::Sketch),
        ("err_limit_unreachable", Stage::Limits),
        ("err_bool_result", Stage::Boolean),
        ("err_pocket_empty", Stage::Boolean),
        ("err_stiffener_no_material", Stage::Boolean),
        ("err_shell_all_removed", Stage::Boolean),
        ("err_x3d_none", Stage::Intersection),
        ("err_fillet_fit", Stage::DressUp),
        ("err_chamfer_fit", Stage::DressUp),
        ("err_thread_tap_pitch", Stage::DressUp),
        ("err_pattern_instances", Stage::Pattern),
        ("err_measure_lost", Stage::Measure),
        ("err_revolve_crosses_axis", Stage::Tool),
        ("err_ms_twisted", Stage::Tool),
    ];
    for (key, stage) in cases {
        assert_eq!(Stage::of(key), stage, "{key}");
    }
}

#[test]
fn filters_read_levels_and_targets() {
    let f = Filter::parse("info,kangal_kernel=debug,kangal_core::update=off").unwrap();
    assert!(f.allows("kangal_kernel::boolean", Level::Debug));
    assert!(!f.allows("kangal_kernel::boolean", Level::Trace));
    assert!(f.allows("kangal_core::session", Level::Info));
    assert!(!f.allows("kangal_core::session", Level::Debug));
    assert!(!f.allows("kangal_core::update", Level::Error));
    // A target is a module path: `kangal_kernel` is not a prefix of `kangal_kernels`.
    assert!(!f.allows("kangal_kernels", Level::Debug));
    assert_eq!(f.max(), LevelFilter::Debug);
    assert_eq!(
        f.to_string(),
        "info,kangal_kernel=debug,kangal_core::update=off"
    );
    assert_eq!(Filter::parse(&f.to_string()).unwrap(), f);
    assert_eq!(Filter::parse("").unwrap(), Filter::default());
    assert_eq!(Filter::parse("DEBUG").unwrap().max(), LevelFilter::Debug);
    assert!(Filter::parse("loud").unwrap_err().contains("'loud'"));
    assert!(Filter::parse("=debug").is_err());
}

#[test]
fn a_line_carries_the_message_and_the_pairs() {
    let record = log::Record::builder()
        .level(Level::Warn)
        .target(TARGET)
        .args(format_args!("Pocket.1 failed: no material"))
        .key_values(&[("name", "Pocket.1"), ("inputs", "Sketch.2; Pad.1")])
        .build();
    let line = logger::line(&record);
    assert!(
        line.ends_with(
            "WARN kangal_core::update: Pocket.1 failed: no material name=Pocket.1 inputs=\"Sketch.2; Pad.1\""
        ),
        "{line}"
    );
}

#[test]
fn the_graphics_stack_logs_only_its_errors_below_debug() {
    let warn = Filter::level(LevelFilter::Warn);
    assert!(!warn.allows("wgpu_hal::vulkan::instance", Level::Warn));
    assert!(warn.allows("wgpu_hal::vulkan::instance", Level::Error));
    assert!(!warn.allows("naga", Level::Warn));
    // Not a quiet target, only the same prefix.
    assert!(warn.allows("wgpu_halo", Level::Warn));
    assert!(warn.allows("kangal_core::update", Level::Warn));
    // Debug shows everything; a filter that names the target wins.
    assert!(Filter::level(LevelFilter::Debug).allows("wgpu_hal", Level::Warn));
    let named = Filter::parse("warn,wgpu_hal=warn").unwrap();
    assert!(named.allows("wgpu_hal::vulkan", Level::Warn));
    // The filter still reads as it was given.
    assert_eq!(warn.to_string(), "warn");
}

#[test]
fn the_trail_keeps_the_last_actions_in_order() {
    for i in 0..TRAIL_LEN + 5 {
        breadcrumb(format!("trail_test_{i}"));
    }
    let trail = trail();
    assert_eq!(trail.len(), TRAIL_LEN);
    // Other tests may note actions in between: ours keep their order.
    let ours: Vec<&String> = trail
        .iter()
        .filter(|t| t.starts_with("trail_test_"))
        .collect();
    assert_eq!(
        ours.last().unwrap().as_str(),
        format!("trail_test_{}", TRAIL_LEN + 4)
    );
    assert!(!trail.iter().any(|t| t == "trail_test_0"));
}
