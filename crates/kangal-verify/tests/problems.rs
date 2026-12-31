// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every solved problem against its reference. The daily tests go up to the
//! first size that is judged; the finer sizes are in the ignored tests, one
//! for each problem too (`cargo test --release -p kangal-verify -- --ignored`).
//! Problems that take minutes even so stand under `long`: ignored as a whole. Under `off`
//! stands what a known fault keeps from its reference.
//!
//! An accepted error is agreed before the computation. When a test fails,
//! the solver, the mesher or the reference is wrong: find out which, and do
//! not widen the error (docs/design/verification.md).

use kangal_verify::{find, study, Method, Status, Study, ROUNDING};

fn solved(id: &str) -> (kangal_verify::Problem, Method) {
    let p = find(id).unwrap_or_else(|| panic!("no problem {id}"));
    match p.status {
        Status::Solved(m) => (p, m),
        Status::Open(needs) => panic!("{id} needs {needs}"),
    }
}

fn run(id: &str, sizes: usize) -> Study {
    let s = study(&solved(id).0, sizes).unwrap_or_else(|e| panic!("{id}: {e}"));
    for (size, r) in &s.runs {
        println!("{id} at {size}: {} elements, {} nodes", r.elements, r.nodes);
        for (c, v) in s.problem.checks.iter().zip(&r.values) {
            println!(
                "  {}: {v:.6e}, reference {:.6e}, error {:.3e}, accepted {:?}",
                c.quantity,
                c.reference,
                c.error(*v),
                c.accept
            );
        }
    }
    for (c, o) in s.problem.checks.iter().zip(s.outcomes()) {
        println!("  {}: order {:?}", c.quantity, o.order);
    }
    assert!(s.passed(), "{id} is off its reference");
    s
}

fn daily(id: &str) {
    run(id, solved(id).1.judged_from + 1);
}

/// All sizes; refinement must not lead away from an exact reference.
fn whole(id: &str) {
    let s = run(id, usize::MAX);
    let (coarse, fine) = (&s.runs[0].1, &s.runs[s.runs.len() - 1].1);
    for (i, c) in s.problem.checks.iter().enumerate() {
        let (first, last) = (c.error(coarse.values[i]), c.error(fine.values[i]));
        // Below these limits the errors are rounding of large systems.
        if c.exact && last > 1e3 * ROUNDING {
            assert!(last < first, "{id}, {}: {first:e} to {last:e}", c.quantity);
        }
    }
}

macro_rules! problems {
    (daily { $($name:ident $id:literal,)* } long { $($long:ident $long_id:literal,)* }
     off { $($off:ident $off_id:literal,)* }) => {
        $(#[test]
        fn $name() {
            daily($id);
        })*

        mod all_sizes {
            $(#[test]
            #[ignore = "minutes in a debug build"]
            fn $name() {
                super::whole($id);
            })*
            $(#[test]
            #[ignore = "minutes in a debug build"]
            fn $long() {
                super::whole($long_id);
            })*
        }

        /// Up to the first size judged these take minutes as well.
        mod first_sizes {
            $(#[test]
            #[ignore = "minutes in any build"]
            fn $long() {
                super::daily($long_id);
            })*
        }

        $(#[test]
        #[ignore = "known fault: off its reference, docs/KNOWN-FAULTS.md, heat and flow"]
        fn $off() {
            daily($off_id);
        })*

        /// A problem added to the list needs its line here.
        #[test]
        fn every_solved_problem_is_tested() {
            let tested = [$($id,)* $($long_id,)* $($off_id),*];
            for p in kangal_verify::all() {
                let solved = matches!(p.status, Status::Solved(_));
                assert_eq!(tested.contains(&p.id), solved, "{}", p.id);
            }
        }
    };
}

