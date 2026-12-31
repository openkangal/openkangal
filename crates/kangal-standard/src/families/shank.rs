// SPDX-License-Identifier: AGPL-3.0-or-later
//! What everything with a thread has in common: the size by name, the
//! holes, the shank of a screw, the bore of a nut.

use crate::clearance;
use crate::family::{Choice, Refusal};
use crate::part::{Data, Dimension, ThreadData, ThreadRun};
use crate::shape::Outline;
use crate::strength::{self, PropertyClass};
use crate::thread::{metric, ThreadSize};
use crate::tightening::Tightening;

pub fn size(choice: &Choice) -> Result<ThreadSize, Refusal> {
    metric(&choice.size).ok_or_else(|| Refusal::Size(choice.size.clone()))
}

/// The row of a table by the size chosen.
pub fn row<'a, R>(
    rows: &'a [R],
    name: impl Fn(&R) -> &'static str,
    size: &str,
) -> Result<&'a R, Refusal> {
    let found = rows.iter().find(|r| name(r) == size);
    found.ok_or_else(|| Refusal::Size(size.to_owned()))
}

pub fn thread_data(size: ThreadSize) -> ThreadData {
    let holes = clearance::of_thread(size.name);
    ThreadData {
        size,
        clearance: holes.map(|c| c.clearance),
        clearance_to_check: holes.is_some_and(|c| c.to_check),
        tap_drill: size.tap_drill(),
        stress_area: size.stress_area(),
    }
}

/// Class and tightening of a screw whose head presses on a ring of
/// `outer` diameter around a medium clearance hole. `head` is the part of
/// the shank's strength the head can carry, `slope` how much a conical seat
/// adds to the friction.
pub fn strengthen(data: &mut Data, choice: &Choice, outer: f64, head: f64, slope: f64) {
    let Some(thread) = &data.thread else { return };
    let size = thread.size;
    let class = |name: &str| strength::class(name, size.diameter);
    let Some(class) = choice.class.as_deref().and_then(class) else {
        return;
    };
    let hole = thread.clearance.map_or(1.1 * size.diameter, |c| c[1]);
    let usable = PropertyClass {
        yielding: head * class.yielding,
        ..class
    };
    let ring = [slope * hole, slope * outer];
    let tight: Tightening = crate::tightening::tighten(&size, &usable, ring);
    data.class = Some(class);
    data.tightening = Some(tight);
}

pub fn thread_dimensions(size: &ThreadSize) -> [Dimension; 2] {
    [
        Dimension::new("d", "Thread diameter", size.diameter),
        Dimension::new("P", "Pitch", size.pitch),
    ]
}

/// The depth of the chamfer at the end of a thread: down to its root.
pub fn chamfer(size: &ThreadSize) -> f64 {
    0.5 * (size.diameter - size.minor_external())
}

/// The outline of a shank from (d/2, z) at its head down to the end at
/// `-length`, back on the axis. Five corners.
pub fn shank(outline: Outline, size: &ThreadSize, length: f64) -> Outline {
    let (r, c) = (0.5 * size.diameter, chamfer(size));
    outline
        .line(r, c - length)
        .line(r - c, -length)
        .line(0.0, -length)
}

/// The run of a thread of length `threaded` at the end of a shank; if that
/// leaves less than three pitches plain, it goes up to two pitches below
/// the head.
pub fn run(size: ThreadSize, length: f64, threaded: f64) -> ThreadRun {
    let whole = threaded + 3.0 * size.pitch >= length;
    let long = if whole {
        (length - 2.0 * size.pitch).max(0.5 * length)
    } else {
        threaded
    };
    ThreadRun {
        size,
        internal: false,
        from: -length,
        to: long - length,
    }
}
