// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::{units, Package};

pub(crate) fn known() -> Warming {
    Warming {
        name: "Bar at 20 °C".into(),
        network: Network {
            start: 293.15,
            resistance: vec![1.0, 2.0, 3.0],
            time: vec![0.1, 1.0, 10.0],
        },
        most_power: 5.0,
        text: "Told error 1 % of the largest rise.".into(),
        author: "A < B".into(),
        license: String::new(),
        tool: "Tests".into(),
        length: 40.0,
    }
}

fn kit(systems: &[&'static str]) -> Kit {
    let library = |system: &&'static str| Library {
        system,
        content: system.as_bytes().to_vec(),
    };
    Kit {
        libraries: systems.iter().map(library).collect(),
        notices: vec![
            ("more.txt".into(), b"more".to_vec()),
            ("AGPL-3.0.txt".into(), b"another".to_vec()),
        ],
    }
}

#[test]
fn both_versions_say_the_same_of_one_model() {
    let kit = kit(&["x86_64-windows", "aarch64-darwin"]);
    for version in [Version::Two, Version::Three] {
        let bytes = known().packed(version, &kit).unwrap();
        let package = Package::read(bytes).unwrap();
        let d = &package.description;
        assert_eq!((d.version, d.name.as_str()), (version, "Bar at 20 °C"));
        assert_eq!(d.author, "A < B");
        let kind = d.in_step.as_ref().unwrap();
        assert_eq!(kind.identifier, "Bar_at_20__C");
        assert!(kind.any_step && kind.keeps_state && !kind.needs_tool);
        let power = d.variable("power").unwrap();
        assert!(power.is_input_number());
        assert_eq!((power.min, power.max), (Some(0.0), Some(5.0)));
        assert_eq!(d.variable("start").unwrap().start_number(), Some(293.15));
        assert_eq!(d.variable("time").is_some(), version == Version::Three);
        let names = |all: &[Unknown]| -> Vec<(String, usize)> {
            let one = |u: &Unknown| {
                let name = d.variables[u.variable].name.clone();
                (name, u.depends.as_ref().unwrap().len())
            };
            all.iter().map(one).collect()
        };
        let is = |rise, temperature| {
            vec![
                ("rise".to_owned(), rise),
                ("temperature".to_owned(), temperature),
            ]
        };
        assert_eq!(names(&d.structure.outputs), is(0, 0));
        assert_eq!(names(&d.structure.at_start), is(0, 1));
        // The token is that of the data beside the library.
        let data = package
            .archive
            .content("resources/model.json", 1 << 20)
            .unwrap();
        assert_eq!(d.token, given::token(&data));
        let network = Network::from_text(&String::from_utf8(data).unwrap());
        assert_eq!(network, Some(known().network));
        // 2.0 has no name for the second system.
        let there: &[&str] = match version {
            Version::Two => &["win64"],
            Version::Three => &["aarch64-darwin", "x86_64-windows"],
        };
        assert_eq!(package.platforms(), there);
    }
}

#[test]
fn every_package_carries_the_notice_and_the_address_of_the_source() {
    let bytes = known()
        .packed(Version::Two, &kit(&["x86_64-linux"]))
        .unwrap();
    let package = Package::read(bytes).unwrap();
    let text = |name: &str| {
        let content = package
            .archive
            .content(&format!("documentation/licenses/{name}"), 1 << 20);
        String::from_utf8(content.unwrap()).unwrap()
    };
    let own = text("running-library.txt");
    assert!(own.contains(given::NOTICE) && own.contains(given::SOURCE));
    // The person's part is told as theirs.
    assert!(own.contains("belongs to A < B") && own.contains("no terms"));
    assert!(text("AGPL-3.0.txt").contains("GNU AFFERO GENERAL PUBLIC LICENSE"));
    assert!(text("rust-library.txt").contains("MIT licence"));
    assert_eq!(text("more.txt"), "more");
}

#[test]
fn without_a_library_nothing_is_given_out() {
    let only_new = kit(&["aarch64-linux"]);
    assert!(known().packed(Version::Three, &Kit::default()).is_err());
    assert!(known().packed(Version::Two, &only_new).is_err());
    assert!(known().packed(Version::Three, &only_new).is_ok());
    assert!(systems(&only_new, Version::Two).is_empty());
    let mut bad = known();
    bad.network.time[1] = 0.0;
    assert!(bad.packed(Version::Three, &only_new).is_err());
}

#[test]
fn any_name_becomes_one_in_c() {
    assert_eq!(c_name("Fast Warmth.1"), "Fast_Warmth_1");
    assert_eq!(c_name("3 bars"), "_3_bars");
    assert_eq!(c_name(" ş "), "model");
    assert_eq!(c_name(&"a".repeat(80)).len(), 60);
}

#[test]
fn watts_are_joules_a_second() {
    let all = units();
    let joule = units::Unit {
        name: "J/s".into(),
        base: Some(units::Base {
            powers: [1, 2, -3, 0, 0, 0, 0, 0],
            ..units::Base::default()
        }),
    };
    assert_eq!(units::converted(3.0, &all[1], &joule), Some(3.0));
}
