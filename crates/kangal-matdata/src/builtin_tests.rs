// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the built-in library: complete, honest, and right where a formula
//! of a standard can be recomputed.

use crate::curve::Life;
use crate::*;

fn find(name: &str) -> Material {
    builtin::find(name).unwrap()
}

fn kelvin(c: f64) -> f64 {
    TemperatureUnit::Celsius.to_kelvin(c)
}

fn near(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} instead of {b}");
}

#[test]
fn every_material_is_sound_and_has_a_name_of_its_own() {
    let all = builtin::materials();
    for (i, m) in all.iter().enumerate() {
        assert_eq!(m.check(), [], "{}", m.name);
        let twice = all[..i]
            .iter()
            .any(|o| o.name.eq_ignore_ascii_case(&m.name));
        assert!(!twice, "{} twice", m.name);
        let room = TemperatureRange::default();
        // Alloys of which only the strength in heat is known serve that alone.
        let kinds: &[StudyKind] = match m.family {
            Family::Fluid => &[StudyKind::Flow],
            // Of a battery cell only what heat needs.
            _ if m.group == "Battery cells" => {
                &[StudyKind::ThermalSteady, StudyKind::ThermalTransient]
            }
            _ if !m.has(Property::Elasticity) => &[StudyKind::Creep],
            _ => &[StudyKind::Static, StudyKind::Frequency],
        };
        for kind in kinds {
            let at = match m.name.starts_with("Combustion") {
                true => TemperatureRange::at(1000.0).unwrap(),
                false => room,
            };
            assert!(m.check_for(&Needs::of(*kind), at).is_ready(), "{}", m.name);
        }
    }
}

#[test]
fn every_value_says_where_it_comes_from() {
    for m in builtin::materials() {
        for p in Property::ALL {
            for (quality, source) in m.sources(p) {
                assert!(!source.is_empty(), "{} {p:?}", m.name);
                assert_ne!(quality, Quality::User, "{} {p:?}", m.name);
                // A standard is named by its number.
                if quality == Quality::Standard {
                    assert!(source.starts_with("EN 1"), "{} {source}", m.name);
                }
            }
        }
    }
}

#[test]
fn the_materials_of_the_design_side_are_all_here() {
    let names = [
        "Steel",
        "Steel C45",
        "Stainless steel 304",
        "Stainless steel 316",
        "Aluminium 6061-T6",
        "Aluminium 7075-T6",
        "Aluminium 5083-H111",
        "Titanium Ti-6Al-4V",
        "Brass CuZn37",
        "Copper Cu-ETP",
        "Cast iron EN-GJS-400",
        "ABS",
        "PA6",
        "PA12 (SLS)",
        "PC",
        "POM",
        "PEEK",
        "PLA",
        "PETG",
        "PP",
        "Photopolymer resin",
        "Oak",
        "Beech",
        "Pine",
        "Glass",
        "Concrete C30/37",
        "Rubber",
        "Carbon fibre composite",
    ];
    for name in names {
        assert!(builtin::find(name).is_some(), "{name}");
    }
}

#[test]
fn hot_steel_follows_the_formulas_of_the_standard() {
    let m = find("Steel S355, 20 to 600 °C");
    for c in [20.0, 137.0, 300.0, 455.0, 600.0] {
        let t = kelvin(c);
        let elongation = 1.2e-5 * c + 0.4e-8 * c * c - 2.416e-4;
        let strain = m.thermal_strain_at(t, kelvin(20.0)).unwrap()[0];
        assert!((strain - elongation).abs() < 1e-12, "{strain} at {c}");
        near(m.conductivity_at(t).unwrap()[0], 54.0 - 3.33e-2 * c, 1e-10);
        let heat = 425.0 + 7.73e-1 * c - 1.69e-3 * c * c + 2.22e-6 * c * c * c;
        near(m.heat_capacity_at(t).unwrap() / 1000.0, heat, 3e-3);
    }
    near(
        m.isotropic_at(kelvin(450.0)).unwrap().0,
        0.65 * 210_000.0,
        1e-12,
    );
    near(m.yield_strength_at(kelvin(600.0)).unwrap(), 166.85, 1e-12);
}

#[test]
fn the_fatigue_curve_is_that_of_its_detail_category() {
    let m = find("Steel S355");
    let life = |range: f64| m.life_at(ROOM_TEMPERATURE, 0.5 * range).unwrap();
    let cycles = |range: f64| match life(range) {
        Life::Cycles(n) => n,
        Life::Endless => panic!("endless at {range}"),
    };
    near(cycles(160.0), 2e6, 1e-9);
    near(cycles(320.0), 2e6 / 8.0, 1e-3);
    // Below the constant amplitude limit of 0.737 times the category: slope 5.
    let limit = 160.0 * 0.4_f64.cbrt();
    near(cycles(100.0), 5e6 * (limit / 100.0).powi(5), 2e-3);
    // The cut-off is 0.549 of that limit, 64.8 MPa.
    assert!(cycles(65.0) > 9e7);
    assert_eq!(life(64.0), Life::Endless);
}

