// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the lens is to do, and the search for one that does it better.

use crate::lens::optics::glass::{LINE_C, LINE_D, LINE_F};
use crate::lens::optics::lens::improve::{Improved, Wish};
use crate::lens::optics::lens::rows::LensRow;
use crate::lens::optics::lens::Beam;
use crate::lens::optics::OpticsError;

/// Lenses tried in the wide search.
const TRIES: usize = 300;
/// The least glass and the least air at any place, mm, for a lens of
/// `PER_FOCAL` times that focal length and more.
const LEAST: [f64; 2] = [1.0, 0.1];
const PER_FOCAL: f64 = 0.02;

/// The light the lens is made for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Light {
    /// Of the beam, mm; 0: what the stop lets through.
    pub width: f64,
    /// To the edge of the picture, rad.
    pub angle: f64,
    /// Of one colour, else of the three of daylight.
    pub one: bool,
    pub conics: bool,
    pub glasses: bool,
    pub wide: bool,
}

/// What is known of a lens near its axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Facts {
    pub focal: f64,
    pub f_number: f64,
    /// Behind the last surface.
    pub back_focus: f64,
    pub pupil: f64,
}

pub(super) fn facts(row: &LensRow) -> Option<Facts> {
    let system = row.system().ok()?;
    let first = system
        .first_order(&Beam::parallel(0.0), &system.colour(LINE_D).ok()?)
        .ok()?;
    let last = *row.places().last()?;
    let sound = first.focal.is_finite() && first.back_focus.is_finite();
    sound.then_some(Facts {
        focal: first.focal,
        f_number: first.f_number,
        back_focus: first.back_focus - last,
        pupil: 2.0 * first.pupil,
    })
}

fn key(e: &OpticsError) -> &'static str {
    match e {
        OpticsError::Stopped => "err_lens_stopped",
        _ => "err_lens_no_better",
    }
}

fn wish(row: &LensRow, light: &Light) -> Result<Wish, &'static str> {
    let now = facts(row).ok_or("err_lens_no_focus")?;
    let width = if light.width > 0.0 {
        light.width
    } else {
        now.pupil
    };
    let nm = match light.one {
        true => vec![LINE_D],
        false => vec![LINE_D, LINE_F, LINE_C],
    };
    // A small lens has thin glass.
    let least = LEAST.map(|v| v.min(PER_FOCAL * now.focal.abs()));
    Ok(Wish {
        focal: now.focal,
        beam: Beam::parallel(width),
        angle: light.angle,
        nm,
        radii: true,
        distances: true,
        conics: light.conics,
        glasses: light.glasses,
        least_glass: least[0],
        least_air: least[1],
        tries: if light.wide { TRIES } else { 0 },
        seed: 1,
    })
}

/// Smaller spots at the same focal length.
pub(super) fn better(row: &LensRow, light: &Light) -> Result<Improved, &'static str> {
    let wish = wish(row, light)?;
    let found = wish.improve(row, &mut |_, _| {}, &kangal_kernel::interrupt::stopped);
    found.map_err(|e| key(&e))
}

/// The faces just as large as the light needs them.
pub(super) fn fit(row: &mut LensRow, light: &Light) -> Result<(), &'static str> {
    let mut new = row.clone();
    wish(row, light)?
        .fit_diameters(&mut new)
        .map_err(|e| key(&e))?;
    *row = new;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lens::optics::lens::rows::Row;

    /// Two equal radii gather light worse than the best bent lens; the focal
    /// length stays.
    #[test]
    fn a_plain_lens_gets_better_and_keeps_its_focal_length() {
        let row = LensRow {
            rows: vec![
                Row::new(102.0, 4.0, "N-BK7", 25.0),
                Row::new(-102.0, 0.0, "", 25.0),
            ],
            stop: 0,
        };
        let light = Light {
            one: true,
            ..Light::default()
        };
        let before = facts(&row).unwrap();
        let made = better(&row, &light).unwrap();
        assert!(made.after < 0.9 * made.before, "{made:?}");
        let after = facts(&made.row).unwrap();
        assert!((after.focal / before.focal - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_window_has_no_focus() {
        let flat = LensRow {
            rows: vec![
                Row::new(0.0, 4.0, "N-BK7", 25.0),
                Row::new(0.0, 0.0, "", 25.0),
            ],
            stop: 0,
        };
        assert_eq!(facts(&flat), None);
        assert!(better(&flat, &Light::default()).is_err());
    }
}
