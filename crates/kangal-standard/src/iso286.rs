// SPDX-License-Identifier: AGPL-3.0-or-later
//! ISO 286 limits and fits for nominal sizes up to 500 mm: the standard
//! tolerance grades IT1 to IT18 and the fundamental deviations of the common
//! hole (A to H, JS, K, M, N, P, R, S, T, U, X) and shaft (a to h, j, js, k,
//! m, n, p, r, s, t, u, x) positions. [`deviations`] turns a class such as "H7" or "g6" and a
//! size into the upper and lower deviations in millimetres, [`play`] a fit
//! such as "H7/g6" into the least and the greatest play of its two parts.
//!
//! j is held in its grades 5 to 7, t above 24 mm, where it begins, and x up to
//! 40 mm: as far as two open tables say the same (docs/design/drafting.md). A
//! size outside is told with those the position has ([`FitError::Sizes`]).
//!
//! The other positions of the standard (cd, ef, fg, v, y to zc, their holes and
//! J) are known by name only: no rule gives their values to the micrometre, and
//! the printed tables are the standard's own. They are told apart from letters
//! that do not exist ([`FitError::NoValues`]), so that a class can be written
//! and its deviations typed.
//!
//! The tables hold the published values in micrometres; hole deviations
//! above H come from the shaft ones by the standard's general and special
//! rules (ES = -ei, plus the delta for fine grades).

/// Upper bounds of the main size ranges in millimetres (each range excludes
/// its lower bound and includes its upper one; the first starts at 0).
const MAIN: [f64; 13] = [
    3.0, 6.0, 10.0, 18.0, 30.0, 50.0, 80.0, 120.0, 180.0, 250.0, 315.0, 400.0, 500.0,
];

/// Upper bounds of the intermediate ranges, used by a, b, c, r and s.
const SUB: [f64; 23] = [
    3.0, 6.0, 10.0, 18.0, 30.0, 40.0, 50.0, 65.0, 80.0, 100.0, 120.0, 140.0, 160.0, 180.0, 200.0,
    225.0, 250.0, 280.0, 315.0, 355.0, 400.0, 450.0, 500.0,
];

/// Upper bounds of the finest ranges, used by t, u and x.
const FINE: [f64; 25] = [
    3.0, 6.0, 10.0, 14.0, 18.0, 24.0, 30.0, 40.0, 50.0, 65.0, 80.0, 100.0, 120.0, 140.0, 160.0,
    180.0, 200.0, 225.0, 250.0, 280.0, 315.0, 355.0, 400.0, 450.0, 500.0,
];