#[test]
fn a_hot_rolled_steel_flows_at_its_yield_strength_and_then_hardens() {
    for (name, yields, tensile) in [("Steel S235", 235.0, 360.0), ("Steel S355", 355.0, 470.0)] {
        let h = find(name).hardening_at(ROOM_TEMPERATURE).unwrap();
        // True stress on the plateau: the yield strength times the strain.
        near(h.stress(0.005).unwrap().0, yields, 0.01);
        let last = h.points.last().unwrap();
        // The tensile strength at a uniform strain of 0.6 (1 - fy/fu).
        let strain: f64 = 0.6 * (1.0 - yields / tensile);
        near(last[1], tensile * (1.0 + strain), 1e-3);
        near(last[0], (1.0 + strain).ln(), 0.03);
    }
}

#[test]
fn the_curves_of_aluminium_pass_the_proof_strength() {
    for name in ["Aluminium 6061-T6", "Aluminium 7075-T6"] {
        let m = find(name);
        let h = m.hardening_at(ROOM_TEMPERATURE).unwrap();
        let proof = m.yield_strength_at(ROOM_TEMPERATURE).unwrap();
        near(h.stress(0.002).unwrap().0, proof, 0.012);
        // Nor does it promise more than the smallest tensile strength.
        let [strain, last] = *h.points.last().unwrap();
        let tensile = m.tensile_strength_at(ROOM_TEMPERATURE).unwrap();
        assert!(last / strain.exp() <= tensile * 1.01, "{name}");
    }
}

#[test]
fn values_over_temperature_are_those_of_the_data_sheets() {
    let copper = find("Copper Cu-ETP");
    near(
        copper.conductivity_at(kelvin(100.0)).unwrap()[0],
        385.0,
        1e-9,
    );
    let steel = find("Steel 42CrMo4");
    near(
        steel.isotropic_at(kelvin(300.0)).unwrap().0,
        192_000.0,
        1e-9,
    );
    near(steel.heat_capacity_at(kelvin(400.0)).unwrap(), 536e3, 1e-9);
    // Mean 13.6e-6 from 20 to 400 °C.
    let strain = steel.thermal_strain_at(kelvin(400.0), kelvin(20.0));
    near(strain.unwrap()[0], 13.6e-6 * 380.0, 1e-9);
    let aluminium = find("Aluminium 6082-T6");
    // 69 000 - 10 T - 0.21 T² falls by 9900 from 20 to 200 °C.
    let fall = 10.0 * 180.0 + 0.21 * (200.0 * 200.0 - 20.0 * 20.0);
    let hot = aluminium.isotropic_at(kelvin(200.0)).unwrap().0;
    near(hot, 70_000.0 - fall, 1e-4);
    // Colder than the first point the nearest value holds.
    assert!(steel.heat_capacity_at(kelvin(-40.0)).is_ok());
}

#[test]
fn fitted_strain_lives_pass_through_their_tests() {
    // Cycles, half the stress range in ksi, half the plastic range.
    let tests = [
        ("Titanium Ti-6Al-4V, aged", 188.0, 163.0, 0.017_65),
        ("Aluminium 2014-T6", 203.0, 71.0, 0.0093),
        ("Stainless steel 304L", 210.0, 137.0, 0.010_05),
        ("Steel 100Cr6", 44.0, 260.0, 0.014_95),
        ("Steel 4130, 895 MPa", 672.0, 94.5, 0.0096),
        ("Steel 4130, 1430 MPa", 360.0, 141.0, 0.012),
        ("Steel 4340, annealed", 635.0, 85.5, 0.012_05),
        ("Aluminium 5456-H311", 175.0, 59.0, 0.0101),
        ("Aluminium 1100", 784.0, 11.0, 0.0133),
    ];
    for (name, cycles, stress, plastic) in tests {
        let l = find(name).strain_life_at(ROOM_TEMPERATURE).unwrap();
        let reversals: f64 = 2.0 * cycles;
        let elastic = l.strength * reversals.powf(l.strength_exponent);
        near(elastic, stress * 6.894_757, 0.13);
        near(
            l.ductility * reversals.powf(l.ductility_exponent),
            plastic,
            0.35,
        );
    }
}

