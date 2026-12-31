// SPDX-License-Identifier: AGPL-3.0-or-later
//! Diagnostics (docs/design/diagnostics.md): what a front end, an agent or
//! a developer learns when a feature fails or an update is slow.
//!
//! - [`logger`]: the one backend of the `log` facade (filter from
//!   `OPENKANGAL_LOG`, stderr, file, ring, test capture).
//! - Failure records: every feature that starts failing in an update is
//!   logged once as a structured warning ([`FailureRecord`], target
//!   `kangal_core::update`) with its stage and its inputs by topological name.
//! - Timings: the update measures every feature ([`UpdateTimings`] in
//!   `Build::timings`); a step over [`SLOW_MS`] is a warning, an update over
//!   it an info line with the slowest features. Opening a file is timed
//!   (parse, load with its update).
//! - [`report`]: the bug report bundle (a zip of the part, the journal, the
//!   log's end and this module's records).
//!
//! Nothing here changes a result: the records are read from the finished
//! `Build`.

pub mod logger;
pub mod report;
pub mod zip;

pub use kangal_model::timings::{FeatureTime, Stopwatch, UpdateTimings};

use crate::build::Build;
use crate::doc::{Document, FeatureId};
use serde_json::{json, Value};
use std::sync::Mutex;

/// The log target of update records (failures, slow steps, timings).
pub const TARGET: &str = "kangal_core::update";

/// A step or an update slower than this (milliseconds) is logged.
pub const SLOW_MS: f64 = 1000.0;

/// How many of the slowest features `get_state` and the logs name.
pub const SLOWEST: usize = 5;

/// Where in the update a feature failed, read from its failure key (one
/// table for every kind, so a new message is classed with its family).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// A parameter formula that drives it does not evaluate.
    Formula,
    /// An input it names is gone, lost its element or is of the wrong kind
    /// (topological names that no longer resolve, a deleted sketch, no body).
    References,
    /// Its sketch: unsolved constraints, no or an open profile.
    Sketch,
    /// An up-to limit that cannot be reached.
    Limits,
    /// Making its tool solid (extrusion, revolution, sweep, loft, hole).
    Tool,
    /// The boolean with the body, or what it leaves (no material).
    Boolean,
    /// Intersecting curves and surfaces (3D intersections).
    Intersection,
    /// A fillet, chamfer, shell, thickness, draft or thread on the body.
    DressUp,
    /// The copies of a pattern or mirror.
    Pattern,
    /// A kept measure.
    Measure,
}

impl Stage {
    /// The stage of a failure key (`err_bool_result` is a boolean).
    pub fn of(key: &str) -> Stage {
        let k = key.strip_prefix("err_").unwrap_or(key);
        let any = |prefixes: &[&str]| prefixes.iter().any(|p| k.starts_with(p));
        if k == "formula" {
            Stage::Formula
        } else if k.ends_with("_no_body")
            || any(&[
                "ref_",
                "upstream",
                "dress_up_edges_lost",
                "p3d_lost",
                "other_body",
                "no_sketch",
                "axis_missing",
                "css_",
            ])
        {
            Stage::References
        } else if any(&[
            "sketch_",
            "no_profile",
            "open_profile",
            "offset_chain",
            "support_not_planar",
        ]) {
            Stage::Sketch
        } else if any(&["limit_"]) {
            Stage::Limits
        } else if any(&["bool_"])
            || k.ends_with("_empty")
            || k.ends_with("_no_material")
            || k.ends_with("_all_removed")
        {
            Stage::Boolean
        } else if any(&["x3d_", "intersect_"]) {
            Stage::Intersection
        } else if any(&[
            "fillet_",
            "chamfer_",
            "shell_",
            "thickness_",
            "draft_angle_",
            "thread_tap_",
        ]) {
            Stage::DressUp
        } else if any(&["pattern_", "mirror_"]) {
            Stage::Pattern
        } else if any(&["measure_"]) {
            Stage::Measure
        } else {
            Stage::Tool
        }
    }

    /// The stage as logs and reports write it.
    pub fn name(self) -> &'static str {
        match self {
            Stage::Formula => "formula",
            Stage::References => "references",
            Stage::Sketch => "sketch",
            Stage::Limits => "limits",
            Stage::Tool => "tool",
            Stage::Boolean => "boolean",
            Stage::Intersection => "intersection",
            Stage::DressUp => "dress_up",
            Stage::Pattern => "pattern",
            Stage::Measure => "measure",
        }
    }
}

