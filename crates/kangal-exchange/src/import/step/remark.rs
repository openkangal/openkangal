// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the notice of a STEP import says: whatever did not come in as the
//! file has it, and what the file leaves open.

use super::super::ImportError;
use super::damage::Damage;
use super::Model;

/// How many remarks of one kind are written out; the rest is counted.
const WRITTEN: usize = 10;

/// What a file says less than it should.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lacking {
    pub damage: Damage,
    /// It names no length unit: the numbers were taken in this one.
    pub unit: Option<super::super::LengthUnit>,
    /// The skins, curves and points passed over because the person switched
    /// them off.
    pub skipped: usize,
    /// The instances whose place cannot be read.
    pub places: Vec<String>,
}

impl Model {
    /// What was not taken over as the file has it: what is damaged in it or
    /// missing from it, the solids left out by name, and what was healed and
    /// by how much.
    pub fn remark(&self) -> Option<ImportError> {
        let mut said = Vec::new();
        said.extend(self.lacking.unit.map(|u| {
            let unit = u.id();
            format!("the file names no unit of length: its numbers were taken as {unit} (Options > Files > Exchange has the unit for such files; import it again after a change)")
        }));
        said.extend(self.lacking.damage.said());
        let places = self.lacking.places.iter();
        written(
            &mut said,
            places.map(|n| format!("{n}: its place cannot be read, it lies at the origin")),
        );
        let lacks = !said.is_empty();
        written(
            &mut said,
            self.refused.iter().map(|r| match r.why.key {
                "err_step_unmapped" => format!("{}: left out, it has {}", r.name, r.why.detail),
                _ => format!("{}: left out, {}", r.name, r.why.detail),
            }),
        );
        written(
            &mut said,
            (self.parts.iter())
                .filter_map(|p| Some(format!("{}: {}", p.name, p.healed.said(&p.limit)?))),
        );
        written(
            &mut said,
            self.parts.iter().flat_map(|p| p.notes.iter().cloned()),
        );
        if self.lacking.skipped > 0 {
            said.push(format!(
                "{} surfaces or sets of curves were not read: Options > Files > Exchange leaves them out",
                self.lacking.skipped
            ));
        }
        let key = match (self.refused.is_empty(), lacks) {
            (false, _) => "note_step_left_out",
            (true, true) => "note_step_lacking",
            (true, false) => "note_step_healed",
        };
        (!said.is_empty()).then(|| ImportError::new(key, said.join("; ")))
    }
}

/// The first of `all`, and how many more there are.
fn written(said: &mut Vec<String>, mut all: impl Iterator<Item = String>) {
    said.extend(all.by_ref().take(WRITTEN));
    match all.count() {
        0 => {}
        n => said.push(format!("and {n} more")),
    }
}
