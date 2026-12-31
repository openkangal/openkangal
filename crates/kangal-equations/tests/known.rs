// SPDX-License-Identifier: AGPL-3.0-or-later
//! Models with answers that are known.

use kangal_equations::{read, Changes, EquationError, Model, Seat};

fn model(text: &str) -> Result<Model, EquationError> {
    Model::new(&read(text)?, &Changes::default())
}

fn close(a: f64, b: f64, within: f64) {
    assert!((a - b).abs() <= within, "{a} is not {b}");
}

const PENDULUM: &str = "
    model Pendulum
      Real x(start = 1, fixed = true), y(start = 0), u, v, l;
      constant Real g = 9.81;
    equation
      der(x) = u;
      der(y) = v;
      der(u) = -l*x;
      der(v) = -l*y - g;
      x^2 + y^2 = 1;
    end Pendulum;";

#[test]
fn the_length_of_a_pendulum_is_differentiated_twice() {
    let m = model(PENDULUM).unwrap();
    assert_eq!(m.differentiated(), [1, 1, 0, 0, 2]);
    let twice = model(
        "model Pendulum Real x(start = 1), y, l; equation
           der(der(x)) = -l*x; der(der(y)) = -l*y - 9.81; x^2 + y^2 = 1; end Pendulum;",
    );
    assert_eq!(twice.unwrap().differentiated(), [0, 0, 2]);
}

/// Let go level: a quarter of a swing takes 0.591960487 s; there the speed is
/// `sqrt(2 g)` and the pull `3 g`.
#[test]
fn a_pendulum_stays_on_its_circle() {
    let mut m = model(PENDULUM).unwrap();
    for name in ["x", "y", "u", "v", "l"] {
        m.watch(name).unwrap();
    }
    let quarter = 0.591_960_487;
    let go = |time: f64, steps: usize| -> (Seat, Vec<f64>) {
        let mut seat = m.begin(&[]).unwrap();
        for _ in 0..steps {
            m.ahead(&mut seat, time / steps as f64).unwrap();
        }
        let shown = m.shown(&seat);
        (seat, shown)
    };
    let (_, at) = go(quarter, 400);
    close(at[0], 0.0, 1e-6);
    close(at[2], -4.429_447, 1e-5);
    close(at[4], 29.43, 1e-4);
    // Ten swings, a thousand steps.
    let (_, at) = go(40.0 * quarter, 1000);
    close(at[0].hypot(at[1]), 1.0, 1e-9);
    close(at[0], 1.0, 1e-4);
    close(at[1], 0.0, 2e-3);
}

const PARTS: &str = "
    connector Pin Real v; flow Real i; end Pin;
    partial model Two Pin p, n; Real v, i; equation
      v = p.v - n.v; i = p.i; p.i + n.i = 0; end Two;
    model Resistor extends Two; parameter Real R = 1; equation v = R*i; end Resistor;
    model Capacitor extends Two(v(start = 0, fixed = true)); parameter Real C = 1;
      equation i = C*der(v); end Capacitor;
    model Source extends Two; parameter Real U = 1; equation v = U; end Source;
    model Ground Pin p; equation p.v = 0; end Ground;";

/// 10 V through 2 ohm into 0.5 F: `10 (1 - exp(-t))`. A second capacitor
/// beside it takes a differentiation and makes one store of both.
#[test]
fn parts_with_pins_make_a_circuit() {
    let text = format!(
        "{PARTS} model Circuit output Real y; Source s(U = 10); Resistor r(R = 2);
           Capacitor a(C = 0.3), b(C = 0.2); Ground g;
         equation connect(s.p, r.p); connect(r.n, a.p); connect(a.p, b.p);
           connect(a.n, s.n); connect(b.n, s.n); connect(s.n, g.p); y = a.v; end Circuit;"
    );
    let m = model(&text).unwrap();
    assert!(m.differentiated().iter().sum::<usize>() > 0);
    let mut seat = m.begin(&[]).unwrap();
    for _ in 0..100 {
        m.ahead(&mut seat, 0.01).unwrap();
    }
    close(m.shown(&seat)[0], 10.0 * (1.0 - (-1.0f64).exp()), 1e-8);
}

