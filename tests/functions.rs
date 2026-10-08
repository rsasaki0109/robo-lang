use robo_lang::{Simulation, parse, simulate};

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}

#[test]
fn typed_procedures_can_reuse_robot_behaviors() {
    let result = run(include_str!("../examples/functions.robo"));
    assert!(result.robot.x.abs() < 1e-9);
    assert!(result.robot.y.abs() < 1e-9);
    assert!(result.robot.heading.abs() < 1e-9);
    assert!((result.robot.elapsed - 12.0).abs() < 1e-9);
    assert_eq!(
        result.output.last().unwrap(),
        "Reusable functions complete!"
    );
}

#[test]
fn numeric_and_boolean_results_work_in_expressions() {
    let result = run(
        "fn double(x: number) -> number { return x * 2; } fn positive(x: number) -> bool { return x > 0; } let distance = double(1) + double(2); if positive(distance) { move(distance); } print(positive(-1));",
    );
    assert_eq!(result.robot.x, 6.0);
    assert_eq!(result.output.last().unwrap(), "false");
}

#[test]
fn early_returns_leave_nested_loops_and_branches() {
    let result = run(
        "fn first(x: number) -> number { repeat 3 { if x > 0 { return x; } } return 0; } print(first(2)); fn stop() { repeat 3 { if true { return; } move(100); } move(100); } stop();",
    );
    assert_eq!(result.output, ["2"]);
    assert_eq!(result.robot.x, 0.0);
}

#[test]
fn all_branch_paths_can_return_values() {
    let result = run(
        "fn sign(x: number) -> number { if x > 0 { return 1; } else if x < 0 { return -1; } else { return 0; } } print(sign(3)); print(sign(-3)); print(sign(0));",
    );
    assert_eq!(result.output, ["1", "-1", "0"]);
}

#[test]
fn calls_can_precede_definitions() {
    let result = run("print(add(2, 3)); fn add(a: number, b: number) -> number { return a + b; }");
    assert_eq!(result.output, ["5"]);
}

#[test]
fn terminating_recursion_can_compute_values() {
    let result = run(
        "fn factorial(n: number) -> number { if n <= 1 { return 1; } return n * factorial(n - 1); } print(factorial(6));",
    );
    assert_eq!(result.output, ["720"]);
}

#[test]
fn mutually_recursive_functions_can_call_forward_definitions() {
    let result = run(
        "fn even(n: number) -> bool { if n == 0 { return true; } return odd(n - 1); } fn odd(n: number) -> bool { if n == 0 { return false; } return even(n - 1); } print(even(8)); print(odd(8));",
    );
    assert_eq!(result.output, ["true", "false"]);
}

#[test]
fn parameters_are_passed_by_value_and_caller_scopes_are_restored() {
    let result = run(
        "let x = 10; fn change(x: number) -> number { x = x + 1; return x; } repeat 2 { let x = 20; print(change(x)); print(x); } print(x);",
    );
    assert_eq!(result.output, ["21", "20", "21", "20", "10"]);
}

#[test]
fn functions_do_not_implicitly_capture_program_or_caller_variables() {
    for source in [
        "let global = 1; fn f() { print(global); }",
        "fn inner() { print(x); } fn outer(x: number) { inner(); }",
    ] {
        assert!(
            parse(source)
                .unwrap_err()
                .message
                .contains("undefined variable")
        );
    }
}

#[test]
fn function_arguments_evaluate_once_in_left_to_right_order() {
    let result = run(
        "fn effect(x: number) -> number { print(x); return x; } fn consume(a: number, b: number) { print(a + b); } consume(effect(1), effect(2));",
    );
    assert_eq!(result.output, ["1", "2", "3"]);
}

#[test]
fn short_circuiting_skips_effectful_function_calls() {
    let result = run(
        "fn effect() -> bool { move(10); return true; } print(false && effect()); print(true || effect());",
    );
    assert_eq!(result.output, ["false", "true"]);
    assert_eq!(result.robot.x, 0.0);
}

