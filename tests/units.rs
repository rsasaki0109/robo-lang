use robo_lang::{Simulation, parse, simulate};

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}

#[test]
fn physical_literals_are_normalized_for_display() {
    let result = run(
        "print(100cm); print(250ms); print(90deg); print(50cm/s); print(2m); print(2s); print(2m/s);",
    );
    assert_eq!(
        result.output,
        ["1m", "0.25s", "90deg", "0.5m/s", "2m", "2s", "2m/s"]
    );
}

#[test]
fn same_dimension_values_can_be_added_subtracted_and_compared() {
    let result = run(
        "print(25cm + 75cm); print(1s - 500ms); print(180deg - 90deg); print(1m/s + 50cm/s); print(100cm == 1m); print(1000ms <= 1s); print(50cm/s == 0.5m/s); print(90deg != 0deg);",
    );
    assert_eq!(
        result.output,
        [
            "1m", "0.5s", "90deg", "1.5m/s", "true", "true", "true", "true"
        ]
    );
}

#[test]
fn scalar_multiplication_division_and_unary_signs_preserve_dimensions() {
    let result =
        run("print(2 * 50cm); print(50cm * 2); print(1s / 2); print(-90deg); print(+50cm/s);");
    assert_eq!(result.output, ["1m", "1m", "0.5s", "-90deg", "0.5m/s"]);
}

#[test]
fn distance_time_and_speed_algebra_produces_correct_types() {
    let result = run(
        "print(2m / 4s); print(2m / 0.5m/s); print(0.5m/s * 4s); print(4s * 0.5m/s); print(2m / 50cm); print(1s / 250ms); print(180deg / 90deg); print(2m/s / 50cm/s);",
    );
    assert_eq!(
        result.output,
        ["0.5m/s", "4s", "2m", "2m", "4", "4", "2", "4"]
    );
}

#[test]
fn unit_checked_commands_change_state_in_base_units() {
    let result = run("speed(50cm/s); move(100cm); turn(90deg); move(50cm); wait(500ms);");
    assert!((result.robot.x - 1.0).abs() < 1e-9);
    assert!((result.robot.y - 0.5).abs() < 1e-9);
    assert_eq!(result.robot.heading, 90.0);
    assert_eq!(result.robot.speed, 0.5);
    assert_eq!(result.robot.elapsed, 3.5);
}

#[test]
fn typed_functions_accept_and_return_physical_quantities() {
    let result = run(
        "fn duration_for(d: distance, v: speed) -> duration { return d / v; } fn rotate(a: angle) -> angle { return a * 2; } let duration = duration_for(100cm, 50cm/s); wait(duration); turn(rotate(45deg)); print(duration);",
    );
    assert_eq!(result.robot.elapsed, 2.0);
    assert_eq!(result.robot.heading, 90.0);
    assert_eq!(result.output.last().unwrap(), "2s");
}

#[test]
fn quantity_types_survive_function_calls_and_assignment() {
    let result = run(
        "fn double(d: distance) -> distance { return 2 * d; } let d = 50cm; d = double(d); d = d + 50cm; move(d); print(d);",
    );
    assert_eq!(result.robot.x, 1.5);
    assert_eq!(result.output.last().unwrap(), "1.5m");
}

#[test]
fn mismatched_command_units_are_rejected_before_execution() {
    for source in [
        "move(1s);",
        "turn(1m);",
        "wait(90deg);",
        "speed(1m);",
        "speed(1s);",
        "move(1m/s);",
        "wait(1m/s);",
    ] {
        assert!(
            parse(source).unwrap_err().message.contains("expected"),
            "accepted {source}"
        );
    }
}

