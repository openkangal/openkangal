// SPDX-License-Identifier: AGPL-3.0-or-later
//! Schemes against what can be worked out by hand and against the gases of the program.

use super::soot::{after, sources, Food};
use super::*;
use crate::{at_enthalpy, Element};
use std::f64::consts::PI;

const ATMOSPHERE: f64 = 101_325.0;

/// The four lines of a gas as such files have them.
fn card(
    name: &str,
    atoms: &str,
    [low, meet, high]: [f64; 3],
    hot: [f64; 7],
    cold: [f64; 7],
) -> String {
    let all: Vec<String> = (hot.iter().chain(&cold))
        .map(|v| format!("{v:15.8E}"))
        .collect();
    format!(
        "{name:<18}{:6}{atoms:<20}G{low:10.3}{high:10.3}{meet:8.2}{:6}1\n{:<79}2\n{:<79}3\n{:<79}4\n",
        "",
        "",
        all[..5].concat(),
        all[5..10].concat(),
        all[10..].concat(),
    )
}

/// A gas of the program as such files have it.
fn card_of(g: Gas) -> String {
    let atoms: String = (Element::ALL.into_iter().zip(["C", "H", "O", "N", "AR"]))
        .filter(|(e, _)| g.atoms(*e) > 0.0)
        .map(|(e, sign)| format!("{sign:<2}{:3.0}", g.atoms(e)))
        .collect();
    let [cold, hot] = g.both();
    let name = g.name().to_uppercase();
    card(&name, &atoms, [g.lowest(), 1000.0, 6000.0], *hot, *cold)
}

