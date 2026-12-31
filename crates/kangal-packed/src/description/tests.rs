// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::units::Base;

const TWO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<fmiModelDescription fmiVersion="2.0" modelName="Ball" guid="{1}" generationTool="By hand" numberOfEventIndicators="1">
  <CoSimulation modelIdentifier="Ball" canHandleVariableCommunicationStepSize="true"/>
  <UnitDefinitions>
    <Unit name="m"><BaseUnit m="1"/></Unit>
    <Unit name="km/h"><BaseUnit m="1" s="-1" factor="0.25"/></Unit>
  </UnitDefinitions>
  <TypeDefinitions>
    <SimpleType name="Height"><Real unit="m" min="0"/></SimpleType>
  </TypeDefinitions>
  <DefaultExperiment stopTime="3" stepSize="1e-2"/>
  <ModelVariables>
    <ScalarVariable name="h" valueReference="7" causality="output" initial="exact"><Real declaredType="Height" start="1"/></ScalarVariable>
    <ScalarVariable name="der(h)" valueReference="8"><Real derivative="1"/></ScalarVariable>
    <ScalarVariable name="v" valueReference="8" initial="exact"><Real start="0"/></ScalarVariable>
    <ScalarVariable name="der(v)" valueReference="9"><Real derivative="3"/></ScalarVariable>
    <ScalarVariable name="e" valueReference="10" causality="parameter" variability="tunable"><Real start="0.7"/></ScalarVariable>
  </ModelVariables>
  <ModelStructure>
    <Outputs><Unknown index="1"/></Outputs>
    <Derivatives><Unknown index="2" dependencies="3"/><Unknown index="4" dependencies=""/></Derivatives>
  </ModelStructure>
</fmiModelDescription>"#;

/// The same in 3.0, where the structure and the slopes name references.
const THREE: &str = r#"<fmiModelDescription fmiVersion="3.0" modelName="Ball" instantiationToken="{1}">
  <ModelExchange modelIdentifier="Ball" needsCompletedIntegratorStep="true"/>
  <CoSimulation modelIdentifier="Ball" canGetAndSetFMUState="true" fixedInternalStepSize="1e-3"/>
  <ModelVariables>
    <Float64 name="time" valueReference="0" causality="independent"/>
    <Float64 name="h" valueReference="7" causality="output" initial="exact" start="1"/>
    <Float64 name="v" valueReference="8" initial="exact" start="0"/>
    <Float64 name="der(h)" valueReference="17" derivative="7"/>
    <Float64 name="der(v)" valueReference="18" derivative="8"/>
    <Int32 name="n" valueReference="3" causality="input" start="4"/>
    <Float64 name="list" valueReference="4" causality="parameter" variability="fixed" start="1 2 3"><Dimension start="3"/></Float64>
    <String name="file" valueReference="5" causality="parameter" variability="fixed"><Start value="a.txt"/></String>
  </ModelVariables>
  <ModelStructure>
    <Output valueReference="7"/>
    <ContinuousStateDerivative valueReference="17" dependencies="8"/>
    <ContinuousStateDerivative valueReference="18" dependencies=""/>
    <EventIndicator valueReference="7"/>
  </ModelStructure>
</fmiModelDescription>"#;

#[test]
fn both_versions_are_read_into_one_form() {
    let two = read(TWO).unwrap();
    assert_eq!((two.version, two.token.as_str()), (Version::Two, "{1}"));
    assert_eq!(two.indicators, 1);
    let kind = two.in_step.as_ref().unwrap();
    assert!(kind.any_step && !kind.keeps_state && !kind.needs_tool);
    assert_eq!(
        (two.experiment.stop, two.experiment.start),
        (Some(3.0), None)
    );
    let h = two.variable("h").unwrap();
    assert_eq!((h.unit.as_deref(), h.min), (Some("m"), Some(0.0)));
    assert_eq!(h.start_number(), Some(1.0));
    let speed = two.units[1].base.unwrap();
    let expected = Base {
        powers: [0, 1, -1, 0, 0, 0, 0, 0],
        factor: 0.25,
        offset: 0.0,
    };
    assert_eq!(speed, expected);
    // The places of h and v, counted from 0.
    assert_eq!(two.states().collect::<Vec<_>>(), [0, 2]);

    let three = read(THREE).unwrap();
    assert_eq!(three.states().collect::<Vec<_>>(), [1, 2]);
    assert_eq!(three.indicators, 1);
    assert_eq!(three.in_step.as_ref().unwrap().inner_step, Some(1e-3));
    assert!(three.by_slopes.is_some());
    assert!(three.variable("list").unwrap().is_list);
    let file = three.variable("file").unwrap();
    assert_eq!(file.start.as_deref(), Some("a.txt"));
}