/// Standard tolerance grades IT1 to IT18 in micrometres, per main range.
const IT: [[f64; 13]; 18] = [
    [
        0.8, 1.0, 1.0, 1.2, 1.5, 1.5, 2.0, 2.5, 3.5, 4.5, 6.0, 7.0, 8.0,
    ],
    [
        1.2, 1.5, 1.5, 2.0, 2.5, 2.5, 3.0, 4.0, 5.0, 7.0, 8.0, 9.0, 10.0,
    ],
    [
        2.0, 2.5, 2.5, 3.0, 4.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 13.0, 15.0,
    ],
    [
        3.0, 4.0, 4.0, 5.0, 6.0, 7.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0,
    ],
    [
        4.0, 5.0, 6.0, 8.0, 9.0, 11.0, 13.0, 15.0, 18.0, 20.0, 23.0, 25.0, 27.0,
    ],
    [
        6.0, 8.0, 9.0, 11.0, 13.0, 16.0, 19.0, 22.0, 25.0, 29.0, 32.0, 36.0, 40.0,
    ],
    [
        10.0, 12.0, 15.0, 18.0, 21.0, 25.0, 30.0, 35.0, 40.0, 46.0, 52.0, 57.0, 63.0,
    ],
    [
        14.0, 18.0, 22.0, 27.0, 33.0, 39.0, 46.0, 54.0, 63.0, 72.0, 81.0, 89.0, 97.0,
    ],
    [
        25.0, 30.0, 36.0, 43.0, 52.0, 62.0, 74.0, 87.0, 100.0, 115.0, 130.0, 140.0, 155.0,
    ],
    [
        40.0, 48.0, 58.0, 70.0, 84.0, 100.0, 120.0, 140.0, 160.0, 185.0, 210.0, 230.0, 250.0,
    ],
    [
        60.0, 75.0, 90.0, 110.0, 130.0, 160.0, 190.0, 220.0, 250.0, 290.0, 320.0, 360.0, 400.0,
    ],
    [
        100.0, 120.0, 150.0, 180.0, 210.0, 250.0, 300.0, 350.0, 400.0, 460.0, 520.0, 570.0, 630.0,
    ],
    [
        140.0, 180.0, 220.0, 270.0, 330.0, 390.0, 460.0, 540.0, 630.0, 720.0, 810.0, 890.0, 970.0,
    ],
    [
        250.0, 300.0, 360.0, 430.0, 520.0, 620.0, 740.0, 870.0, 1000.0, 1150.0, 1300.0, 1400.0,
        1550.0,
    ],
    [
        400.0, 480.0, 580.0, 700.0, 840.0, 1000.0, 1200.0, 1400.0, 1600.0, 1850.0, 2100.0, 2300.0,
        2500.0,
    ],
    [
        600.0, 750.0, 900.0, 1100.0, 1300.0, 1600.0, 1900.0, 2200.0, 2500.0, 2900.0, 3200.0,
        3600.0, 4000.0,
    ],
    [
        1000.0, 1200.0, 1500.0, 1800.0, 2100.0, 2500.0, 3000.0, 3500.0, 4000.0, 4600.0, 5200.0,
        5700.0, 6300.0,
    ],
    [
        1400.0, 1800.0, 2200.0, 2700.0, 3300.0, 3900.0, 4600.0, 5400.0, 6300.0, 7200.0, 8100.0,
        8900.0, 9700.0,
    ],
];

