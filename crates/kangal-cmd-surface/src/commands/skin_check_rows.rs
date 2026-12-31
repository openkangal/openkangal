// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the checks of finished skins: their settings and what they
//! found (docs/design/judge-skins.md).

use super::skin_check_read::Found;
use super::surface_analysis::AnalysisCommand;
use crate::command::{number_text, Field, FieldValue, Unit};
use crate::skin_check::{LightKind, SkinRule};
use crate::surface_check::{CheckKind, SurfaceCheck};
use kangal_kernel::judge::rules::{Rule, Verdict};

/// The rows of a rule: its switch, its limit, its worst value, its faults.
fn keys(rule: SkinRule) -> [&'static str; 4] {
    match rule {
        SkinRule::Gap => [
            "f_sk_gap",
            "f_sk_gap_limit",
            "f_sk_gap_worst",
            "f_sk_gap_faults",
        ],
        SkinRule::Angle => [
            "f_sk_angle",
            "f_sk_angle_limit",
            "f_sk_angle_worst",
            "f_sk_angle_faults",
        ],
        SkinRule::Jump => [
            "f_sk_jump",
            "f_sk_jump_limit",
            "f_sk_jump_worst",
            "f_sk_jump_faults",
        ],
        SkinRule::OpenEdges => [
            "f_sk_open",
            "f_sk_open_limit",
            "f_sk_open_worst",
            "f_sk_open_faults",
        ],
        SkinRule::ShortEdge => [
            "f_sk_short",
            "f_sk_short_limit",
            "f_sk_short_worst",
            "f_sk_short_faults",
        ],
        SkinRule::NarrowFace => [
            "f_sk_narrow",
            "f_sk_narrow_limit",
            "f_sk_narrow_worst",
            "f_sk_narrow_faults",
        ],
        SkinRule::LeastRadius => [
            "f_sk_radius",
            "f_sk_radius_limit",
            "f_sk_radius_worst",
            "f_sk_radius_faults",
        ],
        SkinRule::InnerLines => [
            "f_sk_lines",
            "f_sk_lines_limit",
            "f_sk_lines_worst",
            "f_sk_lines_faults",
        ],
        SkinRule::Degree => [
            "f_sk_degree",
            "f_sk_degree_limit",
            "f_sk_degree_worst",
            "f_sk_degree_faults",
        ],
    }
}

fn whole(value: f64, min: i64, max: i64) -> FieldValue {
    FieldValue::Integer {
        value: value.round() as i64,
        min,
        max,
    }
}

/// The row a limit is typed in.
fn limit_value(rule: SkinRule, limit: f64) -> FieldValue {
    match rule {
        SkinRule::Angle => FieldValue::Angle(limit),
        SkinRule::Jump => FieldValue::Number(100.0 * limit),
        SkinRule::OpenEdges | SkinRule::InnerLines | SkinRule::Degree => whole(limit, 0, 10_000),
        _ => FieldValue::Length(limit),
    }
}

/// A value of a rule beside its place.
pub(super) fn value_text(rule: Rule, value: f64) -> String {
    match rule {
        Rule::Angle => format!("{} deg", number_text(value.to_degrees(), 3)),
        Rule::Jump => format!("{} %", number_text(100.0 * value, 1)),
        Rule::Open | Rule::Lines | Rule::Degree => number_text(value, 0),
        _ => format!("{} mm", number_text(value, 4)),
    }
}

/// What is typed.
pub(super) fn setting_rows(x: &SurfaceCheck, rows: &mut Vec<Field>) {
    let s = &x.skin;
    let mut row = |key, value| rows.push(Field { key, value });
    match x.kind {
        CheckKind::Distance => {
            row("f_sk_allowed", FieldValue::Length(s.allowed));
            row("f_sk_reach", FieldValue::Length(s.reach));
            row("f_sk_both_ways", FieldValue::Bool(s.both_ways));
            row("f_sk_spikes", FieldValue::Number(s.spike_scale));
        }
        CheckKind::Light => {
            let kind = FieldValue::Choice {
                options: LightKind::LABELS,
                selected: s.light as usize,
            };
            row("f_sk_light", kind);
            if s.light == LightKind::Isophotes {
                row("f_sk_step_angle", FieldValue::Angle(s.step_angle));
            } else {
                row("f_sk_spacing", FieldValue::Length(s.spacing));
                row("f_sk_count", whole(s.count.into(), 1, 100));
            }
        }
        CheckKind::Cuts => {
            row("f_sk_spacing", FieldValue::Length(s.spacing));
            row("f_sk_count", whole(s.count.into(), 1, 100));
            row("f_sk_offset", FieldValue::Length(s.offset));
            row("f_sk_bend_scale", FieldValue::Number(s.bend_scale));
            row("f_an_comb_density", whole(x.comb_density.into(), 2, 1000));
        }
        CheckKind::Heights => row("f_sk_spacing", FieldValue::Length(s.spacing)),
        // Its rules stand beside what they found.
        _ => {}
    }
}

fn verdict_of(all: &[Verdict]) -> &'static str {
    if all.iter().any(|v| !v.faults.is_empty()) {
        "sk_failed"
    } else if all.is_empty() {
        "an_none"
    } else if all.iter().any(|v| !v.passed()) {
        "sk_unread"
    } else {
        "sk_passed"
    }
}