#[test]
fn signatures_and_calls_are_checked_including_unused_functions() {
    for source in [
        "fn f(x: number) {} f();",
        "fn f() {} f(1);",
        "fn f(x: number) {} f(true);",
        "fn f(x: bool) {} f(1);",
        "fn f() {} print(f());",
        "fn f() { missing(); }",
        "fn f() {} fn f() {}",
        "fn f(x: number, x: bool) {}",
        "fn move() {}",
        "fn f(x: number) { let x = 1; }",
        "print(unknown(1));",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn return_contracts_are_checked_before_execution() {
    for source in [
        "return;",
        "fn f() { return 1; }",
        "fn f() -> number { return; }",
        "fn f() -> bool { return 1; }",
        "fn f() -> number {}",
        "fn f() -> number { if true { return 1; } }",
        "fn f() -> number { repeat 1 { return 1; } }",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn malformed_definitions_and_nested_definitions_fail() {
    for source in [
        "fn f(x) {}",
        "fn f(x: text) {}",
        "fn f() -> void {}",
        "fn f(x: number,) {}",
        "fn f() {} f(1,);",
        "if true { fn f() {} }",
        "fn f() { fn g() {} }",
        "let fn = 1;",
        "let return = 1;",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn nonterminating_recursion_fails_without_overflowing_the_stack() {
    let program = parse("fn forever() { forever(); } forever();").unwrap();
    let error = simulate(&program, 100_000).unwrap_err();
    assert!(
        error.message.contains("function call depth exceeds 64"),
        "{error}"
    );
}

#[test]
fn deeply_nested_recursive_execution_fails_without_overflowing_the_stack() {
    let body = format!("{}again();{}", "if true {".repeat(60), "}".repeat(60));
    let program = parse(&format!("fn again() {{ {body} }} again();")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("execution nesting")
    );
    let expr = format!("{}again(){}", "1 + (".repeat(60), ")".repeat(60));
    let program = parse(&format!(
        "fn again() -> number {{ return {expr}; }} print(again());"
    ))
    .unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("execution nesting")
    );
}

#[test]
fn calls_use_the_shared_execution_budget_including_empty_functions() {
    let program = parse("fn empty() {} repeat 100 { empty(); }").unwrap();
    assert!(
        simulate(&program, 10)
            .unwrap_err()
            .message
            .contains("step limit")
    );
    assert_eq!(
        simulate(&parse("fn empty() {} empty();").unwrap(), 2)
            .unwrap()
            .steps,
        2
    );
}

#[test]
fn check_mode_can_validate_recursion_without_executing_it() {
    assert!(parse("fn forever() { forever(); } forever();").is_ok());
}

#[test]
fn function_runtime_errors_preserve_body_source_location() {
    let program =
        parse("fn divide(x: number) -> number {\n    return 1 / x;\n}\nprint(divide(0));").unwrap();
    let error = simulate(&program, 100).unwrap_err();
    assert_eq!(error.location.line, 2);
    assert_eq!(error.location.column, 14);
    assert_eq!(error.message, "division by zero");
}

#[test]
fn call_depth_boundary_allows_64_active_calls() {
    let definition =
        "fn count(n: number) -> number { if n == 0 { return 0; } return 1 + count(n - 1); }";
    assert_eq!(
        run(&format!("{definition} print(count(63));")).output,
        ["63"]
    );
    let program = parse(&format!("{definition} print(count(64));")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth")
    );
}

#[test]
fn parameter_and_argument_limits_accept_64_and_reject_65() {
    let parameters = (0..64)
        .map(|n| format!("p{n}: number"))
        .collect::<Vec<_>>()
        .join(", ");
    let arguments = (0..64)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    assert_eq!(
        run(&format!(
            "fn f({parameters}) {{ print(p63); }} f({arguments});"
        ))
        .output,
        ["63"]
    );
    assert!(
        parse(&format!("fn f({parameters}, extra: number) {{}}"))
            .unwrap_err()
            .message
            .contains("64 parameters")
    );
    assert!(
        parse(&format!("f({arguments}, 65);"))
            .unwrap_err()
            .message
            .contains("64 arguments")
    );
}
