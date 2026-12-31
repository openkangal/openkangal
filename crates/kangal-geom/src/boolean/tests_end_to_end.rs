// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tubes put end to end whose directions or places differ a little: typed
//! numbers instead of picked ones.

use super::{unite, BooleanResult};
use crate::check::check_solid_deep;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::make_cylinder;
use crate::testing::cyl;
use glam::DVec3;

const R: f64 = 16.5;

fn joined(lean: f64, aside: f64, radius: f64) -> Result<(), String> {
    let a = cyl([0.0; 3], R, 50.0);
    let out = DVec3::new(lean, 0.0, 1.0).normalize();
    let f = Frame::new(DVec3::new(aside, 0.0, 50.0), out, DVec3::Y).unwrap();
    let b = make_cylinder(&f, radius, 40.0).unwrap();
    let s = match unite(&a, &b) {
        Ok(BooleanResult::Solid { solid, .. }) => solid,
        Ok(_) => return Err("nothing".into()),
        Err(e) => return Err(format!("{e}: {e:?}").chars().take(300).collect()),
    };
    check_solid_deep(&s).map_err(|d| format!("{d:?}"))?;
    if s.lumps.len() != 1 {
        return Err(format!("{} lumps", s.lumps.len()));
    }
    let v = |s| solid_properties(s).unwrap().volume;
    // Both overlap in a wedge as high as the lean makes it.
    let wedge = 2.0 / 3.0 * R.powi(3) * lean.abs();
    let off = v(&s) + wedge - v(&a) - v(&b);
    if off.abs() > 1e-3 + 40.0 * lean * lean * R.powi(2) {
        return Err(format!("{off} too much"));
    }
    Ok(())
}

#[test]
fn tubes_that_lean_a_little_are_joined() {
    let mut wrong = Vec::new();
    for lean in [
        1e-8, 1e-6, 1e-5, 3e-5, 1e-4, 2.5e-4, 3e-4, 5e-4, 1e-3, 1e-2, -1e-4,
    ] {
        if let Err(e) = joined(lean, 0.0, R) {
            wrong.push(format!("lean {lean}: {e}"));
        }
    }
    // Steps of one to ten tolerances leave a sliver: refused by name.
    let thin = [
        joined(1e-7, 0.0, R),
        joined(0.0, 1e-6, R),
        joined(0.0, 1e-5, R),
        joined(0.0, 0.0, R + 1e-6),
    ];
    for made in thin {
        assert!(made.is_err_and(|e| e.contains("Touching")));
    }
    for aside in [1e-7, 2e-5, 1e-4, 1e-3] {
        if let Err(e) = joined(0.0, aside, R) {
            wrong.push(format!("aside {aside}: {e}"));
        }
        if let Err(e) = joined(0.0, 0.0, R + aside) {
            wrong.push(format!("wider {aside}: {e}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