/// How long opening a document took.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OpenTiming {
    /// Reading the text into a document (JSON, checks).
    pub parse_ms: f64,
    /// Loading it into the session, its update included.
    pub load_ms: f64,
    /// The update alone.
    pub rebuild_ms: f64,
}

/// What a session keeps for its diagnostics.
#[derive(Clone, Debug, Default)]
pub(crate) struct SessionDiag {
    /// The failures already logged (feature and key): a failure is logged
    /// when it starts, not at every update that keeps it.
    pub logged: Vec<(FeatureId, &'static str)>,
    /// The last document opened.
    pub open: Option<OpenTiming>,
}

/// One failed feature, as the log and a bug report give it.
#[derive(Clone, Debug, PartialEq)]
pub struct FailureRecord {
    pub feature: FeatureId,
    pub name: String,
    /// The feature kind's stored tag (`Pocket`, `EdgeFillet`).
    pub kind: &'static str,
    pub stage: Stage,
    /// The failure's text key (`err_bool_result`).
    pub error: &'static str,
    /// The message in English, with its detail (faces, kernel reason).
    pub message: String,
    /// The body it is in, if any.
    pub body: Option<String>,
    /// What it reads: the features it depends on by name, then the edges
    /// and faces it names by topological name (`Edge(Pad.1:EndCap.1,..)`).
    pub inputs: Vec<String>,
}

impl FailureRecord {
    /// The record of `feature` if it failed in `build`.
    pub fn of(doc: &Document, build: &Build, feature: FeatureId) -> Option<FailureRecord> {
        let failure = build.failure(feature)?;
        let f = doc.feature(feature);
        let name_of = |id: FeatureId| {
            doc.feature(id)
                .map_or_else(|| format!("#{}", id.0), |f| f.name.clone())
        };
        let failure = crate::body::Failure {
            key: failure.key,
            detail: failure.detail.map(|d| d.with_names(doc)),
        };
        let mut inputs: Vec<String> = Vec::new();
        if let Some(f) = f {
            inputs.extend(f.kind.depends_on().into_iter().map(name_of));
            inputs.extend(
                f.kind
                    .dress_up_objects()
                    .iter()
                    .filter_map(|o| o.sub_name())
                    .map(|name| crate::naming::sub_text(&name, None, &name_of)),
            );
            inputs.extend(f.kind.dress_up_faces().into_iter().map(|n| {
                crate::naming::sub_text(&crate::naming::SubName::Face(n), None, &name_of)
            }));
        }
        inputs.dedup();
        Some(FailureRecord {
            feature,
            name: name_of(feature),
            kind: f.map_or("", |f| f.kind.tag()),
            stage: Stage::of(failure.key),
            error: failure.key,
            message: failure.text(crate::i18n::Lang::En),
            body: doc.body_of(feature).filter(|b| *b != feature).map(name_of),
            inputs,
        })
    }

    /// Writes the record to the log: a warning of target [`TARGET`] whose
    /// key-value pairs are the fields.
    pub fn log(&self) {
        let inputs = self.inputs.join("; ");
        log::warn!(
            target: TARGET,
            feature = self.feature.0,
            name = self.name.as_str(),
            kind = self.kind,
            stage = self.stage.name(),
            error = self.error,
            body = self.body.as_deref().unwrap_or(""),
            inputs = inputs.as_str();
            "{} failed: {}", self.name, self.message
        );
    }

