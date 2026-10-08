use robo_lang::{Simulation, parse, simulate};

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn square_returns_to_origin_with_expected_duration() {
    let result = run(include_str!("../examples/square.robo"));
    close(result.robot.x, 0.0);
    close(result.robot.y, 0.0);
    close(result.robot.heading, 0.0);
    close(result.robot.elapsed, 9.0);
    assert_eq!(result.output.last().unwrap(), "Square complete!");
}

#[test]
fn backwards_motion_and_clockwise_turns() {
    let result = run("turn(-90); move(2); move(-1); turn(720);");
    close(result.robot.x, 0.0);
    close(result.robot.y, -1.0);
    close(result.robot.heading, 270.0);
    close(result.robot.elapsed, 3.0);
}

#[test]
fn arithmetic_precedence_associativity_and_unary_operators() {
    let result = run(
        "print(2 + 3 * 4); print((2 + 3) * 4); print(8 / 2 / 2); print(-2 * 3 + +4); print(8 - 3 - 2);",
    );
    assert_eq!(result.output, ["14", "20", "2", "-2", "3"]);
}

#[test]
fn loop_locals_reset_and_outer_assignments_persist() {
    let result = run("let x = 0; repeat 3 { let local = 2; x = x + local; } print(x);");
    assert_eq!(result.output, ["6"]);
}

#[test]
fn shadow_initializer_reads_outer_variable_and_does_not_modify_it() {
    let result = run("let x = 2; repeat 2 { let x = x + 1; x = x + 1; print(x); } print(x);");
    assert_eq!(result.output, ["4", "4", "2"]);
}

#[test]
fn loop_count_is_evaluated_once() {
    let result = run("let count = 3; repeat count { count = 0; print(1); }");
    assert_eq!(result.output, ["1", "1", "1"]);
}

#[test]
fn nested_loops_and_wait_use_simulated_time() {
    let result = run("repeat 2 { repeat 3 { wait(0.5); } }");
    close(result.robot.elapsed, 3.0);
}

#[test]
fn zero_iteration_loop_does_not_execute_body() {
    let result = run("repeat 0 { speed(0); } print(1);");
    assert_eq!(result.output, ["1"]);
}

#[test]
fn check_validates_bindings_even_in_unexecuted_bodies() {
    let error = parse("repeat 0 { move(missing); }").unwrap_err();
    assert!(error.message.contains("undefined variable 'missing'"));
}

#[test]
fn local_variables_do_not_escape_loops() {
    let error = parse("repeat 1 { let local = 2; } print(local);").unwrap_err();
    assert!(error.message.contains("undefined variable 'local'"));
}