/// Upper deviations es of shafts a, b and c (µm), per intermediate range.
const ES_A: [f64; 23] = [
    -270.0, -270.0, -280.0, -290.0, -300.0, -310.0, -320.0, -340.0, -360.0, -380.0, -410.0, -460.0,
    -520.0, -580.0, -660.0, -740.0, -820.0, -920.0, -1050.0, -1200.0, -1350.0, -1500.0, -1650.0,
];
const ES_B: [f64; 23] = [
    -140.0, -140.0, -150.0, -150.0, -160.0, -170.0, -180.0, -190.0, -200.0, -220.0, -240.0, -260.0,
    -280.0, -310.0, -340.0, -380.0, -420.0, -480.0, -540.0, -600.0, -680.0, -760.0, -840.0,
];
const ES_C: [f64; 23] = [
    -60.0, -70.0, -80.0, -95.0, -110.0, -120.0, -130.0, -140.0, -150.0, -170.0, -180.0, -200.0,
    -210.0, -230.0, -240.0, -260.0, -280.0, -300.0, -330.0, -360.0, -400.0, -440.0, -480.0,
];
/// Upper deviations es of shafts d, e, f and g (µm), per main range.
const ES_D: [f64; 13] = [
    -20.0, -30.0, -40.0, -50.0, -65.0, -80.0, -100.0, -120.0, -145.0, -170.0, -190.0, -210.0,
    -230.0,
];
const ES_E: [f64; 13] = [
    -14.0, -20.0, -25.0, -32.0, -40.0, -50.0, -60.0, -72.0, -85.0, -100.0, -110.0, -125.0, -135.0,
];
const ES_F: [f64; 13] = [
    -6.0, -10.0, -13.0, -16.0, -20.0, -25.0, -30.0, -36.0, -43.0, -50.0, -56.0, -62.0, -68.0,
];
const ES_G: [f64; 13] = [
    -2.0, -4.0, -5.0, -6.0, -7.0, -9.0, -10.0, -12.0, -14.0, -15.0, -17.0, -18.0, -20.0,
];
/// Lower deviations ei of shafts k (grades 4 to 7), m, n and p (µm), per
/// main range.
const EI_K: [f64; 13] = [
    0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0, 5.0,
];
const EI_M: [f64; 13] = [
    2.0, 4.0, 6.0, 7.0, 8.0, 9.0, 11.0, 13.0, 15.0, 17.0, 20.0, 21.0, 23.0,
];
const EI_N: [f64; 13] = [
    4.0, 8.0, 10.0, 12.0, 15.0, 17.0, 20.0, 23.0, 27.0, 31.0, 34.0, 37.0, 40.0,
];
const EI_P: [f64; 13] = [
    6.0, 12.0, 15.0, 18.0, 22.0, 26.0, 32.0, 37.0, 43.0, 50.0, 56.0, 62.0, 68.0,
];
/// Lower deviations ei of shafts r and s (µm), per intermediate range.
const EI_R: [f64; 23] = [
    10.0, 15.0, 19.0, 23.0, 28.0, 34.0, 34.0, 41.0, 43.0, 51.0, 54.0, 63.0, 65.0, 68.0, 77.0, 80.0,
    84.0, 94.0, 98.0, 108.0, 114.0, 126.0, 132.0,
];
const EI_S: [f64; 23] = [
    14.0, 19.0, 23.0, 28.0, 35.0, 43.0, 43.0, 53.0, 59.0, 71.0, 79.0, 92.0, 100.0, 108.0, 122.0,
    130.0, 140.0, 158.0, 170.0, 190.0, 208.0, 232.0, 252.0,
];
/// Lower deviations ei of shaft j (µm), per main range: of the grades 5 and 6,
/// and of 7.
const EI_J: [[f64; 13]; 2] = [
    [
        -2.0, -2.0, -2.0, -3.0, -4.0, -5.0, -7.0, -9.0, -11.0, -13.0, -16.0, -18.0, -20.0,
    ],
    [
        -4.0, -4.0, -5.0, -6.0, -8.0, -10.0, -12.0, -15.0, -18.0, -21.0, -26.0, -28.0, -32.0,
    ],
];
/// Lower deviations ei of shafts t, u and x (µm), per finest range: t from the
/// range above 24 mm on, x as far as it is held.
const T_FROM: usize = 6;
const EI_T: [f64; 19] = [
    41.0, 48.0, 54.0, 66.0, 75.0, 91.0, 104.0, 122.0, 134.0, 146.0, 166.0, 180.0, 196.0, 218.0,
    240.0, 268.0, 294.0, 330.0, 360.0,
];
const EI_U: [f64; 25] = [
    18.0, 23.0, 28.0, 33.0, 33.0, 41.0, 48.0, 60.0, 70.0, 87.0, 102.0, 124.0, 144.0, 170.0, 190.0,
    210.0, 236.0, 258.0, 284.0, 315.0, 350.0, 390.0, 435.0, 490.0, 540.0,
];
const EI_X: [f64; 8] = [20.0, 28.0, 34.0, 40.0, 45.0, 54.0, 64.0, 80.0];

/// Why a tolerance class could not be looked up.
#[derive(Clone, Debug, PartialEq)]
pub enum FitError {
    /// Not a letter position followed by a grade, e.g. "H7".
    Syntax(String),
    /// A position this table does not hold.
    Position(String),
    /// A position of the standard whose deviations are not held here, or a class
    /// of it when others are.
    NoValues(String),
    /// A position held only for sizes above `over` and up to `to`, mm.
    Sizes {
        position: String,
        over: f64,
        to: f64,
    },
    /// A grade outside IT1 to IT18.
    Grade(u32),
    /// A size of zero, negative, or above 500 mm.
    Size,
}

impl std::fmt::Display for FitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FitError::Syntax(s) => write!(f, "'{s}' is not a tolerance class like H7 or g6"),
            FitError::Position(s) => write!(f, "tolerance position '{s}' is not supported"),
            FitError::NoValues(s) => write!(
                f,
                "the deviations of position '{s}' are not held here: type those of your table"
            ),
            FitError::Sizes { position, over, to } => write!(
                f,
                "the deviations of position '{position}' are held above {over} up to {to} mm: \
                 type those of your table"
            ),
            FitError::Grade(g) => write!(f, "grade IT{g} is outside IT1 to IT18"),
            FitError::Size => write!(f, "ISO 286 sizes run above 0 up to 500 mm"),
        }
    }
}

