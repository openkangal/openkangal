// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laws of their own in whole bodies: the same numbers as the laws of the
//! program give, warmth, and steps that a law finds too long.

use super::super::test_parts::*;
use super::super::{
    Beyond, Cause, Ending, Hardening, Law, LoadSet, Particles, PointMemory, Study, MOST_NODES,
    MOST_POINTS,
};
use super::*;
use crate::coupling::Model;

fn own(law: Law) -> Law {
    Law::Own(OwnLaw::new(BuiltIn::new(law).unwrap()))
}

fn curve() -> Hardening {
    let points = vec![[0.0, YIELD], [0.01, 300.0], [0.1, 400.0]];
    Hardening::table(points, Beyond::Hold).moving(0.4)
}

/// A bar that is held at one end and pulled aside at the other.
fn bent(parabolic: bool, force: f64) -> Model {
    let mesh = block([20.0, 5.0, 5.0], [4, 1, 1], parabolic, straight);
    let mut problem = empty();
    for dof in 0..3 {
        hold(&mut problem, &mesh, "x0", dof, 0.0);
    }
    force_on(&mut problem, &mesh, "x1", [0.0, 0.0, force]);
    one(mesh, problem)
}

#[test]
fn a_law_of_the_program_gives_the_same_as_a_law_of_its_own() {
    // Elastic bodies differ with large displacements: there the program takes
    // an energy of the volume that no logarithm gives.
    let cases = [
        (steel(), false, 100.0),
        (metal(curve()), false, 300.0),
        (metal(curve()), true, 300.0),
    ];
    // With middle nodes a part of the volume stands apart until the metal flows. A law
    // of its own does not say where that begins: 0.001 stands for 0.00099.
    for (parabolic, part) in [(false, 1e-5), (true, 5e-3)] {
        for (law, large, force) in &cases {
            let model = bent(parabolic, *force);
            let [a, b] = [law.clone(), own(law.clone())].map(|law| {
                let mut study = Study {
                    large: *large,
                    ..Study::new(&model, vec![law])
                };
                // The elastic law of the program is one step whatever is asked.
                study.control.largest = 0.25;
                study = study.then("Back", 0.0);
                let out = compute(&study);
                assert_eq!(out.ending, Ending::Complete);
                out
            });
            for (a, b) in a.kept.iter().zip(&b.kept) {
                let (a, b) = (&a.bodies[0], &b.bodies[0]);
                let most = |v: &[f64]| v.iter().fold(1e-9f64, |m, x| m.max(x.abs()));
                let same = |a: &[f64], b: &[f64], scale: f64, what: &str| {
                    for (a, b) in a.iter().zip(b) {
                        assert!((a - b).abs() < part * scale, "{what}: {a} is not {b}");
                    }
                };
                let far = most(&a.displacement).max(1e-3);
                same(&a.displacement, &b.displacement, far, "displacement");
                same(
                    a.stress.as_flattened(),
                    b.stress.as_flattened(),
                    YIELD,
                    "stress",
                );
                same(&a.plastic_strain, &b.plastic_strain, 0.01, "plastic strain");
            }
            let last = |o: &super::super::Outcome| o.history[o.history.len() - 1].clone();
            let (a, b) = (last(&a), last(&b));
            assert!((a.plastic_work - b.plastic_work).abs() <= 10.0 * part * a.plastic_work);
            assert!((a.quality.energy - b.quality.energy).abs() < 1e-3);
        }
    }
}

/// Warm and held along x only: `-E a` along x, nothing across, whoever takes
/// the warmth off, the volume of the elements or the law.
#[test]
fn a_warm_bar_presses_whatever_law_it_has() {
    let mesh = block([20.0, 5.0, 5.0], [3, 1, 1], true, straight);
    let mut problem = empty();
    for (set, dof) in [("x0", 0), ("x1", 0), ("y0", 1), ("z0", 2)] {
        hold(&mut problem, &mesh, set, dof, 0.0);
    }
    let model = one(mesh, problem);
    let warmth = 5e-4;
    for law in [own(steel()), own(metal(curve()))] {
        for large in [false, true] {
            let mut study = Study {
                large,
                ..Study::new(&model, vec![law.clone()])
            };
            study.loads = vec![LoadSet {
                free_strain: vec![warmth],
                ..LoadSet::default()
            }];
            let out = compute(&study);
            assert_eq!(out.ending, Ending::Complete);
            for s in &out.kept[0].bodies[0].stress {
                close(s[0], -YOUNG * warmth, 2e-3, "along");
                assert!(s[1].abs() < 0.3 && s[2].abs() < 0.3, "{s:?}");
            }
        }
    }
}