problems! {
    daily {
        patch_test "patch-test",
        bar_tension "bar-tension",
        cantilever_force "cantilever-force",
        cantilever_end_moment "cantilever-end-moment",
        torsion_round_bar "torsion-round-bar",
        curved_beam_bending "curved-beam-bending",
        curved_cantilever "curved-cantilever",
        thick_cylinder "thick-cylinder",
        sphere_pressure "sphere-pressure",
        plate_with_hole "plate-with-hole",
        thick_plate "nafems-le10",
        superposition "superposition",
        balance "balance",
        hanging_bar "hanging-bar",
        rubber_tube "rubber-tube",
        skew_panel "skew-panel",
        sliding_bar_frequency "sliding-bar-frequency",
        pressed_round_crack "pressed-round-crack",
        magnet_in_a_bore "magnet-in-a-bore",
        spinning_disc "spinning-disc",
        held_bar_heated "held-bar-heated",
        bimetal_strip "bimetal-strip",
        press_fit "press-fit",
        ball_on_plane "ball-on-plane",
        block_on_slope "block-on-slope",
        hinged_beam "hinged-beam",
        sliding_rings "sliding-rings",
        glued_lap "glued-lap",
        cantilever_frequency "cantilever-frequency",
        euler_column "euler-column",
        resonance "resonance",
        spinning_sector "spinning-sector",
        ring_diameters "ring-diameters",
        sudden_pull "sudden-pull",
        bar_wave "bar-wave",
        bars_meeting "bars-meeting",
        elastica "elastica",
        rubber_block "rubber-block",
        pressed_seat "pressed-seat",
        tube_wall_heat "cylinder-wall-heat",
        plate_with_convection "nafems-t4",
        bar_with_sine_temperature "nafems-t3",
        fin_in_air "fin-in-air",
        bars_in_contact "bars-in-contact",
        cylinder_cone_sphere "nafems-le11",
        disc_missions "disc-missions",
        layered_material "layered-material",
        optimised_beam "optimised-beam",
        soap_film "soap-film",
        hanging_strip "hanging-strip",
        cloth_on_sphere "cloth-on-sphere",
        tubes_that_radiate "tubes-that-radiate",
        shield_between_plates "shield-between-plates",
        freezing_melt "freezing-melt",
        running_spot "running-spot",
        coaxial_line "coaxial-line",
        coaxial_line_wave "coaxial-line-wave",
        round_cavity "round-cavity",
        sphere_in_a_field "sphere-in-a-field",
        disc_capacitor "disc-capacitor",
        charged_ball "charged-ball",
        plate_that_pulls "plate-that-pulls",
        long_coil "long-coil",
        wire_pair "wire-pair",
        iron_in_a_coil "iron-in-a-coil",
        ball_magnets "ball-magnets",
        wire_at_high_frequency "wire-at-high-frequency",
        rod_in_a_coil "rod-in-a-coil",
        wire_with_current "wire-with-current",
        plate_over_channel "plate-over-channel",
        pipe_laminar "pipe-laminar",
        turning_shaft "turning-shaft",
        lid_cavity "lid-cavity",
        backward_step "backward-step",
        flat_plate "flat-plate",
        flat_plate_layers "flat-plate-layers",
        walls_that_shine "walls-that-shine",
        gas_that_swallows_light "gas-that-swallows-light",
        cylinder_steady "cylinder-steady",
        cylinder_shedding "cylinder-shedding",
        cylinder_shedding_found_steps "cylinder-shedding-found-steps",
        decaying_eddies "eddies-that-decay",
        pipe_turbulent "pipe-turbulent",
        pipe_rough "pipe-rough",
        warm_channel "warm-channel",
        warm_cavity "warm-cavity",
        cooled_plate "cooled-plate",
        channel_behind_plate "channel-behind-plate",
        nozzle_free "nozzle-free",
        nozzle_shock "nozzle-shock",
        nozzle_burnt "nozzle-burnt",
        nozzle_dense "nozzle-dense",
        kerosene_flame "kerosene-flame",
        shock_tube "shock-tube",
        wedge_shock "wedge-shock",
        sliding_wall_heat "sliding-wall-heat",
        turning_drum "turning-drum",
        shell_roof "shell-roof",
        pinched_cylinder "pinched-cylinder",
        holed_hemisphere "holed-hemisphere",
        twisted_strip "twisted-strip",
        thin_plate "thin-plate",
        portal_frame "portal-frame",
        centre_crack "centre-crack",
        round_crack "round-crack",
        pendulum "pendulum",
        double_pendulum "double-pendulum",
        parallel_four_bar "parallel-four-bar",
        crank_and_rocker "crank-and-rocker",
        slider_crank "slider-crank",
        spinning_top "spinning-top",
        sliding_block "sliding-block",
        damped_mass "damped-mass",
        box_resonances "box-resonances",
        round_pipe_resonances "round-pipe-resonances",
        echo_in_pipe "echo-in-pipe",
        expansion_chamber "expansion-chamber",
        breathing_ball "breathing-ball",
        piston_in_wall "piston-in-wall",
        plate_with_water "plate-with-water",
        three_tanks "three-tanks",
        counterflow_cooler "counterflow-cooler",
        emptying_bottle "emptying-bottle",
        swinging_water "swinging-water",
    }
    long {
        turbulent_step "turbulent-step",
        sharp_tee "sharp-tee",
        blunt_body "blunt-body",
        turbulent_plate "turbulent-plate",
        plastic_cylinder "plastic-cylinder",
        bar_on_wall "bar-on-wall",
        dropped_ball "dropped-ball",
        beam_collapse "beam-collapse",
        holed_plate_collapse "holed-plate-collapse",
        even_moment "even-moment",
        column_collapse "column-collapse",
        creeping_tube "creeping-tube",
        edge_crack "edge-crack",
        slanted_crack "slanted-crack",
        turning_crack "turning-crack",
        compact_specimen "compact-specimen",
        leaning_round_crack "leaning-round-crack",
        growing_round_crack "growing-round-crack",
        half_ellipse "half-ellipse",
    }
    off {
        plate_turns_by_stream "plate-turns-by-stream",
        turbulent_plate_liquid "turbulent-plate-liquid",
        flame_in_a_chamber "flame-in-a-chamber",
        plate_turns_in_place "plate-turns-in-place",
    }
}
