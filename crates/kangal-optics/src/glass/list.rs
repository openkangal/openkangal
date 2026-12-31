// SPDX-License-Identifier: AGPL-3.0-or-later
//! The glasses and clear plastics the program knows.
//!
//! The numbers were read in the database of refractiveindex.info (M.
//! Polyanskiy), which its author gave to the public domain (CC0 1.0), and
//! come from the sources each entry names. A glass that is not here is
//! given by its index and Abbe number.

use super::{Dispersion, Heat};

/// A clear material.
#[derive(Debug)]
pub struct Glass {
    /// Its trade name, which files keep.
    pub name: &'static str,
    pub dispersion: Dispersion,
    pub heat: Heat,
    /// Where the dispersion was measured, nm.
    pub span: [f64; 2],
    /// Light lost in each mm at 546 nm, as the exponent of e; 0: not known,
    /// and small for the thickness of a lens.
    pub loss: f64,
    pub source: &'static str,
}

/// Every glass, the usual ones first.
pub fn glasses() -> &'static [Glass] {
    GLASSES
}

/// The glass `name`, however it is written: `n-bk7`, `NBK7`.
pub fn glass(name: &str) -> Option<&'static Glass> {
    let plain = |s: &str| -> String {
        let kept = s.chars().filter(|c| c.is_alphanumeric());
        kept.flat_map(char::to_lowercase).collect()
    };
    let wanted = match plain(name).as_str() {
        "pc" => "polycarbonate".to_owned(),
        "ps" => "polystyrene".to_owned(),
        _ => plain(name),
    };
    GLASSES.iter().find(|g| plain(g.name) == wanted)
}

const MAKER: &str = "Schott, list of optical glasses of 2017-01-20";
const POLY: &str = "N. Sultanova, S. Kasarova, I. Nikolov, Acta Phys. Pol. A 116, 585 (2009)";