impl std::error::Error for FitError {}

/// The positions of the standard whose deviations are not held here, as
/// shafts; their holes are written with capitals.
const NAMED: [&str; 10] = ["cd", "ef", "fg", "j", "v", "y", "z", "za", "zb", "zc"];

/// Why position `pos` has no deviations: not held, or no position at all.
fn unknown(pos: &str) -> FitError {
    let lower = pos.to_ascii_lowercase();
    let one_case = pos == lower || pos == pos.to_ascii_uppercase();
    match one_case && NAMED.contains(&lower.as_str()) {
        true => FitError::NoValues(pos.into()),
        false => FitError::Position(pos.into()),
    }
}

/// A parsed tolerance class: its position letters and grade.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToleranceClass {
    /// "H", "js", "K" ... (upper case is a hole, lower case a shaft).
    pub position: String,
    pub grade: u32,
}

impl ToleranceClass {
    pub fn parse(s: &str) -> Result<ToleranceClass, FitError> {
        let s = s.trim();
        let split = s
            .find(|c: char| c.is_ascii_digit())
            .ok_or_else(|| FitError::Syntax(s.into()))?;
        let (pos, grade) = s.split_at(split);
        if pos.is_empty() || !pos.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err(FitError::Syntax(s.into()));
        }
        let grade: u32 = grade.parse().map_err(|_| FitError::Syntax(s.into()))?;
        Ok(ToleranceClass {
            position: pos.into(),
            grade,
        })
    }

    pub fn is_hole(&self) -> bool {
        self.position
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase())
    }
}

fn main_index(size: f64) -> Result<usize, FitError> {
    index(size, &MAIN)
}

fn sub_index(size: f64) -> Result<usize, FitError> {
    index(size, &SUB)
}

/// The lower deviation ei of shaft t, u or x, µm.
fn tight(pos: &str, size: f64) -> Result<f64, FitError> {
    let at = index(size, &FINE)?;
    let (from, values) = match pos {
        "t" => (T_FROM, &EI_T[..]),
        "u" => (0, &EI_U[..]),
        _ => (0, &EI_X[..]),
    };
    let own = at.checked_sub(from).and_then(|i| values.get(i));
    own.copied().ok_or_else(|| FitError::Sizes {
        position: pos.into(),
        over: if from == 0 { 0.0 } else { FINE[from - 1] },
        to: FINE[from + values.len() - 1],
    })
}

fn index(size: f64, bounds: &[f64]) -> Result<usize, FitError> {
    if !(size > 0.0) || size > 500.0 {
        return Err(FitError::Size);
    }
    Ok(bounds
        .iter()
        .position(|b| size <= *b + 1e-9)
        .unwrap_or(bounds.len() - 1))
}

/// The standard tolerance ITn for a nominal size, in micrometres.
pub fn it_grade(grade: u32, size: f64) -> Result<f64, FitError> {
    if !(1..=18).contains(&grade) {
        return Err(FitError::Grade(grade));
    }
    Ok(IT[grade as usize - 1][main_index(size)?])
}

/// The deviations of a shaft class, (es, ei) in micrometres.
fn shaft_um(pos: &str, grade: u32, size: f64) -> Result<(f64, f64), FitError> {
    let it = it_grade(grade, size)?;
    let m = main_index(size)?;
    let s = sub_index(size)?;
    let upper = |es: f64| Ok((es, es - it));
    let lower = |ei: f64| Ok((ei + it, ei));
    match pos {
        "a" => upper(ES_A[s]),
        "b" => upper(ES_B[s]),
        "c" => upper(ES_C[s]),
        "d" => upper(ES_D[m]),
        "e" => upper(ES_E[m]),
        "f" => upper(ES_F[m]),
        "g" => upper(ES_G[m]),
        "h" => upper(0.0),
        "js" => {
            // Exactly half since the edition of 2010; that of 1988 rounded
            // an odd zone of the grades 7 to 11 down first.
            Ok((it / 2.0, -it / 2.0))
        }
        "j" => match grade {
            5 | 6 => lower(EI_J[0][m]),
            7 => lower(EI_J[1][m]),
            _ => Err(FitError::NoValues(format!("j{grade}"))),
        },
        "k" => lower(if (4..=7).contains(&grade) {
            EI_K[m]
        } else {
            0.0
        }),
        "m" => lower(EI_M[m]),
        "n" => lower(EI_N[m]),
        "p" => lower(EI_P[m]),
        "r" => lower(EI_R[s]),
        "s" => lower(EI_S[s]),
        "t" | "u" | "x" => lower(tight(pos, size)?),
        _ => Err(unknown(pos)),
    }
}

