// SPDX-License-Identifier: AGPL-3.0-or-later
//! A path worked out by hand.

use super::*;

const PATH: &str = "\
G21
G90
M82 ; the thread counts on
G92 E0
G1 X0 Y0 Z0.2 F6000
G1 X40 Y0 E1.6 F1800
G1 X40 Y20 E2.4
M83
G1 X0 Y20 E1.6
G0 X10 Y10
G1 E-0.8
G1 E0.8
G2 X20 Y10 I5 J0 E0.5
G4 P500
";

fn near(got: f64, want: f64) {
    assert!(
        (got - want).abs() < 1e-6 * want.abs().max(1.0),
        "{got} for {want}"
    );
}

#[test]
fn beads_have_the_volume_of_the_thread() {
    let own = Path::read(PATH);
    assert_eq!(own.laid, 4);
    near(own.volume(), 10.823_768);
    near(own.time, 4.883_670);
    let straight = &own.beads[..3];
    for (b, volume) in straight.iter().zip([3.848_451, 1.924_226, 3.848_451]) {
        near(b.volume, volume);
        near(b.size()[0], 0.523_977);
        near(b.size()[1], 0.2);
    }
    assert!(own.unknown.is_empty() && !own.is_doubtful && !own.is_told);
    // The half circle goes over its middle, not under it.
    let highest = own.beads[3..].iter().map(|b| b.ends[1].y);
    assert!((highest.fold(0.0, f64::max) - 15.0).abs() < 0.2);
}

#[test]
fn its_skin_holds_as_much() {
    let (mesh, said) = read(PATH.as_bytes()).unwrap();
    let own = mesh.properties(1.0);
    near(own.volume.unwrap(), 10.823_768);
    let (lo, hi) = mesh.bounds().unwrap();
    assert!(lo.z > -0.01 && hi.z < 0.21, "{lo} {hi}");
    assert!(
        said.contains("4 moves lay 10.8") && said.contains("1.75"),
        "{said}"
    );
}

#[test]
fn an_arc_by_its_radius_is_the_same() {
    let by_centre = Path::read(PATH);
    let by_radius = Path::read(&PATH.replace("I5 J0", "R5"));
    near(by_radius.volume(), by_centre.volume());
    let quarter = "G1 X1 Y0 Z0.2 F600\nM83\nG3 X0 Y1 R1 E1\n";
    let own = Path::read(quarter);
    near(
        own.time,
        1.0f64.hypot(0.2) / 10.0 + std::f64::consts::FRAC_PI_2 / 10.0,
    );
    assert!(own
        .beads
        .iter()
        .all(|b| b.ends[0].x > -1e-9 && b.ends[0].y > -1e-9));
    let long = Path::read(&quarter.replace("R1", "R-1"));
    assert!(long.time > 2.5 * std::f64::consts::FRAC_PI_2 / 10.0);
}

#[test]
fn units_offsets_and_line_numbers_are_read() {
    let inch =
        "G20\nG91\nG1 Z0.01 F60\nN12 G1X1E0.1*71\n(a remark) G92 X0 Y0\nG90\nG1 X1 Y0 E0.2\n";
    let own = Path::read(inch);
    assert_eq!(own.laid, 2);
    near(own.beads[1].ends[1].x, 50.8);
    near(own.beads[0].size()[1], 0.254);
    let thread = Path::read("; filament_diameter = 2.85\nM83\nG1 X10 Z0.3 E1 F600");
    assert!(thread.is_told && thread.thread == 2.85);
    let volume = Path::read("M200 D1.75\nM83\nG1 X10 Z0.3 E1 F600");
    near(volume.volume(), 1.0);
}

#[test]
fn a_layer_is_as_high_as_its_step() {
    let layers = "M83\nG1 Z0.3 F600\nG1 X10 E1\nG1 Z0.5\nG1 X0 E1\nG1 Z0.3\nG1 Y5\nG1 X10 E1\n";
    let own = Path::read(layers);
    let high: Vec<f64> = own.beads.iter().map(|b| b.height.unwrap()).collect();
    for (got, want) in high.iter().zip([0.3, 0.2, 0.3]) {
        near(*got, want);
    }
}

#[test]
fn what_is_not_followed_is_named() {
    let own =
        Path::read("M83\nM221 S90\nM104 S200\nG5 X1\nG1 X10 Z0.2 E1 F600\nG91\nG90\nG1 X20 E3\n");
    let names: Vec<&str> = own.unknown.iter().map(|u| u.0.as_str()).collect();
    assert_eq!(names, ["G5", "M221"]);
    assert!(
        own.is_doubtful,
        "after G90 the thread counts on in some machines"
    );
    assert_eq!(read(b"G1 X10\n").unwrap_err().key, "err_path_no_beads");
}