    pub fn json(&self) -> Value {
        json!({
            "id": self.feature.0,
            "feature": self.name,
            "kind": self.kind,
            "stage": self.stage.name(),
            "error": self.error,
            "message": self.message,
            "body": self.body,
            "inputs": self.inputs,
        })
    }
}

/// Every failed feature of `build`, in tree order.
pub fn failures(doc: &Document, build: &Build) -> Vec<FailureRecord> {
    doc.state
        .features
        .iter()
        .filter_map(|f| FailureRecord::of(doc, build, f.id))
        .collect()
}

/// Logs what an update did: the failures that are new since `logged`
/// (which it brings up to date), the steps slower than [`SLOW_MS`] and,
/// for a slow update, its slowest features; at debug level every update's
/// total. Checks the levels before writing anything.
pub(crate) fn log_update(
    doc: &Document,
    build: &Build,
    logged: &mut Vec<(FeatureId, &'static str)>,
) {
    if log::log_enabled!(target: TARGET, log::Level::Warn) {
        for &(id, key) in &build.errors {
            if !logged.contains(&(id, key)) {
                if let Some(record) = FailureRecord::of(doc, build, id) {
                    record.log();
                }
            }
        }
    }
    logged.clear();
    logged.extend(build.errors.iter().copied());
    let t = &build.timings;
    let name = |id: FeatureId| doc.feature(id).map_or("", |f| f.name.as_str());
    let kind = |id: FeatureId| doc.feature(id).map_or("", |f| f.kind.tag());
    for step in t.features.iter().filter(|s| s.ms >= SLOW_MS) {
        log::warn!(
            target: TARGET,
            feature = step.feature.0,
            name = name(step.feature),
            kind = kind(step.feature),
            ms = step.ms.round() as u64;
            "slow step: {} took {:.0} ms", name(step.feature), step.ms
        );
    }
    let level = if t.total_ms >= SLOW_MS {
        log::Level::Info
    } else {
        log::Level::Debug
    };
    if log::log_enabled!(target: TARGET, level) {
        let slowest = t
            .slowest(SLOWEST)
            .iter()
            .filter(|s| s.ms >= 0.05)
            .map(|s| format!("{} {:.1} ms", name(s.feature), s.ms))
            .collect::<Vec<_>>()
            .join(", ");
        let ran = t.features.iter().filter(|s| s.ran).count();
        log::log!(
            target: TARGET,
            level,
            total_ms = t.total_ms.round() as u64,
            features = t.features.len(),
            ran = ran,
            failed = build.failures();
            "update took {:.1} ms ({ran} of {} features ran); slowest: {}",
            t.total_ms,
            t.features.len(),
            if slowest.is_empty() { "-" } else { &slowest }
        );
    }
}

/// Milliseconds rounded to microseconds, for JSON.
fn ms(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The last update's timings for an agent or a report: the total, the
/// stages, how many features ran, and the `top` slowest features with
/// their names and kinds.
pub fn timings_json(doc: &Document, t: &UpdateTimings, top: usize) -> Value {
    let feature = |s: &FeatureTime| {
        json!({
            "feature": doc.feature(s.feature).map_or_else(|| format!("#{}", s.feature.0), |f| f.name.clone()),
            "id": s.feature.0,
            "kind": doc.feature(s.feature).map_or("", |f| f.kind.tag()),
            "ms": ms(s.ms),
            "ran": s.ran,
        })
    };
    json!({
        "total_ms": ms(t.total_ms),
        "features": t.features.len(),
        "features_run": t.features.iter().filter(|s| s.ran).count(),
        "stages": t.stages.iter().map(|(n, v)| json!({"stage": n, "ms": ms(*v)})).collect::<Vec<_>>(),
        "slowest": t.slowest(top).iter().map(feature).collect::<Vec<_>>(),
    })
}

/// The timing of the last file open as JSON.
pub fn open_json(open: &OpenTiming) -> Value {
    json!({
        "parse_ms": ms(open.parse_ms),
        "load_ms": ms(open.load_ms),
        "rebuild_ms": ms(open.rebuild_ms),
    })
}

static INFO: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Notes a fact about the environment for bug reports, replacing an
/// earlier value of `key`: the front end gives what the core cannot know
/// (`git`: the commit it was built from, `gpu`: the graphics adapter).
pub fn set_info(key: &str, value: impl Into<String>) {
    let mut info = INFO.lock().unwrap_or_else(|e| e.into_inner());
    let value = value.into();
    match info.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value,
        None => info.push((key.to_owned(), value)),
    }
}

/// The facts [`set_info`] noted, in the order first given.
pub fn info() -> Vec<(String, String)> {
    INFO.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

static TRAIL: Mutex<std::collections::VecDeque<String>> =
    Mutex::new(std::collections::VecDeque::new());
/// How many of the last actions [`trail`] keeps.
pub const TRAIL_LEN: usize = 20;

/// Notes what the user just did (a command started, a file opened), for
/// the crash record and the bug report: the last [`TRAIL_LEN`] are kept.
/// Names only, never values typed or paths.
pub fn breadcrumb(text: impl Into<String>) {
    let mut trail = TRAIL.lock().unwrap_or_else(|e| e.into_inner());
    if trail.len() == TRAIL_LEN {
        trail.pop_front();
    }
    trail.push_back(text.into());
}

/// The last actions [`breadcrumb`] noted, oldest first.
pub fn trail() -> Vec<String> {
    TRAIL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests;
