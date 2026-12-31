// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model of ours as a package for other programs
//! (docs/design/exchanged-models.md, "Giving out"): the description of either
//! version from one inner model, its data, the library for each system that is
//! at hand, and the notices that go with that library.

mod libraries;

pub use kangal_given_out::Network;
pub use libraries::{Kit, Library};

use crate::description::{
    Changes, Description, Experiment, Initial, Kind, Role, Sort, Structure, Unknown, Variable,
    Version,
};
use crate::platform::{self, SYSTEMS};
use crate::units::{Base, Unit};
use crate::{pack_with, PackedError};
use kangal_given_out as given;

/// The ending of a package.
pub const EXTENSION: &str = "fmu";
/// The longest name of a library.
const LONGEST: usize = 60;

/// How a place warms by a power, with what is told of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Warming {
    pub name: String,
    pub network: Network,
    /// The largest power it is given out for, W.
    pub most_power: f64,
    /// How it came about, how far it is off and what was held fixed.
    pub text: String,
    pub author: String,
    /// The terms of the model itself, as its author has them.
    pub license: String,
    pub tool: String,
    /// The time it was taught over, s.
    pub length: f64,
}

/// `name` as a name in C: the signs it cannot have become `_`.
pub fn c_name(name: &str) -> String {
    let fit = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let mut out: String = name.trim().chars().map(fit).collect();
    if out.trim_matches('_').is_empty() {
        out = "model".to_owned();
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out.truncate(LONGEST);
    out
}

/// The systems of `kit` a package of `version` can hold a library for.
pub fn systems(kit: &Kit, version: Version) -> Vec<&'static str> {
    kit.systems()
        .filter_map(|s| folder_of(s, version))
        .collect()
}

fn folder_of(system: &str, version: Version) -> Option<&'static str> {
    let (_, os, processor) = SYSTEMS.into_iter().find(|s| s.0 == system)?;
    platform::of(version, os, processor)
}

impl Warming {
    /// The whole package.
    pub fn packed(&self, version: Version, kit: &Kit) -> Result<Vec<u8>, PackedError> {
        let unfit = |why: &str| Err(PackedError::Unfit(why.to_owned()));
        if !self.network.is_sound() {
            return unfit("its resistances and times are no numbers it could be run with");
        }
        if !(self.most_power > 0.0 && self.most_power.is_finite()) {
            return unfit("its largest power is to be above 0");
        }
        let folder = |l: &Library| Some((folder_of(l.system, version)?, l.content.clone()));
        let libraries: Vec<_> = kit.libraries.iter().filter_map(folder).collect();
        if libraries.is_empty() {
            return unfit("there is no library that could run it for any system");
        }
        let data = self.network.to_text().into_bytes();
        let description = self.description(version, given::token(&data));
        let resources = [(given::DATA.to_owned(), data)];
        let documents = self
            .notices(kit)
            .map(|(name, content)| (format!("licenses/{name}"), content));
        let documents: Vec<_> = documents.collect();
        pack_with(&description, &libraries, &resources, &documents)
    }

    fn description(&self, version: Version, token: String) -> Description {
        let variables = self.variables(version);
        let place = |reference: u32| {
            let mut all = variables.iter();
            all.position(|v| v.reference == reference)
        };
        let unknown = |reference: u32, of: &[u32]| {
            let depends = Some(of.iter().filter_map(|r| place(*r)).collect());
            let variable = place(reference)?;
            Some(Unknown { variable, depends })
        };
        // What it gives at a moment is what the steps before have made; the
        // power given at that moment acts from there on.
        let outputs = [given::RISE, given::TEMPERATURE].map(|r| unknown(r, &[]));
        let at_start = [
            unknown(given::RISE, &[]),
            unknown(given::TEMPERATURE, &[given::START]),
        ];
        let structure = Structure {
            outputs: outputs.into_iter().flatten().collect(),
            slopes: Vec::new(),
            at_start: at_start.into_iter().flatten().collect(),
        };
        Description {
            version,
            name: self.name.clone(),
            token,
            text: self.text.clone(),
            tool: self.tool.clone(),
            author: self.author.clone(),
            license: self.license.clone(),
            in_step: Some(Kind {
                identifier: c_name(&self.name),
                needs_tool: false,
                any_step: true,
                keeps_state: true,
                once: false,
                inner_step: None,
            }),
            by_slopes: None,
            indicators: 0,
            units: units(),
            experiment: Experiment {
                start: Some(0.0),
                stop: Some(self.length),
                tolerance: None,
                step: Some(self.length / 100.0),
            },
            variables,
            structure,
        }
    }

