use robo_lang::{ModuleSource, Simulation, parse, parse_with_loader, simulate};

const OPTION: &str = "enum Option<T> { Some(T), None }";
const CHOICE: &str = "enum Choice { First, Second }";

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}
fn rejects(source: &str, message: &str) {
    let error = parse(source).unwrap_err();
    assert!(error.message.contains(message), "{source}\n{error}");
}

#[test]
fn match_returns_a_value_for_a_binding_and_preserves_robot_units() {
    let result = run(&format!(
        "{OPTION}
        let reading = Option::Some(50cm);
        let step = match reading {{ Option::Some(value) => value, Option::None => 0m, }};
        move(step); print(step);"
    ));
    assert_eq!(result.robot.x, 0.5);
    assert_eq!(result.robot.elapsed, 0.5);
    assert_eq!(result.output.last().unwrap(), "0.5m");
}

#[test]
fn functions_return_match_results_for_generic_payloads_and_fallbacks() {
    assert_eq!(
        run(&format!(
            "{OPTION}
        fn unwrap_or<T>(value: Option<T>, fallback: T) -> T {{
            return match value {{ Option::Some(item) => item, Option::None => fallback }};
        }}
        print(unwrap_or(Option::Some(42), 0)); print(unwrap_or(Option::None, \"ready\"));
        print(unwrap_or(Option::Some(50cm), 0m));"
        ))
        .output,
        ["42", "ready", "0.5m"]
    );
}

#[test]
fn match_works_in_arguments_fields_arrays_and_assignment_targets() {
    assert_eq!(
        run(&format!(
            "{CHOICE}
        struct Box<T> {{ value: T }} fn identity<T>(value: T) -> T {{ return value; }}
        let choice = Choice::First;
        print(identity(match choice {{ Choice::First => 7, Choice::Second => 0 }}));
        print(Box(value: match choice {{ Choice::First => \"a\", Choice::Second => \"b\" }}));
        let values = [0, match choice {{ Choice::First => 2, Choice::Second => 3 }}];
        values[match choice {{ Choice::First => 0, Choice::Second => 1 }}] = 4;
        print(values);"
        ))
        .output,
        ["7", "Box<string>(value: \"a\")", "[4, 2]"]
    );
}

#[test]
fn match_composes_with_arithmetic_unary_operators_and_postfix_access() {
    assert_eq!(run(&format!("{CHOICE}
        struct Box<T> {{ value: T }} let choice = Choice::First;
        print(2 * match choice {{ Choice::First => 3 + 4, Choice::Second => 0 }} + 1);
        print(-match choice {{ Choice::First => 2, Choice::Second => 0 }});
        print(match choice {{ Choice::First => [7], Choice::Second => [] }}[0]);
        print(match choice {{ Choice::First => Box(value: 8), Choice::Second => Box(value: 0) }}.value);
        print(match choice {{ Choice::First => \"🤖日\", Choice::Second => \"x\" }}[0]);")).output, ["15", "-2", "7", "8", "🤖"]);
}

#[test]
fn boolean_and_count_results_drive_existing_control_flow() {
    assert_eq!(run(&format!("{CHOICE} let choice = Choice::First;
        repeat match choice {{ Choice::First => 2, Choice::Second => 0 }} {{ print(\"repeat\"); }}
        if match choice {{ Choice::First => true, Choice::Second => false }} {{ print(\"if\"); }}
        while match choice {{ Choice::First => true, Choice::Second => false }} {{ choice = Choice::Second; }}
        for value in match choice {{ Choice::First => [], Choice::Second => [1, 2] }} {{ print(value); }}")).output, ["repeat", "repeat", "if", "1", "2"]);
}

#[test]
fn receiving_types_contextualize_all_empty_arrays_and_generic_variants() {
    assert_eq!(run(&format!("{CHOICE} {OPTION}
        let values: [number] = match Choice::First {{ Choice::First => [], Choice::Second => [] }};
        let optional: Option<distance> = match Choice::Second {{ Choice::First => Option::None, Choice::Second => Option::None }};
        print(values); print(optional);")).output, ["[]", "Option<distance>::None"]);
}

#[test]
fn later_arms_infer_the_types_of_earlier_ambiguous_results() {
    assert_eq!(run(&format!("{CHOICE} {OPTION}
        print(match Choice::First {{ Choice::First => [], Choice::Second => [1] }});
        print(match Choice::First {{ Choice::First => Option::None, Choice::Second => Option::Some(50cm) }});
        struct Box<T> {{ value: T }}
        print(match Choice::First {{ Choice::First => Box(value: []), Choice::Second => Box(value: [true]) }});")).output,
        ["[]", "Option<distance>::None", "Box<[boolean]>(value: [])"]);
}

#[test]
fn enclosing_generic_calls_can_supply_context_from_later_arguments() {
    assert_eq!(run(&format!("{CHOICE} {OPTION}
        fn unwrap_or<T>(value: Option<T>, fallback: T) -> T {{ return match value {{ Option::Some(item) => item, Option::None => fallback }}; }}
        print(unwrap_or(match Choice::First {{ Choice::First => Option::None, Choice::Second => Option::None }}, 7));")).output, ["7"]);
}

#[test]
fn pattern_variables_are_scoped_shadow_outer_names_and_support_discard() {
    assert_eq!(
        run("enum Pair { Values(number, number), Empty }
        let value = \"outside\";
        print(match Pair::Values(1, 2) { Pair::Values(_, value) => value, Pair::Empty => 0 });
        print(value);")
        .output,
        ["2", "outside"]
    );
    rejects(
        "enum E { Value(number) } let result = match E::Value(1) { E::Value(value) => value }; print(value);",
        "undefined variable 'value'",
    );
    rejects(
        "enum E { Value(number) } print(match E::Value(1) { E::Value(_) => _ });",
        "undefined variable '_'",
    );
}

#[test]
fn nested_matches_keep_their_own_subjects_and_bindings() {
    assert_eq!(run(&format!("{OPTION}
        let value = Option::Some(Option::Some(\"inside\"));
        print(match value {{ Option::Some(value) => match value {{ Option::Some(value) => value, Option::None => \"inner missing\" }}, Option::None => \"outer missing\" }});")).output, ["inside"]);
}

#[test]
fn the_subject_and_selected_arm_evaluate_once_in_source_order() {
    let result = run(&format!("{OPTION}
        fn subject() -> Option<distance> {{ print(\"subject\"); move(25cm); return Option::Some(50cm); }}
        fn selected(value: distance) -> distance {{ print(\"selected\"); move(value); return value; }}
        fn skipped() -> distance {{ print(\"skipped\"); return 1m / 0; }}
        print(match subject() {{ Option::Some(value) => selected(value), Option::None => skipped() }});"));
    assert_eq!(result.robot.x, 0.75);
    assert_eq!(result.frames.len(), 3);
    assert_eq!(
        result
            .output
            .iter()
            .filter(|line| line.as_str() == "subject")
            .count(),
        1
    );
    assert_eq!(
        result
            .output
            .iter()
            .filter(|line| line.as_str() == "selected")
            .count(),
        1
    );
    assert!(!result.output.iter().any(|line| line == "skipped"));
    assert_eq!(result.output.last().unwrap(), "0.5m");
}

#[test]
fn unselected_runtime_errors_and_short_circuited_matches_are_skipped() {
    assert_eq!(
        run(&format!(
            "{CHOICE}
        fn fail() -> Choice {{ return fail(); }}
        let values: [number] = [];
        print(match Choice::First {{ Choice::First => 7, Choice::Second => pop(values) }});
        print(false && match fail() {{ Choice::First => true, Choice::Second => false }});
        print(true || match fail() {{ Choice::First => true, Choice::Second => false }});
        print(len(values));"
        ))
        .output,
        ["7", "false", "true", "0"]
    );
}

#[test]
fn match_results_retain_value_semantics_for_structs_arrays_and_enums() {
    assert_eq!(
        run("struct Box<T> { value: T } enum Packet<T> { Data(T) }
        let packet = Packet::Data(Box(value: [1, 2]));
        let selected = match packet { Packet::Data(value) => value };
        push(selected.value, 3); print(packet); print(selected);")
        .output,
        [
            "Packet<Box<[number]>>::Data(Box<[number]>(value: [1, 2]))",
            "Box<[number]>(value: [1, 2, 3])"
        ]
    );
}

#[test]
fn wildcards_return_values_and_do_not_create_payload_bindings() {
    assert_eq!(
        run("enum Event { Idle, Move(distance), Halt }
        print(match Event::Move(1m) { Event::Idle => \"idle\", _ => \"active\" });")
        .output,
        ["active"]
    );
    rejects(
        "enum E { Value(number) } print(match E::Value(1) { _ => value });",
        "undefined variable 'value'",
    );
}

#[test]
fn exhaustive_checking_applies_to_constants_empty_matches_and_unused_functions() {
    rejects(
        &format!("{CHOICE} print(match Choice::First {{ Choice::First => 0 }});"),
        "missing variants: Second",
    );
    rejects(
        &format!("{CHOICE} print(match Choice::First {{}});"),
        "non-exhaustive",
    );
    rejects(
        &format!(
            "{CHOICE} fn unused() -> number {{ return match Choice::First {{ Choice::First => 0 }}; }}"
        ),
        "non-exhaustive",
    );
}

#[test]
fn every_arm_is_type_checked_even_when_the_subject_is_constant() {
    rejects(
        &format!(
            "{CHOICE} print(match Choice::First {{ Choice::First => 1m, Choice::Second => 1s }});"
        ),
        "expected distance, got duration",
    );
    rejects(
        &format!(
            "{CHOICE} print(match Choice::First {{ Choice::First => \"ready\", Choice::Second => 1 }});"
        ),
        "expected string, got number",
    );
    rejects(
        &format!(
            "{CHOICE} print(match Choice::First {{ Choice::First => 0, Choice::Second => unknown }});"
        ),
        "undefined variable 'unknown'",
    );
    rejects(
        &format!(
            "{CHOICE} fn unused<T>(value: T) -> T {{ return match Choice::First {{ Choice::First => value, Choice::Second => value + value }}; }}"
        ),
        "expected number or quantity",
    );
}

#[test]
fn result_types_must_match_annotations_and_nominal_identity() {
    rejects(
        &format!(
            "{CHOICE} let value: string = match Choice::First {{ Choice::First => 1, Choice::Second => 2 }};"
        ),
        "expected string, got number",
    );
    rejects(&format!("{CHOICE} struct A {{ value: number }} struct B {{ value: number }}
        print(match Choice::First {{ Choice::First => A(value: 1), Choice::Second => B(value: 1) }});"), "expected A, got B");
    rejects(
        &format!(
            "{CHOICE} print(match Choice::First {{ Choice::First => [1], Choice::Second => [false] }});"
        ),
        "expected number, got boolean",
    );
}

#[test]
fn arms_require_values_and_ambiguous_results_require_context() {
    rejects(
        &format!(
            "{CHOICE} fn noop() {{}} print(match Choice::First {{ Choice::First => 1, Choice::Second => noop() }});"
        ),
        "does not return a value",
    );
    rejects(
        &format!(
            "{CHOICE} print(match Choice::First {{ Choice::First => [], Choice::Second => [] }});"
        ),
        "cannot infer empty array type",
    );
    rejects(
        &format!(
            "{CHOICE} {OPTION} print(match Choice::First {{ Choice::First => Option::None, Choice::Second => Option::None }});"
        ),
        "cannot infer type argument",
    );
    rejects(
        &format!(
            "{OPTION} let value: number = match Option::None {{ Option::Some(value) => value, Option::None => 0 }};"
        ),
        "cannot infer type argument",
    );
}

#[test]
fn only_enums_can_be_match_subjects() {
    for value in ["1", "true", "\"text\"", "[1]", "Box(value: 1)"] {
        rejects(
            &format!("struct Box<T> {{ value: T }} print(match {value} {{ _ => 0 }});"),
            "match requires an enum value",
        );
    }
}

#[test]
fn duplicate_unreachable_and_incompatible_patterns_are_rejected() {
    rejects(
        &format!(
            "{CHOICE} print(match Choice::First {{ Choice::First => 0, Choice::First => 1, _ => 2 }});"
        ),
        "duplicate match arm",
    );
    rejects(
        &format!("{CHOICE} print(match Choice::First {{ _ => 0, Choice::Second => 1 }});"),
        "unreachable match arm",
    );
    rejects(
        &format!(
            "{CHOICE} print(match Choice::First {{ Choice::First => 0, Choice::Second => 1, _ => 2 }});"
        ),
        "unreachable match arm",
    );
    rejects(
        &format!(
            "{CHOICE} enum Other {{ First, Second }} print(match Choice::First {{ Other::First => 0, _ => 1 }});"
        ),
        "expected Choice, got Other",
    );
    rejects(
        &format!("{CHOICE} print(match Choice::First {{ Choice::Missing => 0, _ => 1 }});"),
        "unknown variant 'Missing'",
    );
    rejects(
        "enum E { Pair(number, number), Empty } print(match E::Empty { E::Pair(value, value) => value, E::Empty => 0 });",
        "duplicate pattern binding",
    );
    rejects(
        "enum E { Pair(number, number), Empty } print(match E::Empty { E::Pair(value) => value, E::Empty => 0 });",
        "expects 2 bindings",
    );
}

#[test]
fn commas_arrows_and_expression_bodies_have_unambiguous_syntax() {
    for source in [
        "let value = match Choice::First { Choice::First => 1 Choice::Second => 2 };",
        "let value = match Choice::First { Choice::First 1, Choice::Second => 2 };",
        "let value = match Choice::First { Choice::First => { 1 }, Choice::Second => 2 };",
        "let value = match Choice::First { Choice::First => return 1, Choice::Second => 2 };",
        "let value = match Choice::First { Choice::First => break, Choice::Second => 2 };",
        "let value = match Choice::First { Choice::First if true => 1, Choice::Second => 2 };",
    ] {
        assert!(parse(&format!("{CHOICE} {source}")).is_err(), "{source}");
    }
    assert_eq!(
        run(&format!(
            "{CHOICE} print(match Choice::First {{ Choice::First => 1, Choice::Second => 2, }});"
        ))
        .output,
        ["1"]
    );
}

#[test]
fn execution_budgets_charge_match_patterns_and_discarded_payload_positions() {
    let first = parse(
        "enum E { A, B(number) } let value = E::A; print(match value { E::A => 1, E::B(_) => 2 });",
    )
    .unwrap();
    let second = parse("enum E { A, B(number) } let value = E::B(7); print(match value { E::A => 1, E::B(_) => 2 });").unwrap();
    assert_eq!(simulate(&first, 5).unwrap().steps, 5);
    assert_eq!(simulate(&second, 8).unwrap().steps, 8);
    assert!(
        simulate(&first, 4)
            .unwrap_err()
            .message
            .contains("step limit")
    );
    assert!(
        simulate(&second, 7)
            .unwrap_err()
            .message
            .contains("step limit")
    );
}

#[test]
fn expression_arm_and_payload_binding_limits_remain_bounded() {
    let arms = vec!["Choice::First => 0"; 66].join(",");
    rejects(
        &format!("{CHOICE} print(match Choice::First {{ {arms} }});"),
        "match exceeds 65 arms",
    );
    let payload = vec!["number"; 64].join(",");
    let values = (0..64).map(|n| n.to_string()).collect::<Vec<_>>().join(",");
    let bindings = (0..64)
        .map(|n| format!("v{n}"))
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(run(&format!("enum E {{ Values({payload}) }} print(match E::Values({values}) {{ E::Values({bindings}) => v63 }});")).output, ["63"]);
}

#[test]
fn nested_matches_obey_the_expression_depth_limit_without_stack_overflow() {
    let mut value = "1".to_string();
    for _ in 0..127 {
        value = format!("match value {{ E::A => {value} }}");
    }
    assert_eq!(
        run(&format!("enum E {{ A }} let value = E::A; print({value});")).output,
        ["1"]
    );
    rejects(
        &format!("enum E {{ A }} let value = E::A; print(match value {{ E::A => {value} }});"),
        "expression nesting exceeds 128",
    );
}

#[test]
fn recursive_match_results_keep_the_sixty_four_call_boundary() {
    let source = "enum E { A } fn descend<T>(n: number, value: T) -> T {
        if n == 0 { return value; }
        return match E::A { E::A => descend(n - 1, value) };
    }";
    assert_eq!(
        run(&format!("{source} print(descend(63, \"done\"));")).output,
        ["done"]
    );
    let program = parse(&format!("{source} print(descend(64, \"done\"));")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth exceeds 64")
    );
}

#[test]
fn combined_blocks_calls_and_match_expressions_stop_at_the_execution_depth_limit() {
    let body = format!(
        "{}return match E::A {{ E::A => again(value) }};{}",
        "if true {".repeat(60),
        "}".repeat(60)
    );
    let program = parse(&format!(
        "enum E {{ A }} fn again<T>(value: T) -> T {{ {body} return value; }} print(again(1));"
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
fn selected_arm_runtime_errors_keep_the_expression_location() {
    let source = format!(
        "{CHOICE}\nlet values: [number] = [];\nprint(match Choice::Second {{\n    Choice::First => 0,\n    Choice::Second => pop(values),\n}});"
    );
    let program = parse(&source).unwrap();
    let error = simulate(&program, 1000).unwrap_err();
    assert_eq!(error.location.line, 5);
    assert!(error.message.contains("cannot pop an empty array"));
}

#[test]
fn imported_matches_resolve_generic_patterns_and_aliases_and_elaborate_arm_calls() {
    let program = parse_with_loader(ModuleSource { name: "main".into(), text: r#"
        import "library" as first; import "library" as second;
        let value: second::Option<distance> = first::Option::Some(50cm);
        print(match value { second::Option::Some(value) => first::identity(value), first::Option::None => 0m });
        print(second::unwrap_or(first::Option::None, "ready"));
        "#.into() }, |_, path| Ok(ModuleSource { name: path.into(), text: format!("{OPTION}
        fn identity<T>(value: T) -> T {{ return value; }}
        fn unwrap_or<T>(value: Option<T>, fallback: T) -> T {{ return match value {{ Option::Some(item) => identity(item), Option::None => identity(fallback) }}; }}") })).unwrap();
    assert_eq!(simulate(&program, 1000).unwrap().output, ["0.5m", "ready"]);
}

#[test]
fn imported_type_and_runtime_errors_preserve_body_or_caller_source() {
    let compile = |entry: &str, module: &str| {
        parse_with_loader(
            ModuleSource {
                name: "main".into(),
                text: entry.into(),
            },
            |_, _| {
                Ok(ModuleSource {
                    name: "library".into(),
                    text: module.into(),
                })
            },
        )
    };
    assert_eq!(compile("import \"library\" as lib;", &format!("{CHOICE} fn unused() -> number {{ return match Choice::First {{ Choice::First => 1, Choice::Second => false }}; }}")).unwrap_err().source.as_deref(), Some("library"));
    let program = compile("import \"library\" as lib; lib::fail();", &format!("{CHOICE} fn fail() -> number {{ return match Choice::Second {{ Choice::First => 0, Choice::Second => 1 / 0 }}; }}")).unwrap();
    assert_eq!(
        simulate(&program, 1000).unwrap_err().source.as_deref(),
        Some("library")
    );
    let program = compile(&format!("import \"library\" as lib; {CHOICE} lib::identity(match Choice::First {{ Choice::First => 1 / 0, Choice::Second => 0 }});"), "fn identity<T>(value: T) -> T { return value; }").unwrap();
    assert_eq!(
        simulate(&program, 1000).unwrap_err().source.as_deref(),
        Some("main")
    );
}

#[test]
fn match_value_example_uses_typed_results_and_finishes_the_task_sequence() {
    let result = run(include_str!("../examples/match_values.robo"));
    assert_eq!(result.robot.x, 0.75);
    assert_eq!(result.robot.elapsed, 1.25);
    assert_eq!(result.frames.len(), 4);
    assert_eq!(result.output.first().unwrap(), "step: 0.5m");
    assert!(
        result
            .output
            .iter()
            .any(|line| line == "fallback: no reading")
    );
    assert!(result.output.iter().any(|line| line == "position: 0.5m"));
    assert!(result.output.iter().any(|line| line == "advance: 0.25m"));
    assert!(result.output.iter().any(|line| line == "pause: 0.5s"));
    assert_eq!(result.output.last().unwrap(), "finish");
}