/// The deviations of a hole class, (ES, EI) in micrometres.
fn hole_um(pos: &str, grade: u32, size: f64) -> Result<(f64, f64), FitError> {
    let it = it_grade(grade, size)?;
    let shaft = pos.to_ascii_lowercase();
    match pos {
        // General rule: the hole is the mirror of the shaft about zero.
        "A" | "B" | "C" | "D" | "E" | "F" | "G" | "H" => {
            let (es, _) = shaft_um(&shaft, grade, size)?;
            Ok((-es + it, -es))
        }
        "JS" => {
            // Exactly half since the edition of 2010; that of 1988 rounded
            // an odd zone of the grades 7 to 11 down first.
            Ok((it / 2.0, -it / 2.0))
        }
        "K" | "M" | "N" | "P" | "R" | "S" | "T" | "U" | "X" => {
            let m = main_index(size)?;
            let s = sub_index(size)?;
            let ei = match pos {
                "K" => EI_K[m],
                "M" => EI_M[m],
                "N" => EI_N[m],
                "P" => EI_P[m],
                "R" => EI_R[s],
                "S" => EI_S[s],
                _ => tight(&shaft, size)?,
            };
            // Special rule: fine grades add delta = ITn - IT(n-1), except in
            // the smallest range.
            let fine = match pos {
                "K" | "M" | "N" => grade <= 8,
                _ => grade <= 7,
            };
            let delta = if fine && size > 3.0 && grade > 1 {
                it - it_grade(grade - 1, size)?
            } else {
                0.0
            };
            let es = match pos {
                // The one value of the standard that leaves its own rule.
                "M" if grade == 6 && size > 250.0 && size <= 315.0 => -9.0,
                "K" if !fine || size <= 3.0 => 0.0,
                "N" if !fine && size > 3.0 => 0.0,
                _ => -ei + delta,
            };
            Ok((es, es - it))
        }
        _ => Err(unknown(pos)),
    }
}

/// The (upper, lower) deviations of a tolerance class at a nominal size, in
/// millimetres: "H7" at 25 gives (0.021, 0), "g6" at 25 gives
/// (-0.007, -0.020).
pub fn deviations(class: &str, size: f64) -> Result<(f64, f64), FitError> {
    let c = ToleranceClass::parse(class)?;
    let (up, lo) = if c.is_hole() {
        hole_um(&c.position, c.grade, size)?
    } else {
        shaft_um(&c.position, c.grade, size)?
    };
    // The tables are in whole or half micrometres; round away float noise.
    let mm = |v: f64| (v * 10.0).round() / 10_000.0;
    Ok((mm(up), mm(lo)))
}

/// A fit such as "H7/g6": the hole's and the shaft's deviations.
pub fn fit(fit: &str, size: f64) -> Result<((f64, f64), (f64, f64)), FitError> {
    let (h, s) = fit
        .split_once('/')
        .ok_or_else(|| FitError::Syntax(fit.into()))?;
    Ok((deviations(h, size)?, deviations(s, size)?))
}

/// How two parts of a fit go together: the smallest hole on the largest
/// shaft and the other way round, mm. Below zero the shaft is the larger one
/// and is pressed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play {
    pub least: f64,
    pub greatest: f64,
}