#[test]
fn a_strain_life_brings_an_s_n_curve_that_ends_with_its_tests() {
    let m = find("Steel 4130, 895 MPa");
    // 78 ksi were borne for 24 400 and 36 300 cycles.
    let Life::Cycles(n) = m.life_at(ROOM_TEMPERATURE, 77.5 * 6.894_757).unwrap() else {
        panic!("endless");
    };
    assert!((1e4..1e5).contains(&n), "{n}");
    assert!(m.life_at(ROOM_TEMPERATURE, 200.0).is_err());
    assert_eq!(m.sn_curve.as_ref().unwrap().stress_ratio, Some(-1.0));
    // The one of a standard stays.
    assert_eq!(find("Steel S355").sn_curve.unwrap().stress_ratio, None);
}

#[test]
fn screws_have_the_strengths_their_class_says() {
    for (class, hundreds, share) in [("4.6", 4.0, 0.6), ("5.8", 5.0, 0.8), ("8.8", 8.0, 0.8)] {
        let m = find(&format!("Screw steel {class}"));
        let tensile = m.tensile_strength_at(ROOM_TEMPERATURE).unwrap();
        near(tensile, 100.0 * hundreds, 1e-12);
        near(
            m.yield_strength_at(ROOM_TEMPERATURE).unwrap(),
            share * tensile,
            1e-12,
        );
    }
}

#[test]
fn brittle_materials_bear_more_in_compression() {
    for m in builtin::materials() {
        let (Ok(pressed), Ok(drawn)) = (
            m.compressive_strength_at(ROOM_TEMPERATURE),
            m.tensile_strength_at(ROOM_TEMPERATURE),
        ) else {
            continue;
        };
        assert!(pressed > 0.8 * drawn, "{}", m.name);
        if m.group == "Cast iron" || m.group == "Concrete" {
            assert!(pressed > 3.0 * drawn, "{}", m.name);
        }
    }
}

#[test]
fn a_print_says_what_remains_across_its_layers() {
    let printed = |m: &&Material| m.description.contains("Printed solid");
    let all: Vec<&Material> = builtin::materials().iter().filter(printed).collect();
    assert!(all.len() >= 6);
    for m in all {
        assert!(
            m.description.contains("across the layers only"),
            "{}",
            m.name
        );
    }
}

#[test]
fn a_grade_is_found_by_its_other_names_and_only_one_has_each() {
    let holds = |word: &str| -> Vec<&str> {
        let all = builtin::materials().iter();
        let found = all.filter(|m| {
            let mut words = m.description.split([',', ' ', '(', ')']);
            words.any(|w| w == word)
        });
        found.map(|m| m.name.as_str()).collect()
    };
    for (word, name) in [
        ("1.4404", "Stainless steel 316L"),
        ("SUS304", "Stainless steel 304"),
        ("SCM440", "Steel 42CrMo4"),
        ("AW-7075", "Aluminium 7075-T6"),
        ("1.2379", "Tool steel X153CrMoV12"),
        ("CW614N", "Brass CuZn39Pb3"),
        ("0.6025", "Cast iron EN-GJL-250"),
    ] {
        assert_eq!(holds(word), [name], "{word}");
    }
}

#[test]
fn friction_names_a_partner_and_only_metals_wood_and_glass_have_it() {
    let steel = find("Steel S355");
    let dry = steel.friction.iter().find(|p| p.partner == "Aluminium");
    let sticking = dry.unwrap().sticking.as_ref().unwrap();
    near(sticking.share_at(ROOM_TEMPERATURE).unwrap(), 0.61, 1e-12);
    assert!(find("Aluminium nitride").friction.is_empty());
    assert!(find("Borosilicate glass").friction.is_empty());
}

#[test]
fn values_of_a_part_come_over_and_zeros_do_not() {
    let basic = BasicValues {
        density: 7850.0,
        young: 0.0,
        poisson: 0.0,
        expansion: 1.2e-5,
        yield_strength: 0.0,
    };
    let m = Material::from_basic("Part", Family::Metal, basic, Quality::User, "");
    near(m.density_at(ROOM_TEMPERATURE).unwrap(), 7.85e-6, 1e-15);
    assert!(!m.has(Property::Elasticity) && !m.has(Property::YieldStrength));
    assert!(m.has(Property::Expansion));
}