static GLASSES: &[Glass] = &[
    Glass {
        name: "N-BK7",
        dispersion: Dispersion::Sellmeier(&[
            [1.03961212, 0.00600069867],
            [0.231792344, 0.0200179144],
            [1.01046945, 103.560653],
        ]),
        heat: Heat::Formula([1.86e-06, 1.31e-08, -1.37e-11, 4.34e-07, 6.27e-10, 0.17]),
        span: [300.0, 2500.0],
        loss: 1.60e-04,
        source: MAKER,
    },
    Glass {
        name: "N-SK16",
        dispersion: Dispersion::Sellmeier(&[
            [1.34317774, 0.00704687339],
            [0.241144399, 0.0229005],
            [0.994317969, 92.7508526],
        ]),
        heat: Heat::Formula([-2.37e-08, 1.32e-08, -1.29e-11, 4.09e-07, 5.17e-10, 0.17]),
        span: [310.0, 2500.0],
        loss: 2.41e-04,
        source: MAKER,
    },
    Glass {
        name: "N-LAK22",
        dispersion: Dispersion::Sellmeier(&[
            [1.14229781, 0.00585778594],
            [0.535138441, 0.0198546147],
            [1.04088385, 100.834017],
        ]),
        heat: Heat::Formula([1.36e-06, 1.49e-08, -1.29e-11, 3.41e-07, 2.09e-10, 0.262]),
        span: [310.0, 2500.0],
        loss: 2.81e-04,
        source: MAKER,
    },
    Glass {
        name: "N-BAF10",
        dispersion: Dispersion::Sellmeier(&[
            [1.5851495, 0.00926681282],
            [0.143559385, 0.0424489805],
            [1.08521269, 105.613573],
        ]),
        heat: Heat::Formula([3.79e-06, 1.28e-08, -1.42e-11, 5.84e-07, 7.6e-10, 0.22]),
        span: [350.0, 2500.0],
        loss: 4.02e-04,
        source: MAKER,
    },
    Glass {
        name: "F2",
        dispersion: Dispersion::Sellmeier(&[
            [1.34533359, 0.00997743871],
            [0.209073176, 0.0470450767],
            [0.937357162, 111.886764],
        ]),
        heat: Heat::Formula([1.51e-06, 1.56e-08, -2.78e-11, 9.34e-07, 1.04e-09, 0.25]),
        span: [320.0, 2500.0],
        loss: 8.01e-05,
        source: MAKER,
    },
    Glass {
        name: "N-F2",
        dispersion: Dispersion::Sellmeier(&[
            [1.39757037, 0.00995906143],
            [0.159201403, 0.0546931752],
            [1.2686543, 119.248346],
        ]),
        heat: Heat::Formula([4.62e-07, 1.17e-08, -2.35e-11, 7.47e-07, 9.81e-10, 0.263]),
        span: [365.0, 2500.0],
        loss: 3.21e-04,
        source: MAKER,
    },
    Glass {
        name: "N-SF5",
        dispersion: Dispersion::Sellmeier(&[
            [1.52481889, 0.011254756],
            [0.187085527, 0.0588995392],
            [1.42729015, 129.141675],
        ]),
        heat: Heat::Formula([-2.51e-07, 1.07e-08, -2.4e-11, 7.85e-07, 1.15e-09, 0.278]),
        span: [370.0, 2500.0],
        loss: 4.83e-04,
        source: MAKER,
    },
    Glass {
        name: "SF10",
        dispersion: Dispersion::Sellmeier(&[
            [1.61625977, 0.0127534559],
            [0.259229334, 0.0581983954],
            [1.07762317, 116.60768],
        ]),
        heat: Heat::Formula([5.31e-06, 1.59e-08, -4.07e-11, 1.28e-06, 1.32e-09, 0.27]),
        span: [380.0, 2500.0],
        loss: 2.01e-04,
        source: MAKER,
    },
    Glass {
        name: "N-SF11",
        dispersion: Dispersion::Sellmeier(&[
            [1.73759695, 0.013188707],
            [0.313747346, 0.0623068142],
            [1.89878101, 155.23629],
        ]),
        heat: Heat::Formula([-3.56e-06, 9.2e-09, -2.1e-11, 9.65e-07, 1.44e-09, 0.294]),
        span: [370.0, 2500.0],
        loss: 8.90e-04,
        source: MAKER,
    },
    Glass {
        name: "N-SF6",
        dispersion: Dispersion::Sellmeier(&[
            [1.77931763, 0.0133714182],
            [0.338149866, 0.0617533621],
            [2.08734474, 174.01759],
        ]),
        heat: Heat::Formula([-4.93e-06, 7.02e-09, -2.4e-11, 9.84e-07, 1.54e-09, 0.29]),
        span: [370.0, 2500.0],
        loss: 1.14e-03,
        source: MAKER,
    },
    Glass {
        name: "N-LASF9",
        dispersion: Dispersion::Sellmeier(&[
            [2.00029547, 0.0121426017],
            [0.298926886, 0.0538736236],
            [1.80691843, 156.530829],
        ]),
        heat: Heat::Formula([1.05e-06, 1.02e-08, -2.38e-11, 9.19e-07, 1.18e-09, 0.257]),
        span: [365.0, 2500.0],
        loss: 1.14e-03,
        source: MAKER,
    },
    Glass {
        name: "Fused silica",
        dispersion: Dispersion::Sellmeier(&[
            [0.6961663, 0.004679148258],
            [0.4079426, 0.013512063074],
            [0.8974794, 97.934002537921],
        ]),
        heat: Heat::Unknown,
        span: [210.0, 3710.0],
        loss: 0.0,
        source: "I. H. Malitson, J. Opt. Soc. Am. 55, 1205 (1965)",
    },
    Glass {
        name: "Calcium fluoride",
        dispersion: Dispersion::Sellmeier(&[
            [0.5675888, 0.002526429988],
            [0.4710914, 0.010078332803],
            [3.8484723, 1200.5559729216],
        ]),
        heat: Heat::Unknown,
        span: [230.0, 9700.0],
        loss: 0.0,
        source: "I. H. Malitson, Appl. Opt. 2, 1103 (1963)",
    },
    Glass {
        name: "Magnesium fluoride",
        dispersion: Dispersion::Sellmeier(&[
            [0.48755108, 0.001882178397],
            [0.39875031, 0.008951888472],
            [2.3120353, 566.135591308816],
        ]),
        heat: Heat::Unknown,
        span: [200.0, 7000.0],
        loss: 0.0,
        source: "M. J. Dodge, Appl. Opt. 23, 1980 (1984), ordinary ray",
    },
    Glass {
        name: "Sapphire",
        dispersion: Dispersion::Sellmeier(&[
            [1.4313493, 0.005279926102],
            [0.65054713, 0.014238264706],
            [5.3414021, 325.017834119001],
        ]),
        heat: Heat::Unknown,
        span: [200.0, 5000.0],
        loss: 0.0,
        source: "I. H. Malitson and M. J. Dodge, J. Opt. Soc. Am. 62, 1405 (1972), ordinary ray",
    },
    Glass {
        name: "Water",
        dispersion: Dispersion::Sellmeier(&[
            [0.5684027565, 0.005101829712],
            [0.1726177391, 0.01821153936],
            [0.02086189578, 0.02620722293],
            [0.1130748688, 10.69792721],
        ]),
        heat: Heat::Unknown,
        span: [182.0, 1129.0],
        loss: 0.0,
        source: "M. Daimon and A. Masumura, Appl. Opt. 46, 3811 (2007), at 20 \u{b0}C",
    },
    Glass {
        name: "PMMA",
        dispersion: Dispersion::Sellmeier(&[[1.1819, 0.011313]]),
        heat: Heat::Unknown,
        span: [436.8, 1052.0],
        loss: 0.0,
        source: POLY,
    },
    Glass {
        name: "Polycarbonate",
        dispersion: Dispersion::Sellmeier(&[[1.4182, 0.021304]]),
        heat: Heat::Unknown,
        span: [436.8, 1052.0],
        loss: 0.0,
        source: POLY,
    },
    Glass {
        name: "Polystyrene",
        dispersion: Dispersion::Sellmeier(&[[1.4435, 0.020216]]),
        heat: Heat::Unknown,
        span: [436.8, 1052.0],
        loss: 0.0,
        source: POLY,
    },
];
