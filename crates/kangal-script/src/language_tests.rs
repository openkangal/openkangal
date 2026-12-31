// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the language means.

use crate::test_host::result;
use crate::{number_text, quoted};

fn gives(text: &str, expected: &str) {
    assert_eq!(result(text).as_deref(), Ok(expected), "{text}");
}

fn fails(text: &str, line: u32, part: &str) {
    let e = result(text).expect_err(text);
    assert_eq!(e.line, line, "{text}: {e}");
    assert!(e.message.contains(part), "{text}: {e}");
}

#[test]
fn signs_have_their_usual_rank() {
    gives("1 + 2 * 3", "7");
    gives("(1 + 2) * 3", "9");
    gives("2 ** 3 ** 2", "512");
    gives("-2 ** 2", "-4");
    gives("5 / 2", "2.5");
    gives("7 % 4 - 1", "2");
    gives("1 < 2 && 3 >= 3 || false", "true");
    gives("!(1 == 1)", "false");
}

#[test]
fn a_plate_of_holes_is_counted_with_loops_and_functions() {
    let text = r#"
        // Holes of a bolt circle, as places.
        fn place(i, count, radius) {
            let angle = 360 / count * i;
            [round(radius * cos(angle), 6), round(radius * sin(angle), 6)]
        }
        let places = [];
        for i in 0..4 { places.push(place(i, 4, 25)); }
        places
    "#;
    gives(text, "[[25, 0], [0, 25], [-25, 0], [0, -25]]");
}

#[test]
fn loops_break_and_continue() {
    let text = "let n = 0; let i = 0;
        loop { i += 1; if i > 10 { break; } if i % 2 == 0 { continue; } n += i; }
        while n < 100 { n *= 2; }
        n";
    gives(text, "100");
    gives("let t = \"\"; for c in [\"a\", \"b\"] { t += c; } t", "ab");
    gives("let t = \"\"; for k in #{b: 1, a: 2} { t += k; } t", "ab");
    gives("let s = 0; for i in 1..=4 { s += i; } s", "10");
}

#[test]
fn lists_and_maps_are_values() {
    gives(
        "let a = [1, [2, 3]]; let b = a; b[1][0] = 9; `${a} ${b}`",
        "[1, [2, 3]] [1, [9, 3]]",
    );
    gives("let m = #{x: 1}; m.y = 2; m.x += 4; m", "#{x: 5, y: 2}");
    gives(
        "let a = [3, 1, 2]; a.sort(); a.push(4); a.remove(0); a.reverse(); a",
        "[4, 3, 2]",
    );
    gives("let m = #{l: [1]}; m.l.push(2); len(m.l)", "2");
    gives("[1, 2, 3][-1]", "3");
    gives("let a = [1]; a.insert(1, 2); a.pop() + a.len()", "3");
}

#[test]
fn texts_take_values_and_escapes() {
    gives("`${1 + 1} of ${\"}\"} ${thing()}`", "2 of } Thing.7");
    gives(r#""a\"b\u{41}""#, "a\"bA");
    gives("\"d = \" + 8.50", "d = 8.5");
    gives("join([1, 2], \"-\")", "1-2");
    gives("pad(7, 3, \"0\")", "007");
    gives("fixed(2, 2)", "2.00");
}

#[test]
fn a_part_of_an_object_comes_from_the_host() {
    gives("thing().id", "7");
    fails("thing().size", 1, "a thing has no size");
}

#[test]
fn quarter_turns_are_exact() {
    gives("[sin(90), cos(90), sin(180), cos(270)]", "[1, 0, 0, 0]");
}

#[test]
fn mistakes_are_said_at_their_line() {
    fails("let a = 1;\nlet b = c;", 2, "there is no variable c");
    fails("let width = 1;\nwidht + 1", 2, "did you mean width?");
    fails("\nroudn(1.5)", 2, "did you mean round?");
    fails("let a = 1\nlet b = 2;", 2, "expected `;`");
    fails("if true {\n1;", 1, "not closed");
    fails("let l = [1];\n\nl[3]", 3, "there is no item 3");
    fails("1 / 0", 1, "no number");
    fails("1 + true", 1, "needs two numbers");
    fails("const A = 1; A = 2;", 1, "constant");
    fails("sqrt(1, 2)", 1, "takes 1 values");
    fails("let d = 8mm;", 1, "units are not written");
    fails("break;", 1, "outside of a loop");
    fails("fn round(x) { x }", 1, "already");
    fails("refuse()", 1, "refused");
    fails("fail(\"no hole found\")", 1, "no hole found");
}

#[test]
fn a_function_of_the_script_goes_before_one_of_the_host() {
    gives("fn refuse(x) { x + 1 }\nrefuse(1)", "2");
    gives("fn note(a, b) { a * b }\nnote(2, 3)", "6");
}

#[test]
fn constants_are_seen_in_functions_and_variables_are_not() {
    gives("const D = 8; fn r() { D / 2 } r()", "4");
    fails(
        "let d = 8; fn r() { d / 2 } r()",
        1,
        "there is no variable d",
    );
}

#[test]
fn numbers_and_texts_read_back_as_they_were_written() {
    for n in [
        0.1 + 0.2,
        1e21,
        -2.5e-9,
        1.0 / 3.0,
        10.000000000000002,
        12.0,
    ] {
        let text = number_text(n);
        assert_eq!(result(&text), Ok(text.clone()));
        assert_eq!(text.parse::<f64>().map(f64::to_bits), Ok(n.to_bits()));
    }
    let odd = "a \"b\" \\ \n\t\u{1} ş ${x}";
    assert_eq!(result(&quoted(odd)).as_deref(), Ok(odd));
}

#[test]
fn functions_of_shared_files_are_called_like_own_ones() {
    use crate::test_host::Notes;
    use crate::{Limits, Machine, Program, State, Value};
    let shared = [
        (
            "turn.txt",
            "fn half(a) { a / 2 }\nfn other(a) { not_here(a) }",
        ),
        (
            "wide.txt",
            "fn wide(a) {\n  if a < 0 { fail(\"too small\"); }\n  half(a) + [1][a]\n}",
        ),
    ];
    let run = |text: &str| {
        let program = Program::compile_with(text, &shared, &[]).map_err(|e| e.to_string())?;
        assert_eq!(program.lines().into_iter().collect::<Vec<_>>(), [1]);
        let mut machine = Machine::new(std::sync::Arc::new(program), Limits::default());
        match machine.run(&mut Notes::default(), u64::MAX) {
            State::Done(v) => Ok(v),
            State::Failed(e) => Err(e.to_string()),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(run("wide(0) + half(3)"), Ok(Value::Number(2.5)));
    // The file is named, but for the words of the script itself.
    assert_eq!(run("wide(-1)"), Err("line 2: too small".into()));
    let e = run("wide(5)").unwrap_err();
    assert!(e.starts_with("line 3: in wide.txt: "), "{e}");
    // What is not called may need what this host does not have.
    let e = run("other(1)").unwrap_err();
    assert!(e.contains("in turn.txt: ") && e.contains("not_here"), "{e}");
    assert!(run("fn half(a) { a }").unwrap_err().contains("half"));
    let loose = Program::compile_with("1", &[("x.txt", "let a = 1;")], &[]);
    assert!(loose.unwrap_err().message.contains("functions only"));
}
