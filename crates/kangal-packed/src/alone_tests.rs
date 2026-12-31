// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::description::read;
use crate::together::Went;

const MODEL: &str = r#"<fmiModelDescription fmiVersion="3.0" modelName="Sum" instantiationToken="1">
  <CoSimulation modelIdentifier="Sum"/>
  <DefaultExperiment stopTime="2" stepSize="0.5"/>
  <ModelVariables>
    <Float64 name="u" valueReference="1" causality="input" start="0" max="9"/>
    <Float64 name="k" valueReference="2" causality="parameter" variability="fixed" start="1"/>
    <Float64 name="y" valueReference="3" causality="output"/>
  </ModelVariables>
  <ModelStructure><Output valueReference="3"/></ModelStructure>
</fmiModelDescription>"#;

/// `y' = u` with `u` held over the step.
struct Sum {
    u: f64,
    y: f64,
}

impl Member for Sum {
    fn set(&mut self, input: usize, value: f64, _: f64) -> Result<(), PackedError> {
        assert_eq!(input, 0);
        self.u = value;
        Ok(())
    }
    fn get(&mut self, output: usize) -> Result<f64, PackedError> {
        assert_eq!(output, 2);
        Ok(self.y)
    }
    fn step(&mut self, _: f64, h: f64) -> Result<Went, PackedError> {
        self.y += h * self.u;
        Ok(Went::On)
    }
}

fn given(name: &str, points: &[[f64; 2]]) -> Given {
    Given {
        name: name.into(),
        points: points.to_vec(),
    }
}

#[test]
fn an_input_over_time_is_that_of_the_start_of_each_step() {
    let of = read(MODEL).unwrap();
    let asked = Run {
        given: vec![given("u", &[[0.5, 2.0], [1.5, 4.0]])],
        ..Run::default()
    };
    let plan = asked.plan(&of).unwrap();
    assert_eq!((plan.steps.stop, plan.steps.step), (2.0, 0.5));
    assert_eq!((plan.starts[0], plan.wanted.clone()), ((0, 2.0), vec![2]));
    let mut sum = Sum { u: 0.0, y: 0.0 };
    let course = run(&mut sum, &plan, vec!["y".into()], &mut |_| true).unwrap();
    // u is 2, 2, 3 and 4 over the four steps.
    let y: Vec<f64> = course.values.iter().map(|v| v[0]).collect();
    assert_eq!(y, [0.0, 1.0, 2.0, 3.5, 5.5]);
    assert_eq!(course.times, [0.0, 0.5, 1.0, 1.5, 2.0]);
    assert!(!course.ended);
    let stopped = run(&mut sum, &plan, Vec::new(), &mut |part| part < 0.4);
    assert_eq!(stopped, Err(PackedError::Stopped));
}

#[test]
fn what_does_not_fit_the_model_is_told_before_it_runs() {
    let of = read(MODEL).unwrap();
    let why = |asked: Run| asked.plan(&of).unwrap_err().to_string();
    let with = |g: Given| Run {
        given: vec![g],
        ..Run::default()
    };
    assert!(why(with(given("w", &[[0.0, 1.0]]))).contains("no variable w"));
    assert!(why(with(given("y", &[[0.0, 1.0]]))).contains("cannot be given"));
    assert!(why(with(given("u", &[[0.0, 10.0]]))).contains("out of the range"));
    let moving = given("k", &[[0.0, 1.0], [1.0, 2.0]]);
    assert!(why(with(moving)).contains("over time"));
    let step = |step| Run {
        step: Some(step),
        ..Run::default()
    };
    assert!(why(step(0.3)).contains("equal steps"));
    assert!(why(step(-1.0)).contains("above 0"));
    let wanted = Run {
        wanted: vec!["z".into()],
        ..Run::default()
    };
    assert!(why(wanted).contains("no variable z"));
}