#[test]
fn redeclarations_and_assignment_without_declaration_are_rejected() {
    for source in [
        "let x = 1; let x = 2;",
        "x = 1;",
        "let x = x;",
        "let repeat = 1;",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn invalid_loop_counts_are_runtime_errors() {
    for source in ["repeat -1 {}", "repeat 1.5 {}", "repeat 1000001 {}"] {
        let error = simulate(&parse(source).unwrap(), 100).unwrap_err();
        assert!(error.message.contains("repeat count"), "{error}");
    }
}

#[test]
fn empty_loop_iterations_consume_the_step_budget() {
    let program = parse("repeat 3 {}").unwrap();
    assert_eq!(simulate(&program, 4).unwrap().steps, 4);
    assert!(
        simulate(&program, 3)
            .unwrap_err()
            .message
            .contains("step limit")
    );
}

#[test]
fn nested_empty_loops_cannot_bypass_the_step_budget() {
    let program = parse("repeat 1000000 { repeat 1000000 {} }").unwrap();
    assert!(
        simulate(&program, 100)
            .unwrap_err()
            .message
            .contains("step limit")
    );
}

#[test]
fn invalid_motion_parameters_are_rejected() {
    for source in ["speed(0);", "speed(-1);", "wait(-0.1);"] {
        assert!(
            simulate(&parse(source).unwrap(), 100).is_err(),
            "accepted {source}"
        );
    }
}

#[test]
fn division_by_zero_and_numeric_overflow_are_rejected() {
    for source in [
        "move(1 / 0);",
        "print(1e308 * 1e308);",
        "speed(1e-300); move(1e300);",
        "move(1e308); move(1e308);",
    ] {
        assert!(
            simulate(&parse(source).unwrap(), 100).is_err(),
            "accepted {source}"
        );
    }
    assert!(parse("move(1e999);").is_err());
}

#[test]
fn huge_finite_turns_are_normalized_without_overflow() {
    let result = run("turn(1e308); turn(1e308);");
    assert!(result.robot.heading.is_finite());
    assert!((0.0..360.0).contains(&result.robot.heading));
}

#[test]
fn strings_support_unicode_and_documented_escapes() {
    let result = run("// comment\nprint(\"ロボット\\n\\t\\\"OK\\\"\\\\\");");
    assert_eq!(result.output, ["ロボット\n\t\"OK\"\\"]);
}

#[test]
fn invalid_syntax_and_lexical_input_are_rejected() {
    for source in [
        "move(1)",
        "repeat 2 { move(1);",
        "move(1, 2);",
        "fly(1);",
        "move(\"text\");",
        "print(\"unterminated);",
        "print(\"bad\\q\");",
        "let x = 1e+;",
        "}",
        "move(@);",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn errors_report_source_line_and_column() {
    let error = parse("// heading\nmove(unknown);").unwrap_err();
    assert_eq!(error.location.line, 2);
    assert_eq!(error.location.column, 6);
    assert_eq!(error.to_string(), "2:6: undefined variable 'unknown'");
}

#[test]
fn deeply_nested_or_long_expressions_fail_cleanly() {
    let grouped = format!("print({}1{});", "(".repeat(200), ")".repeat(200));
    let unary = format!("print({}1);", "-".repeat(200));
    let chain = format!("print({}1);", "1+".repeat(200));
    let blocks = format!("{}{}", "repeat 1 {".repeat(100), "}".repeat(100));
    for source in [grouped, unary, chain, blocks] {
        assert!(parse(&source).unwrap_err().message.contains("nesting"));
    }
}

#[test]
fn documented_spiral_and_patrol_examples_run() {
    let spiral = run(include_str!("../examples/spiral.robo"));
    close(spiral.robot.x, 1.5);
    close(spiral.robot.y, 2.0);
    close(spiral.robot.elapsed, 10.5);
    let patrol = run(include_str!("../examples/patrol.robo"));
    close(patrol.robot.x, 0.0);
    close(patrol.robot.elapsed, 13.5);
}

#[test]
fn comparisons_and_boolean_values_print_correctly() {
    let result = run(
        "print(1 < 2); print(2 <= 2); print(3 > 2); print(2 >= 3); print(2 == 2); print(1 != 1); print(true == !false); print(false != true);",
    );
    assert_eq!(
        result.output,
        [
            "true", "true", "true", "false", "true", "false", "true", "true"
        ]
    );
}

#[test]
fn boolean_operator_precedence_and_short_circuiting() {
    let result = run(
        "print(true || false && false); print(1 + 2 * 3 >= 7 && !false); print(false && 1 / 0 > 0); print(true || 1 / 0 > 0);",
    );
    assert_eq!(result.output, ["true", "true", "false", "true"]);
}

#[test]
fn selected_branches_drive_robot_and_skip_runtime_errors() {
    let result = run(
        "if 2 > 1 { move(2); } else { move(1 / 0); } if false { speed(0); } else { turn(90); move(1); }",
    );
    close(result.robot.x, 2.0);
    close(result.robot.y, 1.0);
    close(result.robot.elapsed, 3.0);
}

#[test]
fn else_if_selects_exactly_one_branch() {
    let result = run(
        "let x = 2; if x == 1 { print(1); } else if x == 2 { print(2); } else { print(3); } if false { print(4); }",
    );
    assert_eq!(result.output, ["2"]);
}

#[test]
fn branch_locals_shadow_without_leaking_and_outer_assignment_persists() {
    let result = run(
        "let x = 1; let chosen = false; if true { let x = 3; print(x); chosen = true; } else { let x = 4; print(x); } print(x); print(chosen);",
    );
    assert_eq!(result.output, ["3", "1", "true"]);
    assert!(parse("if true { let hidden = 1; } print(hidden);").is_err());
    assert!(parse("if true { let hidden = 1; } else { print(hidden); }").is_err());
}

#[test]
fn boolean_variables_can_be_assigned_and_used_as_conditions() {
    let result = run(
        "let enabled = false; enabled = !enabled; repeat 2 { if enabled { print(true); } enabled = !enabled; }",
    );
    assert_eq!(result.output, ["true"]);
}

#[test]
fn check_rejects_type_errors_even_in_unselected_branches() {
    for source in [
        "if 1 {}",
        "move(true);",
        "speed(false);",
        "repeat true {}",
        "print(-true);",
        "print(+true);",
        "print(!1);",
        "print(true + 1);",
        "print(true < false);",
        "print(1 == true);",
        "print(1 && true);",
        "let x = 1; x = false;",
        "let b = true; b = 1;",
        "if false { move(true); }",
    ] {
        assert!(
            parse(source).unwrap_err().message.contains("expected"),
            "accepted {source}"
        );
    }
}

#[test]
fn short_circuiting_does_not_skip_binding_or_type_validation() {
    assert!(
        parse("print(false && missing);")
            .unwrap_err()
            .message
            .contains("undefined variable")
    );
    assert!(
        parse("print(true || 1);")
            .unwrap_err()
            .message
            .contains("expected boolean")
    );
    assert!(parse("if true {} else { move(missing); }").is_err());
}

#[test]
fn malformed_conditionals_and_single_logical_symbols_are_rejected() {
    for source in [
        "else {}",
        "if true move(1);",
        "if true {} else",
        "if true {} else move(1);",
        "if true {",
        "print(true & false);",
        "print(true | false);",
        "let true = 1;",
        "let if = 1;",
        "let else = 1;",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn conditionals_consume_the_statement_budget() {
    let program = parse("if false {} else if true {}").unwrap();
    assert_eq!(simulate(&program, 2).unwrap().steps, 2);
    assert!(
        simulate(&program, 1)
            .unwrap_err()
            .message
            .contains("step limit")
    );
}

#[test]
fn excessive_else_if_nesting_fails_cleanly() {
    let source = format!("{}if true {{}}", "if false {} else ".repeat(100));
    assert!(parse(&source).unwrap_err().message.contains("nesting"));
}

#[test]
fn chained_ordering_comparisons_require_explicit_boolean_composition() {
    assert!(parse("print(1 < 2 < 3);").is_err());
    assert_eq!(run("print(1 < 2 && 2 < 3);").output, ["true"]);
}

#[test]
fn adaptive_example_changes_speed_based_on_distance() {
    let result = run(include_str!("../examples/adaptive.robo"));
    close(result.robot.x, 5.0);
    close(result.robot.elapsed, 6.5);
    assert_eq!(result.output.last().unwrap(), "Adaptive route complete!");
}