/// Elastic, but it takes no step that strains it by more than `most`, and no
/// strain above `end`.
#[derive(Debug)]
struct Careful {
    most: f64,
    end: f64,
}

impl PointLaw for Careful {
    fn about(&self) -> About {
        BuiltIn::new(steel()).unwrap().about()
    }

    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        let more = (0..6).map(|k| (step.strain[k] - step.before[k]).abs());
        let more = more.fold(0.0, f64::max);
        if more > self.most {
            return Err(PointFault::TooLong(self.most / more));
        }
        if step.strain.iter().any(|e| e.abs() > self.end) {
            return Err(PointFault::EndOfData("the strain of the test"));
        }
        BuiltIn::new(steel()).unwrap().answer(step, kept, keeps)
    }
}

fn pulled(law: Careful, strain: f64) -> super::super::Outcome {
    let mesh = block([10.0, 5.0, 5.0], [2, 1, 1], true, straight);
    let mut problem = empty();
    for (set, dof) in [("x0", 0), ("y0", 1), ("z0", 2)] {
        hold(&mut problem, &mesh, set, dof, 0.0);
    }
    pressure_on(&mut problem, &mesh, "x1", -YOUNG * strain);
    let model = one(mesh, problem);
    compute(&Study::new(&model, vec![Law::Own(OwnLaw::new(law))]))
}

#[test]
fn a_step_that_is_too_long_for_a_law_is_cut() {
    let easy = Careful {
        most: 0.03e-3,
        end: 1.0,
    };
    let out = pulled(easy, 1e-3);
    assert_eq!(out.ending, Ending::Complete);
    assert!(out.history.len() > 30, "{}", out.history.len());
    close(out.kept[0].bodies[0].stress[0][0], 210.0, 1e-4, "stress");
    let short = Careful {
        most: 1.0,
        end: 0.5e-3,
    };
    let out = pulled(short, 1e-3);
    let Ending::Limit(limit) = &out.ending else {
        panic!("{:?}", out.ending);
    };
    let fault = PointFault::EndOfData("the strain of the test");
    assert!(matches!(limit.cause, Cause::Law { fault: f, .. } if f == fault));
    assert!((limit.at.part - 0.5).abs() < 0.01, "{}", limit.at.part);
    assert!(limit.to_string().contains("the strain of the test"));
}

/// The engine that steps through time asks the same law.
#[test]
fn an_element_of_an_impact_answers_the_same() {
    let mesh = block([2.0, 1.0, 1.0], [1, 1, 1], true, straight);
    let laws = [metal(curve()), own(metal(curve()))];
    let bodies = laws.map(|law| Particles::new(&mesh, &law).unwrap());
    for e in 0..bodies[0].elements() {
        let answers = bodies.each_ref().map(|body| {
            let mut u = [[0.0; 3]; MOST_NODES];
            for (u, &n) in u.iter_mut().zip(body.element(e)) {
                let [x, y, z] = mesh.nodes[n as usize];
                *u = [0.02 * x + 0.01 * y * z, -0.005 * y, 0.01 * x * y];
            }
            let mut memory = [PointMemory::NEW; MOST_POINTS];
            let mut force = [0.0; 30];
            let own = body.answer(e, &u, (&[50.0; MOST_POINTS], 1e-6), &mut memory, &mut force);
            assert_eq!(own.fault, None);
            let stress = body.stress(e, 0, &u, 50.0, &memory[0]);
            (force, stress, memory[0].gathered)
        });
        let [(f, s, p), (g, t, q)] = &answers;
        assert!(*p > 0.0);
        close(*q, *p, 1e-9, "plastic strain");
        for (a, b) in f.iter().chain(s).zip(g.iter().chain(t)) {
            assert!((a - b).abs() < 1e-6 * YIELD, "{a} is not {b}");
        }
    }
}

#[test]
fn a_law_that_no_study_can_take_is_refused() {
    #[derive(Debug)]
    struct Slanted;
    impl PointLaw for Slanted {
        fn about(&self) -> About {
            About {
                symmetric: false,
                ..BuiltIn::new(steel()).unwrap().about()
            }
        }
        fn answer(
            &self,
            _: &PointStep,
            _: &[f64],
            _: &mut [f64],
        ) -> Result<PointAnswer, PointFault> {
            Err(PointFault::Failed("never asked"))
        }
    }
    let law = Law::Own(OwnLaw::new(Slanted));
    let why = law.check("Part", false).unwrap_err().to_string();
    assert!(why.contains("symmetry"), "{why}");
}
