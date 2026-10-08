use robo_lang::{ModuleSource, Simulation, parse, parse_with_loader, simulate};

const TYPES: &str = "enum Option<T> { Some(T), None } struct Box<T> { value: T }";
const ID: &str = "fn identity<T>(value: T) -> T { return value; }";

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}
fn rejects(source: &str, message: &str) {
    let error = parse(source).unwrap_err();
    assert!(error.message.contains(message), "{source}\n{error}");
}

#[test]
fn calls_infer_scalar_and_unit_types_from_values() {
    assert_eq!(run(&format!("{ID}
        print(identity(42)); print(identity(\"🤖\")); print(identity(true));
        print(identity(50cm)); print(identity(2s)); print(identity(90deg)); print(identity(25cm/s));")).output,
        ["42", "🤖", "true", "0.5m", "2s", "90deg", "0.25m/s"]);
}

#[test]
fn enum_and_struct_constructors_infer_from_payloads_and_named_fields() {
    assert_eq!(
        run(&format!(
            "{TYPES}
        print(Option::Some(50cm)); print(Box(value: \"R-01\"));
        print(Box(value: Option::Some([1, 2])));
        enum Pair<A, B> {{ Both(A, B) }}
        print(Pair::Both(1m, true));"
        ))
        .output,
        [
            "Option<distance>::Some(0.5m)",
            "Box<string>(value: \"R-01\")",
            "Box<Option<[number]>>(value: Option<[number]>::Some([1, 2]))",
            "Pair<distance, boolean>::Both(1m, true)"
        ]
    );
}

#[test]
fn annotations_infer_empty_variants_empty_records_and_zero_argument_functions() {
    assert_eq!(
        run(&format!(
            "{TYPES}
        struct Tag<T> {{}}
        fn empty<T>() -> [T] {{ return []; }}
        let optional: Option<distance> = Option::None;
        let called: Option<string> = Option::None();
        let tag: Tag<number> = Tag(); let values: [bool] = empty();
        print(optional); print(called); print(tag); print(values);"
        ))
        .output,
        [
            "Option<distance>::None",
            "Option<string>::None",
            "Tag<number>()",
            "[]"
        ]
    );
}

#[test]
fn expected_types_propagate_through_nested_calls_fields_and_payloads() {
    assert_eq!(run(&format!("{TYPES} {ID}
        let result: Box<Option<[distance]>> = Box(value: identity(Option::Some(identity([]))));
        print(result); let nested: Option<Option<number>> = Option::Some(Option::None); print(nested);
        let empty: [number] = identity(identity([])); print(empty);")).output,
        ["Box<Option<[distance]>>(value: Option<[distance]>::Some([]))", "Option<Option<number>>::Some(Option<number>::None)", "[]"]);
}

#[test]
fn assignment_targets_supply_types_for_variables_fields_and_array_elements() {
    assert_eq!(
        run(&format!(
            "{TYPES} {ID}
        let value = Option::Some(1); value = Option::None;
        let holder = Box(value: Option::Some(\"x\")); holder.value = identity(Option::None);
        let values = [Option::Some(1m)]; values[identity(0)] = Option::None;
        print(value); print(holder); print(values);"
        ))
        .output,
        [
            "Option<number>::None",
            "Box<Option<string>>(value: Option<string>::None)",
            "[Option<distance>::None]"
        ]
    );
}

#[test]
fn function_signatures_and_returns_supply_expected_types() {
    assert_eq!(
        run(&format!(
            "{TYPES} {ID}
        fn missing() -> Option<string> {{ return identity(Option::None); }}
        fn show(value: Box<Option<distance>>) {{ print(value); }}
        show(Box(value: Option::None)); print(missing());"
        ))
        .output,
        [
            "Box<Option<distance>>(value: Option<distance>::None)",
            "Option<string>::None"
        ]
    );
}

#[test]
fn later_call_arguments_can_supply_types_for_earlier_empty_values() {
    assert_eq!(run(&format!("{TYPES}
        fn append<T>(values: [T], value: T) -> [T] {{ push(values, value); return values; }}
        fn or_else<T>(value: Option<T>, fallback: T) -> T {{
            match value {{ Option::Some(item) => {{ return item; }}, Option::None => {{ return fallback; }} }}
        }}
        print(append([], \"ready\")); print(or_else(Option::None, 50cm));
        print(append([], Option::Some(1))); print(append([Option::None], Option::Some(true)));")).output,
        ["[\"ready\"]", "0.5m", "[Option<number>::Some(1)]", "[Option<boolean>::None, Option<boolean>::Some(true)]"]);
}

#[test]
fn named_field_order_does_not_change_what_can_be_inferred() {
    assert_eq!(
        run("struct Pair<T> { first: T, second: T }
        print(Pair(first: [], second: [1])); print(Pair(second: [], first: [2]));")
        .output,
        [
            "Pair<[number]>(first: [], second: [1])",
            "Pair<[number]>(first: [2], second: [])"
        ]
    );
}

#[test]
fn multiple_parameters_infer_independently_from_arguments_and_context() {
    assert_eq!(
        run("enum Result<T, E> { Ok(T), Err(E) }
        fn success<T, E>(value: T) -> Result<T, E> { return Result::Ok(value); }
        let good: Result<number, string> = success(42); print(good);
        let bad: Result<number, string> = Result::Err(\"failed\"); print(bad);
        struct Pair<A, B> { first: A, second: B }
        print(Pair(first: 1m, second: \"distance\"));")
        .output,
        [
            "Result<number, string>::Ok(42)",
            "Result<number, string>::Err(\"failed\")",
            "Pair<distance, string>(first: 1m, second: \"distance\")"
        ]
    );
}

#[test]
fn array_elements_supply_context_to_earlier_empty_elements() {
    assert_eq!(
        run(&format!(
            "{TYPES}
        print([Option::None, Option::Some(50cm)]); print([[], [1, 2]]);
        print([Box(value: []), Box(value: [true])]);"
        ))
        .output,
        [
            "[Option<distance>::None, Option<distance>::Some(0.5m)]",
            "[[], [1, 2]]",
            "[Box<[boolean]>(value: []), Box<[boolean]>(value: [true])]"
        ]
    );
}

#[test]
fn mutations_and_match_bindings_preserve_inferred_nominal_types() {
    assert_eq!(run(&format!("{TYPES}
        let values: [Option<distance>] = []; push(values, Option::None); push(values, Option::Some(50cm));
        let latest = pop(values); match latest {{
            Option::Some(value) => {{ print(Box(value: value)); }}, Option::None => {{}}
        }} print(values);")).output,
        ["Box<distance>(value: 0.5m)", "[Option<distance>::None]"]);
}

#[test]
fn caller_type_parameters_remain_opaque_even_with_matching_callee_names() {
    assert_eq!(
        run(&format!(
            "{TYPES} {ID}
        fn wrap<T>(value: T) -> Box<T> {{ return Box(value: identity(value)); }}
        fn some<U>(value: U) -> Option<U> {{ return Option::Some(identity(wrap(value)).value); }}
        print(some(1m)); print(some(\"🤖\"));"
        ))
        .output,
        ["Option<distance>::Some(1m)", "Option<string>::Some(\"🤖\")"]
    );
    rejects(
        &format!("{ID} fn bad<T>(value: T) -> T {{ return identity(1); }}"),
        "expected T, got number",
    );
    rejects(
        &format!("{ID} fn bad<T>(value: T) -> T {{ return identity(value) + 1; }}"),
        "expected number or quantity",
    );
}

#[test]
fn generic_bodies_can_infer_contextual_none_and_empty_arrays() {
    assert_eq!(
        run(&format!(
            "{TYPES} {ID}
        fn missing<T>() -> Box<Option<T>> {{ return Box(value: Option::None); }}
        fn empty<T>() -> [T] {{ return identity([]); }}
        let value: Box<Option<string>> = missing(); print(value);
        let values: [distance] = empty(); print(values);"
        ))
        .output,
        ["Box<Option<string>>(value: Option<string>::None)", "[]"]
    );
}

#[test]
fn unused_definitions_and_skipped_branches_still_require_sound_inference() {
    rejects(
        &format!("{TYPES} fn unused() {{ let value = Option::None; }}"),
        "cannot infer type argument 'T'",
    );
    rejects(
        &format!("{ID} if false {{ identity([]); }}"),
        "cannot infer type argument 'T'",
    );
    rejects(
        "fn bad<T>(value: T) { let values = [value, 1]; }",
        "expected T, got number",
    );
}

#[test]
fn ambiguous_parameters_require_annotations_or_explicit_arguments() {
    for source in [
        format!("{TYPES} let value = Option::None;"),
        format!("{TYPES} let value = Option::None();"),
        format!("{ID} identity([]);"),
        "struct Tag<T> {} let tag = Tag();".into(),
        "fn empty<T>() -> [T] { return []; } let values = empty();".into(),
        "enum Result<T, E> { Ok(T), Err(E) } print(Result::Ok(1));".into(),
        "fn unused<T>(value: number) {} unused(1);".into(),
    ] {
        rejects(&source, "cannot infer type argument");
    }
    rejects(
        &format!("{TYPES} print([Option::None, Option::None]);"),
        "cannot infer type argument",
    );
}

#[test]
fn inconsistent_constraints_and_physical_units_are_rejected_without_casts() {
    rejects(
        "fn same<T>(a: T, b: T) {} same(1, \"x\");",
        "expected number, got string",
    );
    rejects(
        "struct Pair<T> { a: T, b: T } let p = Pair(a: 1m, b: 1s);",
        "expected distance, got duration",
    );
    rejects(
        &format!("{ID} let value: string = identity(1);"),
        "expected string, got number",
    );
    rejects(
        &format!("{TYPES} let value: Option<distance> = Option::Some(1s);"),
        "expected distance, got duration",
    );
    rejects(
        "enum Pair<T> { Both([T], [T]) } let p = Pair::Both([1], [false]);",
        "expected number, got boolean",
    );
    rejects(
        "struct Pair<T> { a: T, b: [T] } let p = Pair(a: [1], b: [1]);",
        "expected [number], got number",
    );
}

#[test]
fn explicit_arguments_stay_authoritative_and_partial_lists_are_rejected() {
    rejects(
        &format!("{ID} print(identity::<number>(\"x\"));"),
        "expected number, got string",
    );
    rejects(
        &format!("{ID} let value: string = identity::<number>(1);"),
        "expected string, got number",
    );
    rejects(
        "fn pair<A, B>(a: A, b: B) {} pair::<number>(1, true);",
        "expected 2 type arguments, got 1",
    );
    rejects(
        "struct Tag<T> {} let tag: Tag<number> = Tag::<string>();",
        "expected Tag<number>, got Tag<string>",
    );
    rejects(
        &format!("{TYPES} let value: Option = Option::Some(1);"),
        "expected 1 type arguments, got 0",
    );
}

#[test]
fn inference_cannot_merge_distinct_nominal_types() {
    rejects(
        "struct A { value: number } struct B { value: number }
        fn same<T>(a: T, b: T) {} same(A(value: 1), B(value: 1));",
        "expected A, got B",
    );
    rejects(
        &format!(
            "{TYPES} enum Other<T> {{ Some(T), None }}
        let value: Option<number> = Other::None;"
        ),
        "Option<number>",
    );
}

#[test]
fn malformed_constructor_shapes_and_value_arity_fail_before_ambiguity() {
    rejects(
        "struct Pair<T> { first: T, second: T } Pair(first: [], first: []);",
        "duplicate field",
    );
    rejects(
        "struct Box<T> { value: T } Box(wrong: []);",
        "unknown field",
    );
    rejects(
        "struct Pair<T> { first: T, second: T } Pair(first: []);",
        "missing field",
    );
    rejects(&format!("{ID} identity();"), "expects 1 arguments");
    rejects(&format!("{TYPES} Option::Some();"), "expects 1 arguments");
}

#[test]
fn invalid_names_inside_deferred_arguments_are_not_hidden() {
    rejects(
        "fn same<T>(a: [T], b: T) {} same([unknown], 1);",
        "undefined variable 'unknown'",
    );
    rejects(
        "fn same<T>(a: [T], b: T) {} same([], missing());",
        "unknown function 'missing'",
    );
    rejects(
        &format!("{TYPES} fn same<T>(a: T, b: T) {{}} same(Option::Missing, Option::Some(1));"),
        "unknown variant",
    );
}

#[test]
fn inference_preserves_runtime_evaluation_order_and_value_semantics() {
    assert_eq!(
        run(&format!(
            "{TYPES}
        fn mark<T>(value: T, label: string) -> T {{ print(label); return value; }}
        fn append<T>(values: [T], value: T) -> [T] {{ push(values, value); return values; }}
        print(append(mark([], \"first\"), mark(1, \"second\")));
        struct Pair<T> {{ first: T, second: T }}
        print(Pair(second: mark([], \"third\"), first: mark([2], \"fourth\")));
        let values: [number] = []; print(append(values, 3)); print(values);"
        ))
        .output,
        [
            "first",
            "second",
            "[1]",
            "third",
            "fourth",
            "Pair<[number]>(first: [2], second: [])",
            "[3]",
            "[]"
        ]
    );
}

#[test]
fn explicit_and_inferred_programs_have_identical_results_frames_and_budgets() {
    let source = format!(
        "{TYPES} {ID}
        let step: Option<distance> = identity(Option::Some(50cm));
        match step {{ Option::Some(d) => {{ move(identity(d)); }}, Option::None => {{}} }}
        print(Box(value: identity(\"ok\")));"
    );
    let explicit = source
        .replace("identity(Option", "identity::<Option<distance>>(Option")
        .replace("Option::Some(50cm)", "Option::<distance>::Some(50cm)")
        .replace("identity(d)", "identity::<distance>(d)")
        .replace("Box(value:", "Box::<string>(value:")
        .replace("identity(\"ok\")", "identity::<string>(\"ok\")");
    let inferred = run(&source);
    let explicit = run(&explicit);
    assert_eq!(inferred.robot, explicit.robot);
    assert_eq!(inferred.output, explicit.output);
    assert_eq!(inferred.steps, explicit.steps);
    // Additional source spelling moves columns; action/state/budget remain equal.
    assert_eq!(
        inferred
            .frames
            .iter()
            .map(|frame| (frame.robot, frame.action, frame.step))
            .collect::<Vec<_>>(),
        explicit
            .frames
            .iter()
            .map(|frame| (frame.robot, frame.action, frame.step))
            .collect::<Vec<_>>()
    );
    let program = parse(&source).unwrap();
    assert!(
        simulate(&program, inferred.steps - 1)
            .unwrap_err()
            .message
            .contains("step limit")
    );
}

#[test]
fn inferred_calls_are_elaborated_in_control_flow_indices_and_nested_expressions() {
    assert_eq!(
        run(&format!(
            "{TYPES} {ID}
        let values = [1, 2]; values[identity(0)] = identity(3); print(values[identity(0)]);
        repeat identity(1) {{ print(identity(true) && !identity(false)); }}
        for value in identity([1, 2]) {{ if identity(value) == 2 {{ print(identity(value)); }} }}
        while identity(false) {{ print(identity(0)); }}
        let option = Option::Some(identity(4)); match identity(option) {{
            Option::Some(value) => {{ print(identity(value)); }}, Option::None => {{}}
        }}"
        ))
        .output,
        ["3", "true", "2", "4"]
    );
}

#[test]
fn inferred_recursive_calls_keep_the_sixty_four_call_boundary() {
    let source = "fn descend<T>(n: number, value: T) -> T {
        if n == 0 { return value; } return descend(n - 1, value);
    }";
    assert_eq!(
        run(&format!("{source} print(descend(63, \"ok\"));")).output,
        ["ok"]
    );
    let program = parse(&format!("{source} print(descend(64, \"ok\"));")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth exceeds 64")
    );
}

#[test]
fn inferred_polymorphic_recursion_obeys_runtime_type_depth_limits() {
    let source = "fn grow<T>(n: number, value: T) { if n > 0 { grow(n - 1, [value]); } }";
    run(&format!("{source} grow(32, 1);"));
    let program = parse(&format!("{source} grow(33, 1);")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("aggregate type nesting exceeds 32")
    );
}

#[test]
fn deeply_nested_inferred_calls_and_arrays_do_not_repeat_successful_subtrees() {
    let nested = format!("{}1{}", "identity(".repeat(127), ")".repeat(127));
    let program = parse(&format!("{ID} print({nested});")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth exceeds 64")
    );
    let arrays = format!("{}1{}", "[".repeat(32), "]".repeat(32));
    assert!(parse(&format!("let values = {arrays};")).is_ok());
    let mut nested = "[1]".to_string();
    for _ in 0..30 {
        nested = format!("same([], {nested})");
    }
    assert_eq!(
        run(&format!(
            "fn same<T>(a: T, b: T) -> T {{ return a; }} print({nested});"
        ))
        .output,
        ["[]"]
    );
}

#[test]
fn inferred_aggregate_instances_obey_the_same_512_type_limit() {
    let mut source = "struct Box<T> { value: T }".to_string();
    for n in 0..512 {
        source.push_str(&format!("struct S{n} {{}} let b{n} = Box(value: S{n}());"));
    }
    run(&source);
    source.push_str("struct S512 {} let b512 = Box(value: S512());");
    rejects(&source, "generic type instantiation count exceeds 512");
}

#[test]
fn inference_diagnostics_point_to_the_ambiguous_call() {
    let error = parse(&format!("{TYPES}\nlet value = Option::None;")).unwrap_err();
    assert_eq!(error.location.line, 2);
    assert_eq!(error.location.column, 13);
    assert!(error.message.contains("::<...> or a type annotation"));
}

#[test]
fn identical_source_positions_in_modules_have_independent_inferred_types() {
    let program = parse_with_loader(
        ModuleSource {
            name: "main".into(),
            text: r#"
        import "numbers" as numbers; import "strings" as strings;
        print(numbers::make()); print(strings::make());
        "#
            .into(),
        },
        |_, path| {
            Ok(ModuleSource {
                name: path.into(),
                text: format!(
                    "{ID}\nfn make() -> {} {{ return identity({}); }}",
                    if path == "numbers" {
                        "number"
                    } else {
                        "string"
                    },
                    if path == "numbers" { "42" } else { "\"🤖\"" }
                ),
            })
        },
    )
    .unwrap();
    assert_eq!(simulate(&program, 1000).unwrap().output, ["42", "🤖"]);
}

#[test]
fn module_aliases_and_imported_generic_bodies_keep_canonical_type_identity() {
    let program = parse_with_loader(ModuleSource { name: "main".into(), text: r#"
        import "library" as first; import "library" as second;
        struct Reading { x: distance }
        let value: first::Box<Reading> = second::wrap(Reading(x: 50cm));
        print(first::identity(value).value.x);
        let missing: second::Option<first::Box<number>> = first::Option::None;
        match missing { second::Option::Some(box) => { print(box.value); }, first::Option::None => { print("none"); } }
        "#.into() }, |_, path| Ok(ModuleSource { name: path.into(), text: format!("{TYPES} {ID}
        fn wrap<T>(value: T) -> Box<T> {{ return Box(value: identity(value)); }}") })).unwrap();
    assert_eq!(simulate(&program, 1000).unwrap().output, ["0.5m", "none"]);
}

#[test]
fn imported_inference_errors_and_runtime_errors_preserve_source_identity() {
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
    assert_eq!(
        compile(
            "import \"library\" as lib;",
            &format!("{TYPES} fn bad() {{ print(Option::None); }}")
        )
        .unwrap_err()
        .source
        .as_deref(),
        Some("library")
    );
    assert_eq!(
        compile("import \"library\" as lib; lib::identity([]);", ID)
            .unwrap_err()
            .source
            .as_deref(),
        Some("main")
    );
    let program = compile("import \"library\" as lib; lib::identity(1 / 0);", ID).unwrap();
    assert_eq!(
        simulate(&program, 1000).unwrap_err().source.as_deref(),
        Some("main")
    );
    let program = compile(
        "import \"library\" as lib; let value: number = lib::fail();",
        "fn fail<T>() -> T { let values: [T] = []; return pop(values); }",
    )
    .unwrap();
    assert_eq!(
        simulate(&program, 1000).unwrap_err().source.as_deref(),
        Some("library")
    );
}

#[test]
fn equality_can_infer_an_ambiguous_operand_from_the_other_operand() {
    assert_eq!(
        run(&format!(
            "{TYPES}
        print(Option::None == Option::Some(1)); print(Option::Some(1) != Option::None);
        print([] == [1]); print([1] != []);"
        ))
        .output,
        ["false", "true", "false", "true"]
    );
    rejects(
        &format!("{TYPES} print(Option::None == Option::None);"),
        "cannot infer type argument",
    );
}

#[test]
fn unknown_variants_and_missing_payloads_fail_without_waiting_for_context() {
    rejects(
        &format!("{TYPES} print(Option::Missing);"),
        "unknown variant 'Missing'",
    );
    rejects(
        &format!("{TYPES} print(Option::Some);"),
        "expects 1 arguments",
    );
}

#[test]
fn boolean_operators_supply_boolean_context_without_executing_skipped_calls() {
    let source = "fn fail<T>() -> T { let values: [T] = []; return pop(values); }
        print(false && fail()); print(true || fail()); print(!false);";
    assert_eq!(run(source).output, ["false", "true", "true"]);
    let program = parse(
        "fn fail<T>() -> T { let values: [T] = []; return pop(values); } print(fail() && false);",
    )
    .unwrap();
    assert!(
        simulate(&program, 1000)
            .unwrap_err()
            .message
            .contains("empty array")
    );
}

#[test]
fn ambiguous_nested_calls_do_not_repeat_unchanged_failed_subtrees() {
    let mut nested = "Option::None".to_string();
    for _ in 0..60 {
        nested = format!("ambiguous(1, {nested})");
    }
    rejects(
        &format!(
            "{TYPES} fn ambiguous<T, U>(first: T, second: U) -> T {{ return first; }} print({nested});"
        ),
        "cannot infer type argument 'U'",
    );
}
