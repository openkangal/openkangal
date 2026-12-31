// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files that ask for more than they have (docs/design/import.md, "What a
//! file may ask for"): each is refused with a reason, in little memory.

use super::*;
use std::fmt::Write;

fn file(data: &str) -> Vec<u8> {
    format!("ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n").into()
}

/// The file of a sound solid with a free-form roof, `from` changed to `to`.
fn changed(from: &str, to: &str) -> ImportError {
    let sound = String::from_utf8(gap_tests::file(&[("block", 0.0)])).unwrap();
    assert!(read(sound.as_bytes(), "a.stp").is_ok());
    assert!(sound.contains(from), "{from}");
    read(sound.replacen(from, to, 1).as_bytes(), "a.stp").unwrap_err()
}

#[test]
fn a_knot_repeated_a_billion_times_is_refused() {
    for times in ["1000000000000", "1.E300", "5"] {
        let e = changed("(4,", &format!("({times},"));
        assert_eq!(e.key, "err_step_bad_geometry");
        assert!(e.detail.contains("a knot stands"), "{}", e.detail);
    }
}

#[test]
fn a_shell_that_turns_itself_is_refused() {
    let shell = "=ORIENTED_CLOSED_SHELL('',*,#9999,.F.);\n#9999=ORIENTED_CLOSED_SHELL('',*,#9999,.F.);\n#9998=CLOSED_SHELL(";
    let e = changed("=CLOSED_SHELL(", shell);
    assert_eq!(e.key, "err_step_bad_entity");
    assert!(e.detail.contains("point to each other"), "{}", e.detail);
}

#[test]
fn a_face_named_a_million_times_is_refused() {
    let sound = String::from_utf8(gap_tests::file(&[("block", 0.0)])).unwrap();
    let from = sound.find("=CLOSED_SHELL('',(").unwrap() + "=CLOSED_SHELL('',(".len();
    let face = &sound[from..from + sound[from..].find([',', ')']).unwrap()];
    let e = changed(
        "=CLOSED_SHELL('',(",
        &format!("=CLOSED_SHELL('',({}", format!("{face},").repeat(1_000_000)),
    );
    assert_eq!(e.key, "err_step_bad_entity");
    assert!(e.detail.contains("far more often"), "{}", e.detail);
}

#[test]
fn a_place_beyond_all_numbers_is_refused() {
    let e = changed("CARTESIAN_POINT('',(", "CARTESIAN_POINT('',(1.E999,0.,0.,");
    assert!(e.detail.contains("too large to be read"), "{}", e.detail);
    // One that is a number, but nowhere near the others.
    changed("CARTESIAN_POINT('',(", "CARTESIAN_POINT('',(1.E300,0.,0.,");
}

/// Forty products, each holding the next one twice.
#[test]
fn products_that_double_forty_times_are_refused() {
    let solid = damage_tests::written(&crate::export::step::Model {
        products: vec![damage_tests::cube("block", 10.0)],
    });
    let from = solid.find("DATA;\n").unwrap() + 6;
    let own = &solid[from..solid.rfind("ENDSEC;").unwrap()];
    let part = own.split('#').find(|e| e.contains("=PRODUCT_DEFINITION("));
    let part = part.unwrap().split('=').next().unwrap();
    for deep in [3, 30] {
        let mut data = own.to_owned();
        for k in 0..deep {
            let (at, next) = (500_000 + 10 * k, 500_010 + 10 * k);
            let next = match k + 1 == deep {
                true => part.to_owned(),
                false => next.to_string(),
            };
            writeln!(data, "#{at}=PRODUCT_DEFINITION('','',$,$);").unwrap();
            for i in 1..=2 {
                let id = at + i;
                let what = "NEXT_ASSEMBLY_USAGE_OCCURRENCE";
                writeln!(data, "#{id}={what}('{i}','','',#{at},#{next},$);").unwrap();
            }
        }
        let read = read(&file(&data), "a.stp");
        match deep {
            3 => assert_eq!(read.unwrap().instances.len(), 8),
            _ => {
                let e = read.unwrap_err();
                assert_eq!(e.key, "err_step_bad_assembly");
                assert!(e.detail.contains("more than"), "{}", e.detail);
            }
        }
    }
}

/// Styles that point to each other from everywhere are walked once.
#[test]
fn styles_that_point_to_each_other_end() {
    let mut data = String::new();
    let all: Vec<String> = (1..200).map(|i| format!("#{i}")).collect();
    let all = all.join(",");
    for i in 1..200 {
        writeln!(data, "#{i}=PRESENTATION_STYLE_ASSIGNMENT(({all}));").unwrap();
    }
    data.push_str("#200=STYLED_ITEM('',(#1),#300);\n");
    let g = parse::parse(&file(&data)).unwrap();
    assert!(style::colours(&g).is_empty());
}