/// What was found.
pub(super) fn read_rows(x: &SurfaceCheck, found: &Found, fault: usize, rows: &mut Vec<Field>) {
    let mut row = |key, value| rows.push(Field { key, value });
    let long = |v: Option<f64>| AnalysisCommand::reading(v, Unit::Length);
    if let Some(key) = found.refusal {
        row("f_sk_refused", FieldValue::Info(key));
    }
    match x.kind {
        CheckKind::Distance => {
            let told = found.told.unwrap_or_default();
            row("f_sk_least", long(told.least));
            row("f_sk_most", long(told.most));
            row("f_sk_largest", long(told.largest));
            row("f_sk_bound", long(told.largest.map(|_| told.bound)));
            if told.beyond > 0.0 {
                row(
                    "f_sk_beyond",
                    FieldValue::Count(told.beyond.ceil() as usize),
                );
            }
            let verdict = match told.largest {
                None => "an_none",
                Some(l) if l > x.skin.allowed => "sk_failed",
                Some(_) if told.bound > x.skin.allowed || told.beyond > 0.0 => "sk_unread",
                Some(_) => "sk_passed",
            };
            row("f_sk_verdict", FieldValue::Info(verdict));
        }
        CheckKind::Light | CheckKind::Heights => {
            row("f_sk_light_lines", FieldValue::Count(found.lines))
        }
        CheckKind::Cuts => {
            row("f_sk_cuts", FieldValue::Count(found.lines));
            row("f_an_min_radius", long(found.radius));
        }
        CheckKind::List => {
            for rule in SkinRule::ALL {
                let [on, limit, worst, faults] = keys(rule);
                let typed = x.skin.limit_of(rule);
                row(on, FieldValue::Bool(typed.is_some()));
                let Some(typed) = typed else { continue };
                row(limit, limit_value(rule, typed));
                let Some(v) = found.verdicts.iter().find(|v| v.rule == rule.kernel()) else {
                    continue;
                };
                let value = match (rule, v.worst) {
                    (_, None) => FieldValue::Info("an_none"),
                    (SkinRule::Angle, w) => AnalysisCommand::reading(w, Unit::Angle),
                    // Up, so that a value over its limit never looks like it.
                    (SkinRule::Jump, Some(w)) => FieldValue::Count((100.0 * w).ceil() as usize),
                    (SkinRule::OpenEdges | SkinRule::InnerLines | SkinRule::Degree, Some(w)) => {
                        FieldValue::Count(w as usize)
                    }
                    (_, w) => long(w),
                };
                row(worst, value);
                if !v.faults.is_empty() {
                    row(faults, FieldValue::Count(v.faults.len()));
                }
            }
            let unread: usize = found.verdicts.iter().map(|v| v.unread).sum();
            if unread > 0 {
                row("f_sk_unread", FieldValue::Count(unread));
            }
            row(
                "f_sk_verdict",
                FieldValue::Info(verdict_of(&found.verdicts)),
            );
            if !found.faults.is_empty() {
                let last = found.faults.len() as i64;
                row("f_sk_fault", whole((fault + 1) as f64, 1, last));
            }
        }
        _ => {}
    }
}

/// Takes a typed value; one that makes no sense is left out.
pub(super) fn set(x: &mut SurfaceCheck, key: &str, value: &FieldValue) {
    let s = &mut x.skin;
    match (key, value) {
        ("f_sk_allowed", FieldValue::Length(v)) if v.is_finite() && *v >= 0.0 => s.allowed = *v,
        ("f_sk_reach", FieldValue::Length(v)) if v.is_finite() && *v > 0.0 => s.reach = *v,
        ("f_sk_both_ways", FieldValue::Bool(on)) => s.both_ways = *on,
        ("f_sk_spikes", FieldValue::Number(v)) if v.is_finite() && *v >= 0.0 => s.spike_scale = *v,
        ("f_sk_light", FieldValue::Choice { selected, .. }) => {
            s.light = LightKind::ALL[(*selected).min(LightKind::ALL.len() - 1)];
        }
        ("f_sk_step_angle", FieldValue::Angle(v)) if v.is_finite() => {
            s.step_angle = v.abs().clamp(1f64.to_radians(), 90f64.to_radians());
        }
        ("f_sk_spacing", FieldValue::Length(v)) if v.is_finite() && *v > 0.0 => s.spacing = *v,
        ("f_sk_count", FieldValue::Integer { value, .. }) => {
            s.count = (*value).clamp(1, 100) as u32;
        }
        ("f_sk_offset", FieldValue::Length(v)) if v.is_finite() => s.offset = *v,
        ("f_sk_bend_scale", FieldValue::Number(v)) if v.is_finite() && *v >= 0.0 => {
            s.bend_scale = *v;
        }
        ("f_an_comb_density", FieldValue::Integer { value, .. }) => {
            x.comb_density = (*value).clamp(2, 1000) as u32;
        }
        _ => {
            for rule in SkinRule::ALL {
                let [on, limit, ..] = keys(rule);
                let typed = match value {
                    FieldValue::Bool(true) if key == on => {
                        Some(s.limit_of(rule).unwrap_or(rule.preset().0))
                    }
                    FieldValue::Bool(false) if key == on => None,
                    FieldValue::Length(v) | FieldValue::Angle(v) if key == limit => Some(*v),
                    FieldValue::Number(v) if key == limit => Some(*v / 100.0),
                    FieldValue::Integer { value, .. } if key == limit => Some(*value as f64),
                    _ => continue,
                };
                if typed.is_none_or(|v| v.is_finite() && v >= 0.0) {
                    s.set_limit(rule, typed);
                }
            }
        }
    }
}
