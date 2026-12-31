// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two stores of heat, 1 and 2 J/K, joined by 1 W/K, 100 and 0 K warm at the
//! start: at 2 s `100/3 + 200/3 e^-3` and `100/3 - 100/3 e^-3`, 100 J in all.
//! Each is a model that solves its own part exactly, so that what is lost is
//! lost at the joint. The numbers of the errors were worked out apart from
//! this code.

use super::*;

/// `c x' = u - x`, with `u` going straight over the step.
struct Store {
    c: f64,
    x: f64,
    input: (f64, f64),
    kept: f64,
    slopes: bool,
}

impl Store {
    fn new(c: f64, x: f64, slopes: bool) -> Store {
        Store {
            c,
            x,
            input: (0.0, 0.0),
            kept: 0.0,
            slopes,
        }
    }
}

impl Member for Store {
    fn set(&mut self, _: usize, value: f64, slope: f64) -> Result<(), PackedError> {
        self.input = (value, slope);
        Ok(())
    }

    fn get(&mut self, _: usize) -> Result<f64, PackedError> {
        Ok(self.x)
    }

    fn step(&mut self, _: f64, h: f64) -> Result<Went, PackedError> {
        let (u, s) = self.input;
        let e = (-h / self.c).exp();
        self.x = self.x * e + u * (1.0 - e) + s * (h - self.c * (1.0 - e));
        Ok(Went::On)
    }

    fn takes_slopes(&self) -> bool {
        self.slopes
    }

    fn keep(&mut self) -> Result<(), PackedError> {
        self.kept = self.x;
        Ok(())
    }

    fn go_back(&mut self) -> Result<(), PackedError> {
        self.x = self.kept;
        Ok(())
    }
}

/// The error of the first at 2 s, and the heat in both.
fn two(way: Way, step: f64, slopes: bool) -> (f64, f64) {
    let mut a = Store::new(1.0, 100.0, slopes);
    let mut b = Store::new(2.0, 0.0, slopes);
    let joint = |from, to| Joint {
        from: (from, 0),
        to: (to, 0),
    };
    let steps = Steps {
        start: 0.0,
        stop: 2.0,
        step,
    };
    let joints = [joint(0, 1), joint(1, 0)];
    let mut members: [&mut dyn Member; 2] = [&mut a, &mut b];
    let told = run(&mut members, &joints, way, steps, &mut |_, _| Ok(true)).unwrap();
    assert_eq!(told.time, 2.0);
    let exact = 100.0 / 3.0 + 200.0 / 3.0 * (-3.0f64).exp();
    (a.x - exact, a.x + 2.0 * b.x)
}

const THREE_TIMES: Way = Way::Repeated {
    within: 0.0,
    most: 3,
};

#[test]
fn two_stores_lose_at_the_joint_what_was_worked_out() {
    let expected = [
        (Way::AtOnce, 0.2, 0.352, 103.147),
        (Way::AtOnce, 0.1, 0.186, 101.579),
        (Way::AtOnce, 0.05, 0.096, 100.791),
        (Way::InTurn, 0.2, -3.110, 90.672),
        (Way::InTurn, 0.1, -1.570, 95.290),
        (Way::InTurn, 0.05, -0.789, 97.635),
        (THREE_TIMES, 0.2, 0.0209, 100.173),
        (THREE_TIMES, 0.1, 0.0051, 100.041),
        (THREE_TIMES, 0.05, 0.0013, 100.010),
    ];
    for (way, step, error, heat) in expected {
        let (e, q) = two(way, step, true);
        assert!((e - error).abs() < 1e-3, "{way:?} {step}: {e}");
        assert!((q - heat).abs() < 1e-3, "{way:?} {step}: {q}");
    }
}

/// Half the step: half the error, repeated a quarter, also for models that
/// take only one value for the step.
#[test]
fn the_error_falls_as_it_should() {
    let falls = |way, slopes| two(way, 0.1, slopes).0 / two(way, 0.05, slopes).0;
    assert!((falls(Way::AtOnce, false) - 2.0).abs() < 0.15);
    assert!((falls(Way::InTurn, false) - 2.0).abs() < 0.15);
    let settled = Way::Repeated {
        within: 1e-12,
        most: 60,
    };
    for slopes in [true, false] {
        let by = falls(settled, slopes);
        assert!((by - 4.0).abs() < 0.3, "{by}");
    }
}

#[test]
fn a_model_that_cannot_go_back_is_not_repeated() {
    struct Deaf;
    impl Member for Deaf {
        fn set(&mut self, _: usize, _: f64, _: f64) -> Result<(), PackedError> {
            Ok(())
        }
        fn get(&mut self, _: usize) -> Result<f64, PackedError> {
            Ok(0.0)
        }
        fn step(&mut self, t: f64, _: f64) -> Result<Went, PackedError> {
            Ok(if t > 0.45 { Went::Ended } else { Went::On })
        }
    }
    let steps = |step| Steps {
        start: 0.0,
        stop: 1.0,
        step,
    };
    let go = |way| {
        let mut deaf = Deaf;
        run(&mut [&mut deaf], &[], way, steps(0.1), &mut |_, _| Ok(true))
    };
    assert!(matches!(go(THREE_TIMES), Err(PackedError::Unfit(_))));
    // It ends with the step that begins at 0.5.
    let told = go(Way::AtOnce).unwrap();
    assert!(told.ended && told.steps == 6, "{told:?}");
    assert_eq!(steps(0.3).count().unwrap(), 4);
    assert!(!steps(0.3).is_whole() && steps(0.1).is_whole());
    assert_eq!(steps(0.1).count().unwrap(), 10);
    assert!(steps(0.0).count().is_err() && steps(1e-9).count().is_err());
}
