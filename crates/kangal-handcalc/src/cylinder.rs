// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thick cylinders after Lamé: under pressure, and pressed into each other.

use crate::{choice, output, value, Against, Formula, Given, Proposed, Unit, POISSON, YOUNG};
use std::f64::consts::PI;

fn under_pressure(g: &Given) -> Vec<f64> {
    let (ri, ro) = (g.get("inner") / 2.0, g.get("outer") / 2.0);
    if ri >= ro {
        return Vec::new();
    }
    let (inside, outside) = (g.get("pressure"), g.get("outside"));
    let wall = ro * ro - ri * ri;
    let mean = (inside * ri * ri - outside * ro * ro) / wall;
    let hoop = mean + (inside - outside) * ro * ro / wall;
    let radial = -inside;
    let axial = match g.choice("ends") {
        0 => 0.0,
        _ => mean,
    };
    let squares = (hoop - radial).powi(2) + (radial - axial).powi(2) + (axial - hoop).powi(2);
    let widening = ri / g.get("young") * (hoop - g.get("poisson") * (radial + axial));
    vec![hoop, radial, (squares / 2.0).sqrt(), widening]
}

fn pressed(g: &Given) -> Vec<f64> {
    let (bore, d, hub) = (g.get("bore"), g.get("diameter"), g.get("hub"));
    if bore >= d || d >= hub {
        return Vec::new();
    }
    let round =
        |small: f64, large: f64| (large * large + small * small) / (large * large - small * small);
    let of_hub = (round(d, hub) + g.get("hub_poisson")) / g.get("hub_young");
    let of_shaft = (round(bore, d) - g.get("poisson")) / g.get("young");
    let pressure = g.get("interference") / (d * (of_hub + of_shaft));
    let hoop = pressure * round(d, hub);
    let grip = g.get("friction") * pressure * PI * d * g.get("length");
    // Tension around and the pressure across, nothing along.
    let von_mises = (hoop * hoop + hoop * pressure + pressure * pressure).sqrt();
    vec![pressure, hoop, von_mises, grip, grip * d / 2.0 / 1000.0]
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "cylinder",
        name: "Thick cylinder under pressure",
        written: "at the inside: hoop = (p ri^2 - q ro^2 + (p - q) ro^2) / (ro^2 - ri^2), radial = -p, axial = (p ri^2 - q ro^2) / (ro^2 - ri^2) with closed ends",
        source: "Timoshenko and Goodier, Theory of Elasticity, chapter 4 (after Lame)",
        assumes: &[
            "The cylinder is long, or its ends are free to widen",
            "The pressure is the same all over the wall",
        ],
        inputs: &[
            value("pressure", "Pressure inside", Unit::Stress, 10.0, Proposed::Pressure).or_zero(),
            value("outside", "Pressure outside", Unit::Stress, 0.0, Proposed::Usual).or_zero(),
            value("inner", "Inner diameter", Unit::Length, 50.0, Proposed::Bore),
            value("outer", "Outer diameter", Unit::Length, 80.0, Proposed::Outside),
            choice("ends", "Ends", &["Open", "Closed"]),
            YOUNG,
            POISSON,
        ],
        outputs: &[
            output("Hoop stress at the inside", Unit::Stress, Against::FirstPrincipal),
            output("Radial stress at the inside", Unit::Stress, Against::ThirdPrincipal),
            output("Von Mises stress at the inside", Unit::Stress, Against::VonMises),
            output("The inner radius grows by", Unit::Length, Against::Displacement),
        ],
        usual_difference: 3.0,
        compute: under_pressure,
        broken: |_| Vec::new(),
    },
    Formula {
        id: "press_fit",
        name: "Press fit",
        written: "p = i / (d (Ch / Eh + Cs / Es));  Ch = (D^2 + d^2) / (D^2 - d^2) + nu, Cs = (d^2 + b^2) / (d^2 - b^2) - nu;  force = mu p pi d L",
        source: "Budynas and Nisbett, Shigley's Mechanical Engineering Design, section on press and shrink fits",
        assumes: &[
            "Shaft and hub are equally long and stay elastic",
            "The interference is measured on the diameter",
        ],
        inputs: &[
            value("interference", "Interference", Unit::Length, 0.03, Proposed::Usual),
            value("diameter", "Diameter of the joint", Unit::Length, 30.0, Proposed::Bore),
            value("bore", "Bore of the shaft", Unit::Length, 0.0, Proposed::Usual).or_zero(),
            value("hub", "Outer diameter of the hub", Unit::Length, 60.0, Proposed::Outside),
            value("length", "Length of the joint", Unit::Length, 30.0, Proposed::Shortest),
            value("friction", "Friction", Unit::Number, 0.12, Proposed::Usual).or_zero(),
            YOUNG,
            POISSON,
            value("hub_young", "Young's modulus of the hub", Unit::Stress, 210_000.0, Proposed::Young),
            value("hub_poisson", "Poisson's ratio of the hub", Unit::Number, 0.3, Proposed::Poisson),
        ],
        outputs: &[
            output("Pressure in the joint", Unit::Stress, Against::Nothing),
            output("Hoop stress in the hub", Unit::Stress, Against::FirstPrincipal),
            output("Von Mises stress in the hub", Unit::Stress, Against::VonMises),
            output("Force it holds", Unit::Force, Against::Nothing),
            output("Moment it holds", Unit::Moment, Against::Nothing),
        ],
        usual_difference: 5.0,
        compute: pressed,
        broken: |_| Vec::new(),
    },
];