/// Gases of one weight and one heat, `steps` between them.
fn plain(steps: &str) -> Scheme {
    let numbers = [2.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let cards: String = (["A", "B", "C"].iter())
        .map(|n| card(n, "N   1", [200.0, 1000.0, 6000.0], numbers, numbers))
        .collect();
    let text = format!(
        "! gases that hardly differ\nELEMENTS N END\nSPECIES\nA B C\nEND\nTHERMO\n   200.000  1000.000  \
         6000.000\n{cards}END\nREACTIONS\n{steps}\nEND\n"
    );
    Scheme::read(&text, "").unwrap_or_else(|e| panic!("{e}"))
}

/// Hydrogen and oxygen by a few steps, with rates of the usual size.
fn hydrogen() -> Scheme {
    use Gas::*;
    let gases = [
        Hydrogen,
        HydrogenAtom,
        Oxygen,
        OxygenAtom,
        Hydroxyl,
        Steam,
        Nitrogen,
    ];
    let cards: String = gases.into_iter().map(card_of).collect();
    let steps = "\
        H+O2=O+OH      2.65E+16  -0.671  17041.\n\
        O+H2=H+OH      3.87E+04   2.7     6260.\n\
        OH+H2=H+H2O    2.16E+08   1.51    3430.\n\
        2OH=O+H2O      3.57E+04   2.4    -2110.\n\
        2H+M=H2+M      1.00E+18  -1.0        0.  ! brought to a third\n\
        H2/0.00/ H2O/0.00/\n\
        H+OH+M=H2O+M   2.20E+22  -2.0        0.\n\
        H2/0.73/ H2O/3.65/\n\
        O+H+M=OH+M     5.00E+17  -1.0        0.\n";
    let text = format!("ELEM H O N END\nSPEC H2 H O2 O OH H2O N2 END\nREAC\n{steps}END\n");
    Scheme::read(
        &text,
        &format!("THERMO ALL\n 200. 1000. 6000.\n{cards}END\n"),
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

fn go() -> bool {
    true
}

fn pure(scheme: &Scheme) -> Lot {
    scheme.kilogram(vec![1.0, 0.0, 0.0], 500.0)
}

/// N + NO to N2 + O, 2.7e13 and 355 cal/mol, at 1800 K: 2.444904e13 cm³/(mol s).
#[test]
fn rates_are_read_in_their_units() {
    let s = plain("A+B=B+C  2.7E13 0.0 355.0\nA+B=>2B  9.0E+09 1.0 6500.");
    for (step, known) in s.steps.iter().zip([2.444904e13, 2.632225e12]) {
        let own = step.forth.at(1800.0) * 1e6;
        assert!((own / known - 1.0).abs() < 1e-6, "{own}");
    }
    assert_eq!(s.steps[1].back, Back::None);
    let kelvin = plain("REACTIONS KELVINS\nA=B 1.0 0.0 1000.");
    assert_eq!(kelvin.steps[0].forth.cold, 1000.0);
    assert_eq!(kelvin.steps[0].forth.factor, 1.0);
}

/// H + CH2 (+M) to CH3 (+M) of the public scheme, cm³/(mol s): not simply ten times as fast
/// at ten times the pressure.
#[test]
fn rates_fall_off_with_the_pressure() {
    let s = plain(
        "A+B(+M)=2C(+M) 6.0E14 0.0 0.0\n LOW /1.04E+26 -2.76 1600.0/\n TROE/0.562 91.0 5836.0 \
         8552.0/\n A/2.0/",
    );
    let Third::FallOff(f, helps) = &s.steps[0].third else {
        panic!("{:?}", s.steps[0].third)
    };
    assert_eq!(helps[..], [2.0, 1.0, 1.0]);
    for (third, t, known) in [
        (12.18660, 1000.0, 2.419296e12),
        (6.093298, 2000.0, 2.743041e11),
        (60.93298, 2000.0, 2.503349e12),
    ] {
        let (own, _) = f.at(s.steps[0].forth.at(t), third, t);
        assert!((own * 1e6 / known - 1.0).abs() < 1e-5, "{own}");
    }
}

/// Faults are told with their line.
#[test]
fn faults_of_a_file_are_named() {
    let good = "ELEMENTS N O END\nSPECIES A END\nTHERMO\n";
    let numbers = [2.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let band = [200.0, 1000.0, 6000.0];
    let own = card("A", "N   1", band, numbers, numbers);
    let read = |heats: &str, steps: &str| {
        let text = format!("{good}{heats}END\nREACTIONS\n{steps}\nEND\n");
        Scheme::read(&text, "").unwrap_err()
    };
    for (heats, steps, line, word) in [
        ("", "A=A 1 0 0", Some(2), "missing"),
        (own.as_str(), "A=2A 1 0 0", Some(10), "atoms"),
        (own.as_str(), "A+X=2A 1 0 0", Some(10), "X"),
        (own.as_str(), "A=A 1 0", Some(10), "three numbers"),
        (
            own.as_str(),
            "2A=2A 1 0 0\n2A=2A 2 0 0",
            Some(11),
            "DUPLICATE",
        ),
        (own.as_str(), "A(+M)=A(+M) 1 0 0", Some(10), "LOW"),
        (own.as_str(), "A=A 1 0 0\nPLOG/1 1 0 0/", Some(11), "PLOG"),
    ] {
        let e = read(heats, steps);
        assert_eq!(e.line, line, "{steps}: {e}");
        assert!(e.why.contains(word), "{steps}: {e}");
    }
    let mut wrong = numbers;
    wrong[0] = 3.5;
    let e = read(&card("A", "N   1", band, wrong, numbers), "A=A 1 0 0");
    assert!(e.why.contains("do not meet"), "{e}");
}

/// The slopes of the rates against small changes of each amount.
#[test]
fn slopes_follow_the_rates() {
    let s = hydrogen();
    let held = [1.0, 0.02, 0.5, 0.03, 0.05, 0.8, 4.0];
    let (made, slopes) = s.slopes(1900.0, &held);
    let rates = |held: &[f64]| s.made(&s.goes(1900.0, held));
    let most = made.iter().map(|v| v.abs()).fold(0.0, f64::max);
    for (a, b) in made.iter().zip(rates(&held)) {
        assert!((a - b).abs() < 1e-9 * most);
    }
    for j in 0..held.len() {
        let by = 1e-5 * held[j];
        let mut both = [held; 2];
        both[0][j] += by;
        both[1][j] -= by;
        let [up, down] = both.map(|h| rates(&h));
        for i in 0..held.len() {
            let known = (up[i] - down[i]) / (2.0 * by);
            let size = slopes[j].iter().map(|v| v.abs()).fold(1.0, f64::max);
            assert!((slopes[j][i] - known).abs() < 1e-5 * size, "{i} by {j}");
        }
    }
}

/// First order, 2 a second and a stay of 1 s.
#[test]
fn tubes_and_vessels_leave_what_they_must() {
    let s = plain("A=>B 2.0 0.0 0.0");
    let start = pure(&s);
    let left = |lot: &Lot| lot.share(0);
    for keeps in [Keeps::Pressure(ATMOSPHERE), Keeps::Volume(ATMOSPHERE)] {
        let run = s.runs(&start, keeps, 1.0, &go).unwrap();
        let own = left(&run.end().lot);
        assert!((own - (-2.0f64).exp()).abs() < 1e-3, "{own}");
        assert!((run.end().lot.temperature - 500.0).abs() < 1e-3);
    }
    let enters = Entering {
        flow: 1.0,
        mol: start.mol.clone(),
        enthalpy: start.enthalpy(&s),
    };
    for (count, known) in [(1, 1.0 / 3.0), (2, 0.25), (10, 0.161_505_58)] {
        let mut vessels = Vessels {
            stay: vec![1.0 / count as f64; count],
            enters: vec![Vec::new(); count],
            passes: vec![vec![0.0; count]; count],
        };
        vessels.enters[0].push(enters.clone());
        for i in 1..count {
            vessels.passes[i - 1][i] = 1.0;
        }
        let all = in_a_row(&s, &vessels, ATMOSPHERE, &start, &go).unwrap();
        let own = left(&all[count - 1]);
        assert!((own - known).abs() < 1e-5, "{count}: {own}");
    }
}

/// Half of what leaves the second goes back into the first: with x for what is left in them,
/// x1 (1 + k t1) = 0.5 + 0.5 x2 and x2 (1 + k t2) = x1.
#[test]
fn what_comes_back_is_counted() {
    let s = plain("A=>B 2.0 0.0 0.0");
    let start = pure(&s);
    let enters = Entering {
        flow: 1.0,
        mol: start.mol.clone(),
        enthalpy: start.enthalpy(&s),
    };
    let vessels = Vessels {
        stay: vec![0.5, 1.0],
        enters: vec![vec![enters], Vec::new()],
        passes: vec![vec![0.0, 1.0], vec![0.5, 0.0]],
    };
    let flows = vessels.flows().unwrap();
    assert!(flows.iter().all(|m| (m - 2.0).abs() < 1e-12), "{flows:?}");
    let all = in_a_row(&s, &vessels, ATMOSPHERE, &start, &go).unwrap();
    // x2 = x1 / 3, so x1 (2 - 1/6) = 0.5.
    assert!((all[0].share(0) - 0.5 / (2.0 - 1.0 / 6.0)).abs() < 1e-4);
}

/// A to B to C with 1 and 0.4 a second over 5 s.
#[test]
fn what_is_made_less_what_is_taken_is_left() {
    let s = plain("A=>B 1.0 0.0 0.0\nB=>C 0.4 0.0 0.0");
    let start = pure(&s);
    let all = start.amount();
    let run = s
        .runs(&start, Keeps::Pressure(ATMOSPHERE), 5.0, &go)
        .unwrap();
    let went = made_and_taken(&s, &run);
    let [made, taken] = [went[0] / all, went[1] / all];
    assert!((made - 0.993_262_05).abs() < 1e-3, "{made}");
    assert!((taken - 0.778_933_16).abs() < 1e-3, "{taken}");
    let left = run.end().lot.share(1);
    assert!((left - 0.214_328_89).abs() < 1e-3, "{left}");
    assert!((made - taken - left).abs() < 1e-3);
    // What is left of A goes by exp(-5 k): one percent more takes off five.
    let answer = |s: &Scheme| -> Result<f64, BurnError> {
        let run = s.runs(&start, Keeps::Pressure(ATMOSPHERE), 5.0, &go)?;
        Ok(run.end().lot.share(0))
    };
    let turned = bent(&s, &went, 1, &answer).unwrap();
    assert_eq!(turned[0].step, 0);
    assert!((turned[0].slope + 5.0).abs() < 0.3, "{turned:?}");
}

/// Hot hydrogen and air come to where the gases of the program are at rest, and keep their
/// heat. The files count from 1 atm and the program from 1 bar.
#[test]
fn a_flame_comes_to_rest_where_it_must() {
    let s = hydrogen();
    let fed = Mixture::of(&[
        (Gas::Hydrogen, 2.0),
        (Gas::Oxygen, 1.0),
        (Gas::Nitrogen, 3.76),
    ]);
    let start = s.lot(&fed, 1300.0).unwrap();
    let run = s
        .runs(&start, Keeps::Pressure(ATMOSPHERE), 1.0, &go)
        .unwrap();
    let end = &run.end().lot;
    let known = at_enthalpy(&fed, fed.enthalpy(1300.0), 1e5).unwrap();
    // Nitric oxide and the like are not in these steps and take some kelvin.
    assert!(
        (end.temperature - known.temperature).abs() < 40.0,
        "{} {known:?}",
        end.temperature
    );
    let kept = end.enthalpy(&s) - start.enthalpy(&s);
    assert!(kept.abs() < 5e3, "{kept} J/kg");
    // By a solver apart from this code: 49.5 microseconds.
    let found = run.ignition().after.unwrap();
    assert!((found / 49.5e-6 - 1.0).abs() < 0.03, "{found}");
    // Colder it waits longer, and is not missed either: 1.055 ms at 850 K.
    let cold = s.lot(&fed, 850.0).unwrap();
    let cold = s
        .runs(&cold, Keeps::Pressure(ATMOSPHERE), 1.0, &go)
        .unwrap();
    let found = cold.ignition().after.unwrap();
    assert!((found / 1.055e-3 - 1.0).abs() < 0.03, "{found}");
    // In a stirred vessel a long stay ends close to it.
    let enters = Inflow {
        mol: start.mol.clone(),
        enthalpy: start.enthalpy(&s),
        stay: 1.0,
    };
    let hot = s.guess(&known.mixture, known.temperature);
    let own = s.stirs(&hot, &enters, ATMOSPHERE, &go).unwrap();
    assert!((own.temperature - end.temperature).abs() < 5.0);
}

#[test]
fn a_gas_the_scheme_lacks_is_named() {
    let s = hydrogen();
    let fed = Mixture::of(&[(Gas::Methane, 1.0), (Gas::Oxygen, 2.0)]);
    assert_eq!(s.lot(&fed, 300.0), Err(BurnError::NotInScheme("CH4")));
    // Argon goes with the nitrogen.
    assert!(s.lot(&Mixture::air(), 300.0).is_ok());
}

/// At 1700 K with 1000 ppm of acetylene and 3 % of oxygen.
#[test]
fn soot_goes_by_the_printed_rates() {
    let t = 1700.0;
    let all = 1e-3 * ATMOSPHERE / (8.314_462_618 * t);
    let food = Food {
        acetylene: 1e-3 * all,
        oxygen: 0.03 * all,
        ..Food::default()
    };
    let s = Soot {
        mass: 1e-5,
        number: 1e15,
    };
    assert!((s.across() * 1e9 - 21.974).abs() < 1e-3);
    let r = sources(&s, &food, t);
    for (own, known) in [
        (r.born, 7.434101e-6),
        (r.number_born, 6.212105e18),
        (r.grows, 1.588248e-4),
        (r.burns, 1.084017e-3),
        (s.surface(), 1.51694),
    ] {
        assert!((own / known - 1.0).abs() < 1e-4, "{own} {known}");
    }
}

/// Particles that only join: their number to -5/6 grows evenly, as their mass stays.
#[test]
fn particles_join_as_worked_out() {
    let s = Soot {
        mass: 1e-5,
        number: 1e18,
    };
    let own = after(s, &Food::default(), 1700.0, 1e-2);
    let size = (6.0 * s.mass / (PI * SOOT_DENSITY)).powf(1.0 / 6.0);
    let pace = 2.0 * size * (6.0 * 1.38e-23 * 1700.0 / SOOT_DENSITY).sqrt();
    let known = (s.number.powf(-5.0 / 6.0) + 5.0 / 6.0 * pace * 1e-2).powf(-1.2);
    assert!((known / s.number - 0.083_61).abs() < 1e-4);
    assert!((own.number / known - 1.0).abs() < 0.03, "{own:?} {known}");
    assert!((own.mass - s.mass).abs() < 1e-12);
}
