// SPDX-License-Identifier: AGPL-3.0-or-later
//! Threads by size (docs/design/thread-table.md): the profile of a thread
//! and the tables of the series, the one place they are kept. The Hole, the
//! Thread/Tap and the standard parts read them.

mod inch;
mod metric;
mod taper;
#[cfg(test)]
mod tests;

pub use inch::{
    PIPE_PARALLEL, PIPE_PARALLEL_NAMES, UNIFIED_COARSE, UNIFIED_COARSE_NAMES, UNIFIED_FINE,
    UNIFIED_FINE_NAMES,
};
pub use metric::{METRIC_COARSE, METRIC_COARSE_NAMES, METRIC_FINE, METRIC_FINE_NAMES};
pub use taper::{gauge, PIPE_TAPER, PIPE_TAPER_NAMES};

/// One size of a table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadSize {
    /// The designation shown in the dialog ("M8").
    pub name: &'static str,
    /// The nominal (major) diameter in mm.
    pub diameter: f64,
    /// The pitch in mm.
    pub pitch: f64,
    /// The thread's profile: how deep it is for its pitch.
    pub form: ThreadForm,
}

/// The metric size of a name: "M8", "M8x1", or the coarse one written with
/// its pitch, "M8x1.25".
pub fn metric(name: &str) -> Option<ThreadSize> {
    let rows = || METRIC_COARSE.iter().chain(METRIC_FINE);
    let named = rows().find(|s| s.name == name);
    named
        .or_else(|| {
            let (plain, pitch) = name.split_once('x')?;
            let pitch: f64 = pitch.parse().ok()?;
            METRIC_COARSE
                .iter()
                .find(|s| s.name == plain && s.pitch == pitch)
        })
        .copied()
}

/// The profile of a thread, by the angle between its flanks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThreadForm {
    /// Metric and Unified threads: 60 degrees.
    #[default]
    Sixty,
    /// Pipe threads: 55 degrees, rounded (0.640327 pitches deep).
    FiftyFive,
}

impl ThreadForm {
    /// `d - d3`, `d - D1` and `d - d2`, in pitches.
    fn depths(self) -> [f64; 3] {
        match self {
            ThreadForm::Sixty => [EXTERNAL_MINOR, INTERNAL_MINOR, PITCH_DIAMETER],
            ThreadForm::FiftyFive => [2.0 * PIPE_DEPTH, 2.0 * PIPE_DEPTH, PIPE_DEPTH],
        }
    }
}

/// The depth of a 55 degree thread in pitches (ISO 228-1).
const PIPE_DEPTH: f64 = 0.640327;

impl ThreadSize {
    /// The hole (tap drill) diameter: nominal minus pitch, which is the
    /// minor diameter of the internal thread to within the rounding of the
    /// drill series (M8: 6.75, M10: 8.5, M12: 10.25).
    pub fn tap_drill(&self) -> f64 {
        self.diameter - self.pitch
    }

    /// The minor diameter of the external thread (ISO 724: `d3 = d -
    /// 1.226869 P`): the root of a thread cut on a shaft.
    pub fn minor_external(&self) -> f64 {
        self.diameter - self.form.depths()[0] * self.pitch
    }

    /// The minor diameter of the internal thread (ISO 724: `D1 = d -
    /// 1.082532 P`): the crest of a tapped hole.
    pub fn minor_internal(&self) -> f64 {
        self.diameter - self.form.depths()[1] * self.pitch
    }

    /// The Thread Diameter of Thread/Tap for this size, as large CAD programs give it:
    /// the minor diameter of a thread on a shaft, the nominal diameter of a
    /// tap in a hole.
    pub fn thread_diameter(&self, tap: bool) -> f64 {
        if tap {
            self.diameter
        } else {
            self.minor_external()
        }
    }

    /// The pitch diameter (ISO 724: `d2 = d - 0.649519 P`), where the
    /// flanks are as wide as the grooves.
    pub fn pitch_diameter(&self) -> f64 {
        self.diameter - self.form.depths()[2] * self.pitch
    }

    /// The diameter of the cross section a pulled screw breaks at: half way
    /// between pitch and root diameter.
    pub fn stress_diameter(&self) -> f64 {
        0.5 * (self.pitch_diameter() + self.minor_external())
    }

    /// The stress area, mm².
    pub fn stress_area(&self) -> f64 {
        std::f64::consts::PI / 4.0 * self.stress_diameter().powi(2)
    }

    /// Can a cylinder of diameter `support` carry this size? A shaft lies
    /// above the pitch diameter (below it the flanks are cut away) and up
    /// to the nominal diameter; a hole lies between the internal minor
    /// diameter and the nominal diameter.
    pub fn fits(&self, support: f64, tap: bool) -> bool {
        if tap {
            self.minor_internal() - FIT_TOLERANCE <= support
                && support < self.diameter - FIT_TOLERANCE
        } else {
            self.pitch_diameter() + FIT_TOLERANCE < support
                && support <= self.diameter + FIT_TOLERANCE
        }
    }
}

/// `d - d3` in pitches for an external thread (ISO 724: 17/12 of the
/// fundamental triangle height 0.866025 P).
pub const EXTERNAL_MINOR: f64 = 1.226869;
/// `d - D1` in pitches for an internal thread (ISO 724: 5/4 of the
/// fundamental triangle height).
pub const INTERNAL_MINOR: f64 = 1.082532;
/// `d - d2` in pitches (ISO 724: 3/4 of the fundamental triangle height).
pub const PITCH_DIAMETER: f64 = 0.649519;
/// How far a support diameter may be outside a size's range and still fit
/// (mm): the rounding of a modelled diameter.
pub const FIT_TOLERANCE: f64 = 1e-6;
