use robo_lang::{ModuleSource, Simulation, parse, parse_with_loader, simulate};

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}

fn rejects(source: &str, message: &str) {
    let error = parse(source).unwrap_err();
    assert!(error.message.contains(message), "{source}\n{error}");
}

#[test]
fn conditional_values_preserve_units_and_choose_either_branch() {
    let result = run("let ready = true; let step = if ready { 50cm } else { 0m };
        move(step); print(step); print(if false { 1s } else { 500ms });");
    assert_eq!(result.robot.x, 0.5);
    assert_eq!(result.robot.elapsed, 0.5);
    assert_eq!(result.output.last().unwrap(), "0.5s");
}

#[test]
fn else_if_chains_choose_values_and_bind_before_outer_operators() {
    assert_eq!(
        run("print(if true { 1 } else if true { 2 } else { 3 } + 4);
        print(if false { 1 } else if true { 2 } else { 3 } + 4);
        print(if false { 1 } else if false { 2 } else { 3 } + 4);
        print(if false { 1 } else if false { 2 } else if true { 3 } else { 4 });")
        .output,
        ["5", "6", "7", "3"]
    );
}

#[test]
fn conditional_values_compose_with_operators_and_postfix_access() {
    assert_eq!(
        run("struct Box<T> { value: T }
        print(2 * if true { 3 + 4 } else { 0 } + 1);
        print(-if false { 1 } else { 2 });
        print(if true { [7] } else { [] }[0]);
        print(if false { Box(value: 7) } else { Box(value: 8) }.value);
        print(if true { \"🤖日\" } else { \"x\" }[0]);")
        .output,
        ["15", "-2", "7", "8", "🤖"]
    );
}

#[test]
fn conditional_values_work_in_returns_arguments_fields_and_assignment_places() {
    assert_eq!(
        run("fn choose<T>(condition: bool, a: T, b: T) -> T {
            return if condition { a } else { b };
        }
        struct Box<T> { value: T }
        print(choose(false, \"first\", \"second\"));
        print(Box(value: if true { 1m } else { 0m }));
        let values = [0, if true { 2 } else { 3 }];
        values[if false { 1 } else { 0 }] = if true { 4 } else { 5 };
        print(values);")
        .output,
        ["second", "Box<distance>(value: 1m)", "[4, 2]"]
    );
}

#[test]
fn expected_types_and_other_branches_resolve_empty_values() {
    assert_eq!(
        run("enum Option<T> { Some(T), None }
        let values: [number] = if true { [] } else { [] };
        let none: Option<distance> = if false { Option::None } else { Option::None };
        print(values); print(none);
        print(if true { [] } else { [1] });
        print(if false { [true] } else { [] });
        print(if true { Option::None } else { Option::Some(50cm) });
        print(if false { [] } else if true { [] } else { [1] });")
        .output,
        [
            "[]",
            "Option<distance>::None",
            "[]",
            "[]",
            "Option<distance>::None",
            "[]"
        ]
    );
}

#[test]
fn later_function_arguments_supply_context_and_conditions_receive_boolean_context() {
    assert_eq!(
        run("enum Option<T> { Some(T), None }
        fn identity<T>(value: T) -> T { return value; }
        fn fallback<T>(value: Option<T>, default: T) -> T {
            return match value { Option::Some(item) => item, Option::None => default };
        }
        print(fallback(if identity(true) { Option::None } else { Option::None }, 7));")
        .output,
        ["7"]
    );
}

#[test]
fn nested_if_and_match_expressions_share_context() {
    assert_eq!(
        run("enum E { A, B } enum Option<T> { Some(T), None }
        let value: Option<distance> = match E::A {
            E::A => if true { Option::None } else { Option::None },
            E::B => Option::Some(1m)
        };
        print(value);
        print(if true { match E::A { E::A => [], E::B => [] } } else { [1] });")
        .output,
        ["Option<distance>::None", "[]"]
    );
}

#[test]
fn returned_arrays_and_structs_keep_value_semantics() {
    assert_eq!(
        run("struct Box { values: [number] }
        let a = Box(values: [1]); let b = Box(values: [2]);
        let selected = if true { a } else { b };
        push(selected.values, 3); print(a); print(b); print(selected);")
        .output,
        [
            "Box(values: [1])",
            "Box(values: [2])",
            "Box(values: [1, 3])"
        ]
    );
}

#[test]
fn condition_runs_once_before_the_selected_branch() {
    assert_eq!(
        run(
            "fn condition() -> bool { print(\"condition\"); return false; }
        fn branch(label: string) -> number { print(label); return 1; }
        print(if condition() { branch(\"then\") } else { branch(\"else\") });"
        )
        .output,
        ["condition", "else", "1"]
    );
}

#[test]
fn unselected_branches_do_not_mutate_values_or_raise_runtime_errors() {
    assert_eq!(
        run("let a = [1]; let b = [2];
        print(if true { pop(a) } else { pop(b) }); print(a); print(b);
        print(if false { 1 / 0 } else { 3 });
        print(if true { 4 } else { [1][9] });")
        .output,
        ["1", "[]", "[2]", "3", "4"]
    );
}

#[test]
fn conditional_results_drive_loops_and_statement_conditions() {
    assert_eq!(
        run("repeat if true { 2 } else { 0 } { print(\"repeat\"); }
        if if true { true } else { false } { print(\"if\"); }
        let running = true;
        while if running { true } else { false } { running = false; }
        for value in if false { [] } else { [1, 2] } { print(value); }")
        .output,
        ["repeat", "repeat", "if", "1", "2"]
    );
}

#[test]
fn both_branches_and_unused_functions_are_checked() {
    rejects(
        "print(if true { 1m } else { 1s });",
        "expected distance, got duration",
    );
    rejects(
        "print(if true { 1 } else { missing });",
        "undefined variable 'missing'",
    );
    rejects(
        "fn unused<T>(a: T) -> T { return if true { a } else { a + a }; }",
        "expected number or quantity",
    );
    rejects(
        "fn noop() {} print(if true { 1 } else { noop() });",
        "does not return a value",
    );
}

#[test]
fn conditions_and_nominal_result_types_are_strict() {
    rejects(
        "print(if 1 { 2 } else { 3 });",
        "expected boolean, got number",
    );
    rejects(
        "let value: string = if true { 1 } else { 2 };",
        "expected string, got number",
    );
    rejects(
        "struct A { value: number } struct B { value: number }
        print(if true { A(value: 1) } else { B(value: 1) });",
        "expected A, got B",
    );
    rejects(
        "print(if true { [1] } else { [false] });",
        "expected number, got boolean",
    );
}

#[test]
fn fully_ambiguous_results_require_a_receiving_type() {
    rejects(
        "print(if true { [] } else { [] });",
        "cannot infer empty array type",
    );
    rejects(
        "enum Option<T> { Some(T), None }
        print(if true { Option::None } else { Option::None });",
        "cannot infer type argument",
    );
}

#[test]
fn expression_branches_require_one_value_and_a_final_else() {
    for source in [
        "let value = if true { 1 };",
        "let value = if true { 1 } else if false { 2 };",
        "let value = if true {} else { 1 };",
        "let value = if true { 1; } else { 2 };",
        "let value = if true { let a = 1; a } else { 2 };",
        "let value = if true { return 1; } else { 2 };",
        "let value = if true { 1 } else 2;",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
    assert!(parse("if true { print(1); } else if false { print(2); }").is_ok());
}

#[test]
fn step_budgets_charge_conditionals_once_and_only_evaluate_selected_values() {
    let program = parse("print(if true { 1 } else { 1 / 0 });").unwrap();
    assert_eq!(simulate(&program, 2).unwrap().steps, 2);
    assert!(
        simulate(&program, 1)
            .unwrap_err()
            .message
            .contains("step limit")
    );
    let chain = parse("print(if false { 1 } else if false { 2 } else { 3 });").unwrap();
    assert_eq!(simulate(&chain, 3).unwrap().steps, 3);
}

#[test]
fn expression_height_limits_cover_nested_branches_and_else_if_chains() {
    for count in [126, 127] {
        let expression = format!(
            "{}0{}",
            "if true { ".repeat(count),
            " } else { 0 }".repeat(count)
        );
        assert_eq!(run(&format!("print({expression});")).output, ["0"]);
    }
    let too_deep = format!(
        "{}0{}",
        "if true { ".repeat(128),
        " } else { 0 }".repeat(128)
    );
    rejects(
        &format!("print({too_deep});"),
        "expression nesting exceeds 128",
    );
    let chain = format!("{}0 }}", "if false { 0 } else ".repeat(128) + "{");
    rejects(
        &format!("print({chain});"),
        "expression nesting exceeds 128",
    );
}

#[test]
fn recursive_conditional_functions_fail_cleanly_at_call_depth_limit() {
    let definition =
        "fn countdown(n: number) -> number { return if n == 0 { 0 } else { countdown(n - 1) }; }";
    assert_eq!(
        run(&format!("{definition} print(countdown(63));")).output,
        ["0"]
    );
    assert!(
        simulate(
            &parse(&format!("{definition} print(countdown(64));")).unwrap(),
            100_000
        )
        .unwrap_err()
        .message
        .contains("call depth")
    );
}

#[test]
fn mixed_blocks_calls_and_conditionals_stop_at_the_execution_depth_limit() {
    let body = format!(
        "{}return if true {{ again(value) }} else {{ value }};{}",
        "if true {".repeat(60),
        "}".repeat(60)
    );
    let program = parse(&format!(
        "fn again<T>(value: T) -> T {{ {body} return value; }} print(again(1));"
    ))
    .unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("execution nesting exceeds 256")
    );
}

#[test]
fn skipped_logical_conditions_and_expression_values_have_no_effects() {
    assert_eq!(
        run(
            "fn condition() -> bool { print(\"unexpected\"); return true; }
        print(if false && condition() { true } else { false });
        print(true || if condition() { false } else { true });"
        )
        .output,
        ["false", "true"]
    );
}

#[test]
fn module_resolution_visits_condition_and_both_branch_values() {
    let program = parse_with_loader(
        ModuleSource {
            name: "main.robo".into(),
            text: "import \"choice.robo\" as c; print(c::choose(false, 1m, 50cm));".into(),
        },
        |_, _| {
            Ok(ModuleSource {
                name: "choice.robo".into(),
                text: "enum Option<T> { Some(T), None }
            fn identity<T>(a: T) -> T { return a; }
            fn choose<T>(condition: bool, a: T, b: T) -> Option<T> {
                return if identity(condition) { Option::Some(a) } else { Option::Some(b) };
            }"
                .into(),
            })
        },
    )
    .unwrap();
    assert_eq!(
        simulate(&program, 1000).unwrap().output,
        ["c::Option<distance>::Some(0.5m)"]
    );
}

#[test]
fn runtime_errors_keep_the_selected_branch_location_and_module_source() {
    let program = parse_with_loader(ModuleSource { name: "main.robo".into(), text:
        "import \"choice.robo\" as c; print(c::fail(false));".into() }, |_, _| {
        Ok(ModuleSource { name: "choice.robo".into(), text:
            "fn fail(condition: bool) -> number {\n    return if condition { 1 } else { 1 / 0 };\n}".into() })
    }).unwrap();
    let error = simulate(&program, 1000).unwrap_err();
    assert_eq!(error.source.as_deref(), Some("choice.robo"));
    assert_eq!(error.location.line, 2);
    assert!(error.message.contains("division by zero"));
}