    fn variables(&self, version: Version) -> Vec<Variable> {
        let real = |name: &str, reference, unit: &str, role, text: &str| Variable {
            name: name.to_owned(),
            reference,
            text: text.to_owned(),
            sort: Sort::Float64,
            role,
            changes: Changes::Continuous,
            initial: None,
            start: None,
            unit: Some(unit.to_owned()),
            min: None,
            max: None,
            slope_of: None,
            is_list: false,
        };
        let mut out = Vec::new();
        // 3.0 wants the time among them, 2.0 does not need it.
        if version == Version::Three {
            out.push(real("time", given::TIME, "s", Role::Independent, "Time"));
        }
        out.push(Variable {
            start: Some("0".to_owned()),
            min: Some(0.0),
            max: Some(self.most_power),
            ..real(
                "power",
                given::POWER,
                "W",
                Role::Input,
                "Heat that enters the part, held from one exchange to the next",
            )
        });
        out.push(Variable {
            changes: Changes::Fixed,
            initial: Some(Initial::Exact),
            start: Some(self.network.start.to_string()),
            ..real(
                "start",
                given::START,
                "K",
                Role::Parameter,
                "Temperature of the part at the start and of everything around it",
            )
        });
        let outputs = [
            (
                "rise",
                given::RISE,
                "Rise of the warmest place over the start",
            ),
            (
                "temperature",
                given::TEMPERATURE,
                "Temperature of the warmest place",
            ),
        ];
        out.extend(outputs.map(|(name, reference, text)| Variable {
            initial: Some(Initial::Calculated),
            ..real(name, reference, "K", Role::Output, text)
        }));
        out
    }
}

fn units() -> Vec<Unit> {
    // Powers of kg, m, s, A, K, mol, cd, rad.
    let of = [
        ("K", [0, 0, 0, 0, 1, 0, 0, 0]),
        ("W", [1, 2, -3, 0, 0, 0, 0, 0]),
        ("s", [0, 0, 1, 0, 0, 0, 0, 0]),
    ];
    let unit = |(name, powers): (&str, [i32; 8])| Unit {
        name: name.to_owned(),
        base: Some(Base {
            powers,
            ..Base::default()
        }),
    };
    of.map(unit).into()
}

impl Warming {
    /// Whose the rest of the package is, for the notice of the library.
    fn owner(&self) -> String {
        let author = match self.author.trim() {
            "" => "whoever gave the model out",
            own => own,
        };
        let terms = match self.license.trim() {
            "" => "They say no terms for it here: ask them.".to_owned(),
            own => format!("Their terms for it: {own}"),
        };
        format!(
            "The model itself, that is \"modelDescription.xml\" and the data in \"resources\", is \
             no part of the\nlibrary and is not covered by its licence. It belongs to {author}.\n\
             {terms}\n"
        )
    }

    /// What stands below `documentation/licenses/` of every package.
    fn notices<'a>(&self, kit: &'a Kit) -> impl Iterator<Item = (String, Vec<u8>)> + 'a {
        notices(self.owner(), kit)
    }
}

fn notices(owner: String, kit: &Kit) -> impl Iterator<Item = (String, Vec<u8>)> + '_ {
    let own = format!(
        "The library in \"binaries\" runs this model. Its source, for this very version:\n{}\n\n\
         Each file of that source and the library made from them carry this notice:\n\n{}\n\
         The text of the licence is in AGPL-3.0.txt beside this file.\n\n{owner}",
        given::SOURCE,
        given::NOTICE
    );
    let always = [
        ("running-library.txt", own),
        (
            "AGPL-3.0.txt",
            include_str!("../../../../LICENSE").to_owned(),
        ),
        (
            "rust-library.txt",
            include_str!("rust-library.txt").to_owned(),
        ),
    ];
    let always = always.map(|(name, text)| (name.to_owned(), text.into_bytes()));
    let more = kit.notices.iter();
    // One of ours is never replaced.
    let names = always.clone().map(|n| n.0);
    let more = more.filter(move |n| !names.contains(&n.0)).cloned();
    always.into_iter().chain(more)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