#[test]
fn the_library_covers_the_usual_materials_with_values_of_their_kind() {
    let all = builtin::materials();
    assert!(all.len() >= 140, "{}", all.len());
    for m in all
        .iter()
        .filter(|m| m.has(Property::Elasticity) && m.has(Property::Expansion))
    {
        let b = m.basic_at(ROOM_TEMPERATURE);
        // Density in kg/m³ and Young's modulus in MPa of each family.
        let (density, young) = match m.family {
            Family::Metal => (1700.0..9000.0, 40_000.0..225_000.0),
            Family::Plastic => (850.0..2300.0, 20.0..12_000.0),
            Family::Wood => (300.0..900.0, 8000.0..16_000.0),
            Family::Other | Family::Fluid => (1000.0..6500.0, 1.0..450_000.0),
        };
        assert!(density.contains(&b.density), "{} {}", m.name, b.density);
        assert!(young.contains(&b.young), "{} {}", m.name, b.young);
        assert!((0.1..0.5).contains(&b.poisson), "{} {}", m.name, b.poisson);
        assert!(
            (1e-7..3e-4).contains(&b.expansion),
            "{} {}",
            m.name,
            b.expansion
        );
        assert!(!m.group.is_empty(), "{}", m.name);
        if let (Ok(y), Ok(t)) = (
            m.yield_strength_at(ROOM_TEMPERATURE),
            m.tensile_strength_at(ROOM_TEMPERATURE),
        ) {
            assert!(y < t, "{}: {y} {t}", m.name);
        }
        for p in Property::ALL {
            for (_, source) in m.sources(p) {
                let named = [
                    "to be checked",
                    "EN 19",
                    "table",
                    "equation",
                    "data sheet",
                    "technical card",
                    "handbook",
                    "figure",
                    "Fitted to the tests",
                    // A paper: its journal, volume and year.
                    " (19",
                    " (20",
                ];
                let source = source.to_lowercase();
                let any = named.iter().any(|n| source.contains(&n.to_lowercase()));
                assert!(any, "{} {p:?}", m.name);
            }
        }
    }
}

#[test]
fn fluids_give_the_numbers_of_their_tables() {
    let at = |name: &str, c: f64| find(name).fluid_at(kelvin(c), ATMOSPHERE).unwrap();
    // The Prandtl numbers are columns of their own in the tables.
    let air = at("Air", 20.0);
    near(air.density, 1.204, 1e-3);
    near(air.prandtl().unwrap(), 0.7309, 1e-3);
    near(at("Air", 1000.0).prandtl().unwrap(), 0.7260, 1e-3);
    near(at("Air", 1000.0).density, 0.2772, 2e-3);
    near(at("Water", 20.0).prandtl().unwrap(), 7.01, 2e-3);
    near(at("Water", 60.0).prandtl().unwrap(), 2.99, 2e-3);
    near(at("Water", 60.0).expansion.unwrap(), 0.517e-3, 0.05);
    let gas = find("Combustion gas, kerosene 1:50");
    for (t, prandtl, ratio) in [(1000.0, 0.708, 1.3218), (1500.0, 0.705, 1.2911)] {
        let s = gas.fluid_at(t, 3.0 * ATMOSPHERE).unwrap();
        near(s.prandtl().unwrap(), prandtl, 5e-3);
        near(s.heat_ratio().unwrap(), ratio, 1e-3);
    }
    // Kinematic viscosity as measured beside the dynamic one, mm2/s.
    near(
        at("Kerosene, Jet A", 40.0).kinematic_viscosity(),
        1.4126e-6,
        1e-3,
    );
    // MIL-PRF-23699 asks for at least 23 mm2/s at 40 °C.
    assert!(at("Turbine oil, MIL-PRF-23699", 40.0).kinematic_viscosity() > 23e-6);
}

#[test]
fn hot_alloys_give_the_numbers_of_their_reports() {
    let m = find("Nickel alloy 718, aged");
    near(m.density_at(ROOM_TEMPERATURE).unwrap(), 8.221e-6, 1e-3);
    let t = kelvin(650.0);
    near(m.isotropic_at(t).unwrap().0, 163_300.0, 2e-3);
    near(m.conductivity_at(ROOM_TEMPERATURE).unwrap()[0], 11.4, 2e-3);
    let cast = find("Nickel alloy 713C, cast");
    near(cast.yield_strength_at(kelvin(760.0)).unwrap(), 744.6, 1e-3);
    let needs = Needs::of(StudyKind::Creep);
    let range = TemperatureRange::between(300.0, 1300.0).unwrap();
    assert!(cast.check_for(&needs, range).is_ready());
    // The first test: 19 reversals at 1406 MPa and a plastic strain of 0.116.
    let steel = find("Steel 4340, 1240 MPa").strain_life_at(ROOM_TEMPERATURE);
    let steel = steel.unwrap();
    near(
        steel.strength * 19f64.powf(steel.strength_exponent),
        1406.0,
        0.06,
    );
    near(
        steel.ductility * 19f64.powf(steel.ductility_exponent),
        0.116,
        0.2,
    );
}
