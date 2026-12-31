// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holes a screw passes through: the clearance diameters of ISO 273, the
//! counterbores for socket head cap screws and the 90 degree countersinks
//! for flat head screws. Hole and the standard parts share the table.

/// How much room the screw has in its hole (ISO 273's three series).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    Close,
    #[default]
    Normal,
    Loose,
}

impl Fit {
    pub const ALL: [Fit; 3] = [Fit::Close, Fit::Normal, Fit::Loose];
}

/// The hole values for one screw size (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrewSize {
    /// The screw's thread ("M8").
    pub name: &'static str,
    /// The hole diameters of the close, normal and loose fits.
    pub clearance: [f64; 3],
    /// The counterbore's diameter and depth, for the sizes that have one.
    pub counterbore: Option<[f64; 2]>,
    /// The diameter of a 90 degree countersink, for the sizes that have one.
    pub countersink: Option<f64>,
    /// Taken before the others when a hole fits several sizes: 21 mm is the
    /// close hole of M20 and the loose one of M18.
    pub first_choice: bool,
    /// The medium and coarse holes are not confirmed by two published tables.
    pub to_check: bool,
}

const fn screw(
    name: &'static str,
    clearance: [f64; 3],
    counterbore: Option<[f64; 2]>,
    countersink: Option<f64>,
) -> ScrewSize {
    ScrewSize {
        name,
        clearance,
        counterbore,
        countersink,
        first_choice: true,
        to_check: false,
    }
}

/// A size of the second choice: no head table, holes to be checked.
const fn second(name: &'static str, clearance: [f64; 3]) -> ScrewSize {
    ScrewSize {
        first_choice: false,
        to_check: true,
        ..screw(name, clearance, None, None)
    }
}

pub const SCREWS: &[ScrewSize] = &[
    screw("M1.6", [1.7, 1.8, 2.0], None, None),
    screw("M2", [2.2, 2.4, 2.6], None, None),
    screw("M2.5", [2.7, 2.9, 3.1], None, None),
    screw("M3", [3.2, 3.4, 3.6], Some([6.5, 3.4]), Some(6.72)),
    screw("M4", [4.3, 4.5, 4.8], Some([8.0, 4.4]), Some(8.96)),
    screw("M5", [5.3, 5.5, 5.8], Some([10.0, 5.4]), Some(11.2)),
    screw("M6", [6.4, 6.6, 7.0], Some([11.0, 6.4]), Some(13.44)),
    screw("M8", [8.4, 9.0, 10.0], Some([15.0, 8.6]), Some(17.92)),
    screw("M10", [10.5, 11.0, 12.0], Some([18.0, 10.6]), Some(22.4)),
    screw("M12", [13.0, 13.5, 14.5], Some([20.0, 12.6]), Some(26.88)),
    screw("M14", [15.0, 15.5, 16.5], None, None),
    screw("M16", [17.0, 17.5, 18.5], Some([26.0, 16.6]), Some(33.6)),
    second("M18", [19.0, 20.0, 21.0]),
    screw("M20", [21.0, 22.0, 24.0], Some([33.0, 20.6]), Some(40.32)),
    second("M22", [23.0, 24.0, 26.0]),
    screw("M24", [25.0, 26.0, 28.0], Some([40.0, 24.8]), None),
    second("M27", [28.0, 30.0, 32.0]),
    screw("M30", [31.0, 33.0, 35.0], Some([50.0, 31.0]), None),
    second("M33", [34.0, 36.0, 38.0]),
    screw("M36", [37.0, 39.0, 42.0], Some([58.0, 37.0]), None),
    screw("M42", [43.0, 45.0, 48.0], None, None),
    screw("M48", [50.0, 52.0, 56.0], None, None),
];

/// The Screw Size list of the dialog: no size first, then [`SCREWS`].
pub const SCREW_NAMES: &[&str] = &[
    "screw_none",
    "M1.6",
    "M2",
    "M2.5",
    "M3",
    "M4",
    "M5",
    "M6",
    "M8",
    "M10",
    "M12",
    "M14",
    "M16",
    "M18",
    "M20",
    "M22",
    "M24",
    "M27",
    "M30",
    "M33",
    "M36",
    "M42",
    "M48",
];

/// The row of a thread ("M8"; of "M8x1" the row of M8).
pub fn of_thread(name: &str) -> Option<&'static ScrewSize> {
    let plain = name.split('x').next()?;
    SCREWS.iter().find(|s| s.name == plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_the_rows() {
        assert!(SCREWS
            .iter()
            .map(|s| s.name)
            .eq(SCREW_NAMES[1..].iter().copied()));
        for s in SCREWS {
            assert!(s.clearance[0] < s.clearance[1] && s.clearance[1] < s.clearance[2]);
            assert!(s.counterbore.is_none_or(|[d, _]| d > s.clearance[2]));
            assert!(s.countersink.is_none_or(|d| d > s.clearance[2]));
        }
    }
}
