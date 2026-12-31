// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::{Medium, Wall};

/// Air of the worked examples.
fn air() -> Gas {
    Gas {
        density: 1.204,
        speed: (1.4f64 * 101_325.0 / 1.204).sqrt(),
        viscosity: 1.825e-5,
        kappa: 1.4,
        prandtl: 0.71,
    }
}

fn near(got: f64, known: f64, part: f64) {
    assert!((got / known - 1.0).abs() < part, "{got} for {known}");
}

fn passage(section: Section) -> Filling {
    Filling {
        gas: air(),
        inside: Inside::Passage(section),
    }
}

#[test]
fn a_thin_tube_and_a_slit_slow_the_sound_and_take_it() {
    let tube = passage(Section::Round { radius: 0.5e-3 });
    let [density, stiffness] = tube.ratios(100.0);
    near(density.re, 1.31163, 1e-4);
    near(density.im, -0.83579, 1e-4);
    near(1.4 * stiffness.re, 1.12531, 1e-4);
    near(1.4 * stiffness.im, 0.13732, 1e-3);
    let slit = passage(Section::Slit { width: 0.2e-3 });
    let known = [
        (&tube, 100.0, 263.124, 7.4394),
        (&tube, 1000.0, 311.565, 18.0584),
        (&slit, 100.0, 142.289, 33.4459),
        (&slit, 1000.0, 278.300, 70.9105),
    ];
    for (own, f, speed, loss) in known {
        let got = own.runs(f);
        near(got.0, speed, 1e-3);
        near(got.1, loss, 1e-3);
    }
    // Very slowly it is a flow between two plates.
    let slow = slit.ratios(1.0)[0] * c64::new(0.0, TAU * 1.204);
    near(slow.re, 12.0 * 1.825e-5 / 4e-8, 1e-3);
}

#[test]
fn a_wide_tube_loses_what_its_thin_layers_take() {
    let radius = 5e-3;
    let g = air();
    let w = TAU * 1000.0;
    let layers = (w * g.viscosity / (2.0 * g.density)).sqrt() / (radius * g.speed);
    let known = layers * (1.0 + 0.4 / 0.71f64.sqrt());
    let (k, _) = passage(Section::Round { radius }).wave(1000.0);
    near(-k.im, known, 0.012);
}

fn medium() -> Medium {
    Medium::new(air().density, air().speed)
}

#[test]
fn a_sheet_with_holes_swallows_one_tone_best() {
    let of = |ends: f64| Perforated {
        gas: air(),
        hole: 0.3e-3,
        sheet: 0.5e-3,
        open: 0.01,
        depth: 0.05,
        ends,
    };
    for (ends, resists, share, best, at) in [
        (1.0, 0.84458, 0.70155, 0.99522, 741.0),
        (4.0, 0.97946, 0.73488, 0.99971, 740.0),
    ] {
        let sheet = of(ends);
        near(sheet.sheet(500.0).re, resists, 1e-3);
        near(sheet.sheet(500.0).im, 0.84144, 1e-3);
        let wall = Wall::Perforated(sheet);
        near(wall.swallowed(500.0, 1.0, &medium()), share, 1e-3);
        near(wall.swallowed(at, 1.0, &medium()), best, 1e-3);
        assert!(wall.swallowed(at, 1.0, &medium()) > wall.swallowed(600.0, 1.0, &medium()));
    }
}

#[test]
fn a_layer_of_wool_by_its_five_numbers() {
    let wool = Filling {
        gas: air(),
        inside: Inside::Wool(Wool {
            resistivity: 10_000.0,
            open: 0.98,
            winding: 1.05,
            rubbing: 100e-6,
            warming: 200e-6,
        }),
    };
    let z = c64::new(1.0, 0.0) / wool.before_wall(500.0, 0.05);
    near(z.re, 0.64887, 1e-3);
    near(z.im, -1.53818, 1e-3);
    let wall = Wall::Wool {
        filling: wool,
        depth: 0.05,
    };
    for (f, share) in [
        (250.0, 0.21602),
        (500.0, 0.51044),
        (1000.0, 0.85859),
        (2000.0, 0.96956),
    ] {
        near(wall.swallowed(f, 1.0, &medium()), share, 1e-3);
    }
}

#[test]
fn numbers_that_cannot_be_are_refused() {
    assert!(passage(Section::Slit { width: 0.0 }).check().is_err());
    let wool = Wool {
        resistivity: 1e4,
        open: 0.98,
        winding: 0.9,
        rubbing: 1e-4,
        warming: 2e-4,
    };
    let own = Filling {
        gas: air(),
        inside: Inside::Wool(wool),
    };
    assert!(own.check().is_err());
}
