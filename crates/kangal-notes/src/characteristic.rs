// SPDX-License-Identifier: AGPL-3.0-or-later
//! The characteristics of ISO 1101 and what goes with them in a frame.

/// The geometrical characteristics of ISO 1101.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Characteristic {
    Straightness,
    Flatness,
    Roundness,
    Cylindricity,
    LineProfile,
    SurfaceProfile,
    Parallelism,
    Perpendicularity,
    Angularity,
    Position,
    Concentricity,
    Symmetry,
    CircularRunout,
    TotalRunout,
}

impl Characteristic {
    pub const ALL: [Characteristic; 14] = [
        Characteristic::Straightness,
        Characteristic::Flatness,
        Characteristic::Roundness,
        Characteristic::Cylindricity,
        Characteristic::LineProfile,
        Characteristic::SurfaceProfile,
        Characteristic::Parallelism,
        Characteristic::Perpendicularity,
        Characteristic::Angularity,
        Characteristic::Position,
        Characteristic::Concentricity,
        Characteristic::Symmetry,
        Characteristic::CircularRunout,
        Characteristic::TotalRunout,
    ];

    /// Its name in files.
    pub fn name(self) -> String {
        format!("{self:?}")
    }

    pub fn of_name(name: &str) -> Option<Characteristic> {
        Characteristic::ALL.into_iter().find(|c| c.name() == name)
    }

    /// The fewest and the most datums a frame of it may have. A position
    /// without one is lawful: holes placed among themselves.
    pub fn datums(self) -> (usize, usize) {
        use Characteristic::*;
        match self {
            Straightness | Flatness | Roundness | Cylindricity => (0, 0),
            LineProfile | SurfaceProfile | Position => (0, 3),
            _ => (1, 3),
        }
    }

    /// May the zone be a cylinder? Only round an axis or a point.
    pub fn round_zone(self) -> bool {
        use Characteristic::*;
        matches!(
            self,
            Straightness | Parallelism | Perpendicularity | Angularity | Position | Concentricity
        )
    }

    /// May the value carry a material condition? Only for a feature that has
    /// a size, as a hole or a shaft.
    pub fn material(self) -> bool {
        use Characteristic::*;
        self.round_zone() || matches!(self, Flatness | Symmetry)
    }
}

/// A material condition modifier, written in a circle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    /// Maximum material requirement, Ⓜ.
    Max,
    /// Least material requirement, Ⓛ.
    Least,
}

impl Material {
    pub fn letter(self) -> &'static str {
        match self {
            Material::Max => "M",
            Material::Least => "L",
        }
    }

    pub fn of_letter(letter: &str) -> Option<Material> {
        match letter.trim() {
            "M" => Some(Material::Max),
            "L" => Some(Material::Least),
            _ => None,
        }
    }
}

/// A datum reference in a frame: one letter or a common datum ("A-B"),
/// with an optional modifier.
#[derive(Clone, Debug, PartialEq)]
pub struct DatumRef {
    pub letter: String,
    pub modifier: Option<Material>,
}

impl DatumRef {
    pub fn new(letter: &str) -> DatumRef {
        DatumRef {
            letter: letter.into(),
            modifier: None,
        }
    }

    /// A datum as written: "A", "A-B", "A(M)" with its modifier.
    pub fn read(text: &str) -> DatumRef {
        let text = text.trim();
        let inside = text.strip_suffix(')').and_then(|t| t.rsplit_once('('));
        let read = inside.and_then(|(letter, m)| Some((letter, Material::of_letter(m)?)));
        match read {
            Some((letter, modifier)) => DatumRef {
                letter: letter.trim().to_owned(),
                modifier: Some(modifier),
            },
            None => DatumRef::new(text),
        }
    }

    /// The letters it joins: `A` and `B` of `A-B`.
    pub fn letters(&self) -> impl Iterator<Item = &str> {
        self.letter.split('-').map(str::trim)
    }
}
