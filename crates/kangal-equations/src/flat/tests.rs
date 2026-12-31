// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::read;

fn flat(text: &str) -> Told<Flat> {
    flatten(&read(text)?, &Changes::default())
}

#[test]
fn parts_are_named_and_what_is_said_outside_counts_more() {
    let f = flat(
        "type Way = Real(unit = \"m\", start = 3);
         model Row parameter Integer n = 2; parameter Real k[n] = {1, 2}; Real x[n]; Way s;
         equation for i in 1:n loop x[i] = k[i]*time; end for; s = sum(x); end Row;
         model Wide extends Row(n = 3, k = {4, 5, 6}); end Wide;
         model Main Wide a; Row b(k = {7, 8}, s(start = 9)); end Main;",
    )
    .unwrap();
    assert_eq!(f.equations.len(), 3 + 1 + 2 + 1);
    let known = |n: &str| f.names[n].known().unwrap();
    assert_eq!((known("a.k[3]"), known("b.k[1]")), (6.0, 7.0));
    let start = |n: &str| f.unknowns.iter().find(|u| u.name == n).unwrap().start;
    assert_eq!((start("a.s"), start("b.s")), (3.0, 9.0));
}

#[test]
fn a_stranger_is_told_what_is_wrong() {
    let why = |text: &str| flat(text).unwrap_err().to_string();
    assert!(why("model A B b; end A;").contains("class B"));
    assert!(why("model A Real x = y; end A;").contains("no y"));
    assert!(why("model A parameter Real a = b, b = a; Real x = a; end A;").contains("itself"));
    assert!(why("model A A a; end A;").contains("itself"));
    assert!(why("model A input Real u; Real x = der(u); end A;").contains("differentiated"));
    assert!(why("model A Real x[3] = {1, 2}; end A;").contains("fewer"));
    assert!(why("model A Real x = bend(1); end A;").contains("bend"));
}

/// Few words that stand for more than there is time or memory for.
#[test]
fn a_model_that_unfolds_without_end_is_refused() {
    let why = |text: &str| flat(text).unwrap_err().to_string();
    // Nothing in the last class counts as an unknown.
    let rows = "model A parameter Real p = 1; end A; model B A a[2000]; end B;
        model C B b[2000]; end C; model D C c[2000]; end D;";
    assert!(why(rows).contains("too large"));
    let mut twice = String::from("model M0 end M0;");
    for i in 1..45 {
        let of = i - 1;
        twice += &format!("model M{i} extends M{of}; extends M{of}; end M{i};");
    }
    assert!(why(&twice).contains("too large"));
    let loops = "model A equation for i in 1:9999 loop for j in 1:9999 loop
        assert(i > 0, \"\"); end for; end for; end A;";
    assert!(why(loops).contains("too large"));
    // Each truth is made of the one before, twice.
    let mut truths = String::from("model A Real x = time; Boolean w0 = x > 1;");
    for i in 1..40 {
        let of = i - 1;
        truths += &format!("Boolean w{i} = w{of} and not w{of};");
    }
    truths += "Real y = if w39 then 1 else 2; end A;";
    assert!(why(&truths).contains("too large"));
}

#[test]
fn a_long_row_gives_each_place_its_own() {
    let all: Vec<String> = (0..2000).map(|i| i.to_string()).collect();
    let text = format!(
        "model A Real x[2000](start = {{{}}}); equation for i in 1:2000 loop x[i] = i; end for; end A;",
        all.join(",")
    );
    let f = flat(&text).unwrap();
    let start = |n: &str| f.unknowns.iter().find(|u| u.name == n).unwrap().start;
    assert_eq!((start("x[1]"), start("x[2000]")), (0.0, 1999.0));
}

/// Cells in a row, each defined by the next one.
#[test]
fn a_chain_of_parameters_may_be_as_long_as_the_model() {
    let mut text = String::from("model A Real y = p0;");
    for i in 0..1000 {
        text += &format!("parameter Real p{i} = (p{} + 1) * 1;", i + 1);
    }
    let whole = |last: &str| format!("{text} parameter Real p1000 = {last}; end A;");
    let known = |f: &Flat, n: &str| f.names[n].known();
    let f = flat(&whole("2")).unwrap();
    assert_eq!(
        (known(&f, "p0"), known(&f, "p999")),
        (Some(1002.0), Some(3.0))
    );
    let why = flat(&whole("p0")).unwrap_err().to_string();
    assert!(why.contains("is made of itself"), "{why}");
    let why = flat(&whole("y")).unwrap_err().to_string();
    assert!(why.contains("p1000 is not known before the run"), "{why}");
    // A row that is made of itself, from either end.
    let up = (1..500).map(|i| format!("a[{i}] + 1"));
    let up: Vec<String> = std::iter::once("1".to_owned()).chain(up).collect();
    let down = (2..=500).map(|i| format!("a[{i}] + 1"));
    let down: Vec<String> = down.chain(["1".to_owned()]).collect();
    for (row, first) in [(up, 1.0), (down, 500.0)] {
        let all = row.join(",");
        let text = format!("model A parameter Real a[500] = {{{all}}}; Real y = sum(a); end A;");
        let f = flat(&text).unwrap();
        assert_eq!(known(&f, "a[1]"), Some(first));
        assert_eq!(known(&f, "a[500]"), Some(501.0 - first));
    }
}

/// `a[i] = a[i-1] + 1` as equations, and truths that hang on each other.
#[test]
fn rows_of_equations_that_hang_on_each_other_are_taken() {
    let text = "model A Real a[500]; Boolean w[300]; equation a[1] = time;
        for i in 2:500 loop a[i] = a[i-1] + 1; end for;
        w[300] = time > 1; for i in 1:299 loop w[i] = not w[i+1]; end for; end A;";
    let f = flat(text).unwrap();
    assert_eq!((f.equations.len(), f.relations.len()), (500, 1));
}

#[test]
fn the_same_moments_are_one_beat() {
    let text = "model A discrete Real n(start = 0), m(start = 0); equation
        when sample(0, 1) then n = pre(n) + 1; end when;
        when sample(0, 1) then m = pre(m) + 1; end when; end A;";
    let f = flat(text).unwrap();
    assert_eq!((f.beats.len(), f.whens.len()), (1, 2));
}