#[test]
fn a_surplus_and_a_gap_are_named() {
    let why = |text: &str| model(text).unwrap_err().to_string();
    let own = why("model A Real x, y; equation x = 1; end A;");
    assert!(own.contains("nothing decides y"), "{own}");
    let own = why("model A Real x; equation x = 1;\n x = 2; end A;");
    assert!(own.contains("too many") && own.contains("line 2"), "{own}");
    let own = why("model A Real x, y; equation x = 1; x = time; end A;");
    assert!(own.contains("nothing decides y"), "{own}");
}

/// A sample counts beats, a `when` sees the value from before, and a truth
/// changes the equation.
#[test]
fn what_happens_at_events_reads_what_was_before() {
    let text = "
        model Count output Real y; discrete Real n(start = 0), m(start = 5); Real x(start = 0);
          Boolean high = n >= 2;
        equation
          when sample(1, 0.5) then n = pre(n) + 1; m = pre(n) + 10*n; end when;
          when high then reinit(x, 7); end when;
          der(x) = if high then 0 else 1;
          y = m;
        end Count;";
    let mut m = model(text).unwrap();
    let x = m.watch("x").unwrap();
    let mut seat = m.begin(&[]).unwrap();
    let settle = |seat: &mut Seat| {
        for _ in 0..20 {
            if !m.switch(seat).unwrap() {
                return;
            }
            m.solve(seat).unwrap();
        }
        panic!("it never rests");
    };
    settle(&mut seat);
    assert_eq!(m.next(seat.t), Some(1.0));
    m.ahead(&mut seat, 1.0).unwrap();
    settle(&mut seat);
    assert_eq!(m.shown(&seat)[0], 10.0);
    close(m.shown(&seat)[x], 1.0, 1e-12);
    assert_eq!(m.next(seat.t), Some(1.5));
    m.ahead(&mut seat, 0.5).unwrap();
    settle(&mut seat);
    assert_eq!(m.shown(&seat), [21.0, 7.0]);
    m.ahead(&mut seat, 0.25).unwrap();
    close(m.shown(&seat)[x], 7.0, 1e-12);
}

/// `der(x) = -x + 3` at rest from the start.
#[test]
fn an_equation_at_the_start_is_kept() {
    let mut m =
        model("model A Real x; initial equation der(x) = 0; equation der(x) = 3 - x; end A;")
            .unwrap();
    let x = m.watch("x").unwrap();
    let seat = m.begin(&[]).unwrap();
    close(m.shown(&seat)[x], 3.0, 1e-9);
}

/// A solar cell: light 8 A, 1e-9 A, 5 mohm, 20 ohm, 1.2, at 25 degrees; the
/// current at the voltage 0 and at the best one.
#[test]
fn a_block_that_is_not_straight_is_solved() {
    let m = model(
        "model Cell input Real V; output Real I(start = 8); parameter Real n = 1.2*1.380649e-23*298.15/1.602176634e-19;
         equation I = 8 - 1e-9*(exp((V + 0.005*I)/n) - 1) - (V + 0.005*I)/20; end Cell;",
    )
    .unwrap();
    let at = |v: f64| m.shown(&m.begin(&[v]).unwrap())[0];
    close(at(0.0), 7.998, 1e-5);
    close(at(0.702_897), 0.0, 3e-4);
}

/// The largest of forty numbers, the first being it, took twice as long with each more.
#[test]
fn the_largest_of_many_comes_at_once() {
    let m = model(
        "model A Real x[40]; output Real y;
         equation for i in 1:40 loop x[i] = 50 - i + time; end for; y = max(x); end A;",
    );
    let m = m.unwrap();
    let seat = m.begin(&[]).unwrap();
    close(m.shown(&seat)[0], 49.0, 1e-12);
}

/// Each hangs on the one before: the order of so many is found without going as deep.
#[test]
fn a_chain_as_long_as_a_model_can_be_is_put_in_order() {
    let m = model(
        "model A Real x[1500]; output Real y;
         equation x[1500] = 1; for i in 1:1499 loop x[i] = x[i+1] + 1; end for; y = x[1]; end A;",
    );
    let m = m.unwrap();
    let seat = m.begin(&[]).unwrap();
    close(m.shown(&seat)[0], 1500.0, 1e-9);
}
