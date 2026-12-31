// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standard parts in an analysis (docs/design/standard-parts.md section 7):
//! a screw of the library is known to be a bolt, and how tight it can be;
//! nothing has to be read from its shape.

use crate::analysis::FoundBolt;
use crate::analysis_source::Source;
use crate::doc::FeatureId;
use crate::standard_part::library::{self, Choice, Data, Group};

/// Whether the solid shown under `shown` is a bolt, where its part is a
/// standard part. A nut, a washer or an insert is left to its shape, for the
/// bolt it is on; so is a rivet, which holds only where its sheets are.
pub(crate) fn is_bolt(source: &Source, shown: FeatureId) -> Option<bool> {
    let choice = standard(source, shown)?;
    match library::catalogue::family(&choice.family)?.about().group {
        Group::Screws => Some(true),
        Group::Nuts | Group::Washers | Group::Inserts | Group::Rivets => None,
        _ => Some(false),
    }
}

/// The data of the screw a bolt was found on.
pub(crate) fn data(source: &Source, bolt: &FoundBolt) -> Option<Data> {
    library::data(standard(source, bolt.fasteners.first()?.shown())?).ok()
}

/// What is known of the bolt: how it is ordered and the tension it can be
/// given.
pub(crate) fn about(source: &Source, bolt: &FoundBolt) -> Option<String> {
    let data = data(source, bolt)?;
    let mut words = format!("{}.", data.designation);
    if let Some(t) = data.tightening {
        words.push_str(&format!(
            " Tightened with {:.2} N m its class allows a preload of about {:.1} kN (estimate); set it under Tightened to.",
            t.torque,
            t.preload / 1000.0
        ));
    }
    Some(words)
}

fn standard(source: &Source, shown: FeatureId) -> Option<&Choice> {
    source.placed_as(shown)?.standard.as_deref()
}