/// The play of a fit such as "H7/g6" at a nominal size.
pub fn play(of: &str, size: f64) -> Result<Play, FitError> {
    let (hole, shaft) = of
        .split_once('/')
        .ok_or_else(|| FitError::Syntax(of.into()))?;
    let is_hole = |c: &str| ToleranceClass::parse(c).map(|c| c.is_hole());
    if !is_hole(hole)? || is_hole(shaft)? {
        return Err(FitError::Syntax(of.into()));
    }
    let ((hole_up, hole_low), (up, low)) = fit(of, size)?;
    // Float noise of the difference, far below the tables.
    let mm = |v: f64| (v * 10_000.0).round() / 10_000.0;
    Ok(Play {
        least: mm(hole_low - up),
        greatest: mm(hole_up - low),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn um(v: (f64, f64)) -> (i64, i64) {
        ((v.0 * 1000.0).round() as i64, (v.1 * 1000.0).round() as i64)
    }

    #[test]
    fn grades_follow_the_table() {
        assert_eq!(it_grade(7, 25.0), Ok(21.0));
        assert_eq!(it_grade(6, 10.0), Ok(9.0));
        assert_eq!(it_grade(11, 500.0), Ok(400.0));
        assert_eq!(it_grade(19, 10.0), Err(FitError::Grade(19)));
        assert_eq!(it_grade(7, 600.0), Err(FitError::Size));
    }

    #[test]
    fn common_hole_classes() {
        assert_eq!(um(deviations("H7", 25.0).unwrap()), (21, 0));
        assert_eq!(um(deviations("H8", 50.0).unwrap()), (39, 0));
        assert_eq!(um(deviations("F8", 20.0).unwrap()), (53, 20));
        assert_eq!(um(deviations("K7", 25.0).unwrap()), (6, -15));
        assert_eq!(um(deviations("M7", 25.0).unwrap()), (0, -21));
        assert_eq!(um(deviations("N7", 25.0).unwrap()), (-7, -28));
        assert_eq!(um(deviations("P7", 25.0).unwrap()), (-14, -35));
        assert_eq!(um(deviations("S7", 25.0).unwrap()), (-27, -48));
        assert_eq!(um(deviations("N9", 25.0).unwrap()), (0, -52));
        assert_eq!(um(deviations("K7", 2.0).unwrap()), (0, -10));
        let half = |class, size| deviations(class, size).unwrap().0 * 1000.0;
        for (class, size, want) in [("JS7", 25.0, 10.5), ("js7", 45.0, 12.5), ("js9", 5.0, 15.0)] {
            assert!((half(class, size) - want).abs() < 1e-9, "{class} {size}");
        }
        assert_eq!(um(deviations("M6", 300.0).unwrap()), (-9, -41));
    }

    #[test]
    fn common_shaft_classes() {
        assert_eq!(um(deviations("g6", 25.0).unwrap()), (-7, -20));
        assert_eq!(um(deviations("h6", 25.0).unwrap()), (0, -13));
        assert_eq!(um(deviations("f7", 40.0).unwrap()), (-25, -50));
        assert_eq!(um(deviations("k6", 25.0).unwrap()), (15, 2));
        assert_eq!(um(deviations("n6", 25.0).unwrap()), (28, 15));
        assert_eq!(um(deviations("p6", 25.0).unwrap()), (35, 22));
        assert_eq!(um(deviations("s6", 60.0).unwrap()), (72, 53));
        assert_eq!(um(deviations("js6", 25.0).unwrap()), (7, -7));
    }

    #[test]
    fn fits_and_errors() {
        let (h, s) = fit("H7/g6", 25.0).unwrap();
        assert_eq!(um(h), (21, 0));
        assert_eq!(um(s), (-7, -20));
        assert!(matches!(deviations("Q7", 10.0), Err(FitError::Position(_))));
        assert!(matches!(deviations("7H", 10.0), Err(FitError::Syntax(_))));
        assert!(matches!(fit("H7", 10.0), Err(FitError::Syntax(_))));
    }

    #[test]
    fn a_fit_has_its_least_and_greatest_play() {
        let of = |f: &str| play(f, 25.0).map(|p| um((p.least, p.greatest)));
        assert_eq!(of("H7/g6"), Ok((7, 41)));
        // Between the two, and pressed.
        assert_eq!(of("H7/k6"), Ok((-15, 19)));
        assert_eq!(of("H7/p6"), Ok((-35, -1)));
        // Two holes, or the shaft first, are no fit.
        for wrong in ["H7/G6", "g6/H7", "H7"] {
            assert!(matches!(of(wrong), Err(FitError::Syntax(_))), "{wrong}");
        }
    }

    /// Limits from open tables of a maker of tools and one of couplings, at sizes on
    /// both sides of a step.
    #[test]
    fn the_tight_classes_have_their_own_steps() {
        let of = |class: &str, size| deviations(class, size).map(um);
        for (class, size, expected) in [
            ("j6", 25.0, (9, -4)),
            ("j6", 40.0, (11, -5)),
            ("j6", 280.0, (16, -16)),
            ("j7", 450.0, (31, -32)),
            ("j5", 3.0, (2, -2)),
            ("t6", 24.1, (54, 41)),
            ("t6", 150.0, (159, 134)),
            ("t6", 500.0, (400, 360)),
            ("u6", 24.0, (54, 41)),
            ("u6", 30.0, (61, 48)),
            ("u6", 31.0, (76, 60)),
            ("u6", 45.0, (86, 70)),
            ("u6", 70.0, (121, 102)),
            ("u6", 210.0, (287, 258)),
            ("x6", 14.0, (51, 40)),
            ("x6", 15.0, (56, 45)),
            ("x6", 28.0, (77, 64)),
            ("U7", 45.0, (-61, -86)),
            ("P7", 45.0, (-17, -42)),
            ("R7", 70.0, (-32, -62)),
            ("r6", 120.0, (76, 54)),
            ("r6", 125.0, (88, 63)),
        ] {
            assert_eq!(of(class, size), Ok(expected), "{class} at {size}");
        }
        let play = |fit, size| play(fit, size).map(|p| um((p.least, p.greatest)));
        assert_eq!(play("H7/j6", 40.0), Ok((-11, 30)));
        assert_eq!(play("H7/u6", 45.0), Ok((-86, -45)));
        assert_eq!(play("U7/h6", 45.0), Ok((-86, -45)));
        assert_eq!(play("H7/x6", 28.0), Ok((-77, -43)));
    }

    #[test]
    fn a_position_names_the_sizes_it_has() {
        let sizes = |class: &str, size| match deviations(class, size) {
            Err(FitError::Sizes { over, to, .. }) => [over, to],
            other => panic!("{class} at {size}: {other:?}"),
        };
        assert_eq!(sizes("t6", 24.0), [24.0, 500.0]);
        assert_eq!(sizes("T7", 10.0), [24.0, 500.0]);
        assert_eq!(sizes("x6", 41.0), [0.0, 40.0]);
        assert_eq!(deviations("u6", 501.0), Err(FitError::Size));
        assert_eq!(deviations("u19", 50.0), Err(FitError::Grade(19)));
    }

    /// Above 30 mm t, u and x lie near IT7 and 0.63, 1 and 1.6 times the middle of
    /// the range: a wrong digit would stand out.
    #[test]
    fn the_tight_classes_follow_their_rule() {
        for (i, to) in FINE.iter().enumerate().skip(T_FROM + 1) {
            let middle = (FINE[i - 1] * to).sqrt();
            for (pos, part) in [("t", 0.63), ("u", 1.0), ("x", 1.6)] {
                let Ok(ei) = tight(pos, *to) else {
                    continue;
                };
                let rule = it_grade(7, *to).unwrap() + part * middle;
                let near = (ei - rule).abs() <= 1.5 + 0.02 * rule;
                assert!(near, "{pos} up to {to}: {ei} for {rule}");
            }
        }
    }

    #[test]
    fn letters_without_values_are_told_from_letters_that_do_not_exist() {
        for class in ["j8", "z6", "v5", "zc9", "J7", "Z7", "CD8", "FG6"] {
            let why = deviations(class, 25.0);
            assert!(
                matches!(why, Err(FitError::NoValues(_))),
                "{class}: {why:?}"
            );
        }
        for class in ["Q7", "i6", "Zc9", "w6"] {
            let why = deviations(class, 25.0);
            assert!(
                matches!(why, Err(FitError::Position(_))),
                "{class}: {why:?}"
            );
        }
    }
}