#[test]
fn mismatched_arithmetic_and_comparisons_are_rejected() {
    for source in [
        "print(1m + 1s);",
        "print(1m - 1);",
        "print(1 + 1m);",
        "print(1m == 1s);",
        "print(1m < 1s);",
        "print(90deg == 90);",
        "print(true * 1m);",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn unsupported_derived_dimensions_fail_in_the_checker() {
    for source in [
        "print(1m * 1m);",
        "print(1s * 1s);",
        "print(1m/s / 1s);",
        "print(1 / 1s);",
        "print(90deg / 1s);",
    ] {
        assert!(
            parse(source)
                .unwrap_err()
                .message
                .contains("dimensional arithmetic"),
            "accepted {source}"
        );
    }
}

#[test]
fn function_parameters_returns_and_variables_keep_strict_types() {
    for source in [
        "fn f(d: distance) {} f(1s);",
        "fn f(d: distance) {} f(1);",
        "fn f(d: number) {} f(1m);",
        "fn f() -> distance { return 1s; }",
        "fn f() -> number { return 1m; }",
        "let d = 1m; d = 1s;",
        "let d = 1m; d = 1;",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn quantities_are_not_implicitly_conditions_or_repeat_counts() {
    assert!(parse("if 1m {}").is_err());
    assert!(parse("repeat 1s {}").is_err());
    assert!(parse("print(!1m);").is_err());
    assert_eq!(
        run("repeat (1s / 500ms) { print(true); }").output,
        ["true", "true"]
    );
}

#[test]
fn unexecuted_branches_and_unused_functions_are_unit_checked() {
    assert!(parse("if false { move(1s); }").is_err());
    assert!(parse("fn unused() { wait(1m); }").is_err());
}

#[test]
fn unknown_units_and_separated_suffixes_are_rejected() {
    for source in [
        "print(1kg);",
        "print(1mm);",
        "print(1cm_s);",
        "print(1s2);",
        "print(1e999m);",
        "move(1 m);",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
    assert_eq!(
        parse("move(1kg);").unwrap_err().message,
        "unknown unit 'kg'"
    );
}

#[test]
fn scientific_notation_and_units_work_together() {
    assert_eq!(
        run("print(1e2cm); print(1E+3ms); print(5e1cm/s); print(9e1deg);").output,
        ["1m", "1s", "0.5m/s", "90deg"]
    );
}

#[test]
fn speed_suffix_does_not_consume_division_by_a_longer_identifier() {
    let result = run(
        "let seconds = 2s; let s2 = 2; let speed_factor = 2; print(1m/seconds); print(1m/s2); print(1m/speed_factor); let s = 2; print(1m / s); print(1m/s);",
    );
    assert_eq!(result.output, ["0.5m/s", "0.5m", "0.5m", "0.5m", "1m/s"]);
}

#[test]
fn zero_division_and_quantity_overflow_remain_runtime_errors() {
    for source in [
        "print(1m / 0s);",
        "print(1m / 0m);",
        "print(1e308m * 2);",
        "print(1e308m / 1e-308s);",
    ] {
        assert!(
            simulate(&parse(source).unwrap(), 100).is_err(),
            "accepted {source}"
        );
    }
}

#[test]
fn physical_domain_checks_apply_to_normalized_values() {
    for source in ["speed(0cm/s);", "speed(-50cm/s);", "wait(-500ms);"] {
        assert!(
            simulate(&parse(source).unwrap(), 100).is_err(),
            "accepted {source}"
        );
    }
    let result = run("move(-50cm); turn(-90deg);");
    assert_eq!(result.robot.x, -0.5);
    assert_eq!(result.robot.heading, 270.0);
}

#[test]
fn legacy_unitless_programs_remain_supported_without_implicit_casts() {
    let result = run("speed(0.5); move(1); turn(90); wait(1);");
    assert_eq!(result.robot.x, 1.0);
    assert_eq!(result.robot.elapsed, 3.0);
    assert!(parse("print(1m + 1);").is_err());
}

#[test]
fn dimension_errors_report_the_argument_source_location() {
    let error = parse("// header\nmove(1s);").unwrap_err();
    assert_eq!(error.location.line, 2);
    assert_eq!(error.location.column, 6);
    assert_eq!(error.message, "expected number or distance, got duration");
}

#[test]
fn documented_unit_sample_returns_to_origin_with_expected_time() {
    let result = run(include_str!("../examples/units.robo"));
    assert!(result.robot.x.abs() < 1e-9);
    assert!(result.robot.y.abs() < 1e-9);
    assert_eq!(result.robot.heading, 0.0);
    assert_eq!(result.robot.elapsed, 8.5);
    assert!(result.output.iter().any(|line| line == "2s"));
    assert_eq!(
        result.output.last().unwrap(),
        "Unit-checked route complete!"
    );
}