/// Not written: on everything. Empty: on nothing.
#[test]
fn no_list_of_what_it_hangs_on_is_not_an_empty_one() {
    for text in [TWO, THREE] {
        let own = read(text).unwrap().structure;
        assert_eq!(own.outputs[0].depends, None);
        assert_eq!(own.slopes[0].depends.as_ref().unwrap().len(), 1);
        assert_eq!(own.slopes[1].depends, Some(Vec::new()));
    }
}

#[test]
fn what_is_not_said_has_the_value_of_the_standard() {
    let two = read(TWO).unwrap();
    let initial = |d: &Description, n: &str| d.variable(n).unwrap().initial;
    assert_eq!(initial(&two, "e"), Some(Initial::Exact), "a parameter");
    assert_eq!(initial(&two, "der(h)"), Some(Initial::Calculated));
    assert_eq!(two.variable("v").unwrap().role, Role::Local);
    let three = read(THREE).unwrap();
    assert_eq!(initial(&three, "n"), Some(Initial::Exact), "an input");
    assert_eq!(initial(&three, "time"), None);
    let changes = |n: &str| three.variable(n).unwrap().changes;
    assert_eq!(changes("n"), Changes::Discrete, "a whole number");
    assert_eq!(changes("h"), Changes::Continuous);
    assert!(two.variable("e").unwrap().can_be_set());
    assert!(!two.variable("der(h)").unwrap().can_be_set());
}

#[test]
fn what_does_not_hold_together_is_refused() {
    let wrong = [
        (TWO, "fmiVersion=\"2.0\"", "fmiVersion=\"1.0\"", "version"),
        (TWO, "guid=\"{1}\"", "", "guid"),
        (TWO, "name=\"e\"", "name=\"h\"", "two variables"),
        (TWO, "start=\"0.7\"", "", "no value at the start"),
        (TWO, "start=\"0.7\"", "start=\"x\"", "none of its sort"),
        (TWO, "index=\"4\"", "index=\"9\"", "variable 9"),
        (TWO, "index=\"4\"", "index=\"0\"", "variable 0"),
        (TWO, "index=\"4\"", "index=\"5\"", "of no state"),
        (TWO, "Identifier=\"Ball\"", "Identifier=\"../B\"", "../B"),
        (THREE, "derivative=\"8\"", "derivative=\"99\"", "99"),
        (
            THREE,
            "derivative=\"8\"",
            "derivative=\"8\" start=\"1\"",
            "worked out",
        ),
    ];
    for (text, from, to, expected) in wrong {
        assert!(text.contains(from), "{from}");
        let why = read(&text.replacen(from, to, 1)).unwrap_err().to_string();
        assert!(why.contains(expected), "{to}: {why}");
    }
    let outside = r#"<!DOCTYPE a [<!ENTITY x SYSTEM "file:///etc/passwd">]>"#;
    assert!(read(&format!("{outside}{THREE}")).is_err());
}

#[test]
fn what_is_written_is_read_again() {
    let two = read(TWO).unwrap();
    assert_eq!(read(&write(&two).unwrap()).unwrap(), two);
    let mut three = read(THREE).unwrap();
    assert!(write(&three).is_err(), "a list is not given out");
    three.variables.truncate(6);
    // How many events there are is told by the structure alone in 3.0, and
    // we give out none.
    three.indicators = 0;
    three.text = "a < b & \"c\"\nnew line".into();
    assert_eq!(read(&write(&three).unwrap()).unwrap(), three);
}
