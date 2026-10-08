use robo_lang::{ModuleSource, Simulation, parse, parse_with_loader, simulate};

const OPTION: &str = "enum Option<T> { Some(T), None }";
const ID: &str = "fn identity<T>(value: T) -> T { return value; }";

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}

fn rejects(source: &str, message: &str) {
    let error = parse(source).unwrap_err();
    assert!(error.message.contains(message), "{source}\n{error}");
}

#[test]
fn one_function_preserves_numbers_strings_booleans_and_units() {
    assert_eq!(
        run(&format!(
            "{ID}
        print(identity::<number>(42)); print(identity::<string>(\"🤖\"));
        print(identity::<bool>(true)); print(identity::<distance>(50cm));
        print(identity::<duration>(2s)); print(identity::<angle>(90deg));
        print(identity::<speed>(25cm/s));"
        ))
        .output,
        ["42", "🤖", "true", "0.5m", "2s", "90deg", "0.25m/s"]
    );
}

#[test]
fn enums_retain_concrete_tags_and_typed_payloads_in_matches() {
    let result = run(&format!(
        "{OPTION}
        let reading: Option<distance> = Option::<distance>::Some(75cm);
        print(reading); print(Option::<string>::None); print(Option::None::<bool>());
        match reading {{ Option::Some(d) => {{ move(d); }}, Option::None => {{}} }}"
    ));
    assert_eq!(result.robot.x, 0.75);
    assert_eq!(
        &result.output[..3],
        [
            "Option<distance>::Some(0.75m)",
            "Option<string>::None",
            "Option<boolean>::None"
        ]
    );
}

#[test]
fn multiple_type_parameters_in_result_enum_substitute_independently() {
    assert_eq!(run("enum Result<T, E> { Ok(T), Err(E) }
        fn unwrap_or<T, E>(result: Result<T, E>, fallback: T) -> T {
            match result { Result::Ok(value) => { return value; }, Result::Err(_) => { return fallback; } }
        }
        print(unwrap_or::<number, string>(Result::<number, string>::Ok(42), 0));
        print(unwrap_or::<number, string>(Result::<number, string>::Err(\"failed\"), 7));").output, ["42", "7"]);
}

#[test]
fn generic_records_allow_typed_fields_assignment_and_copying() {
    assert_eq!(
        run("struct Box<T> { value: T }
        let original = Box::<[number]>(value: [1]); let copy = original;
        push(copy.value, 2); copy.value[0] = 9;
        print(original); print(copy); print(pop(copy.value));")
        .output,
        [
            "Box<[number]>(value: [1])",
            "Box<[number]>(value: [9, 2])",
            "2"
        ]
    );
}

#[test]
fn generic_array_builders_use_contextual_empty_arrays_and_value_parameters() {
    assert_eq!(run("fn append<T>(values: [T], value: T) -> [T] { push(values, value); return values; }
        fn singleton<T>(value: T) -> [T] { let values: [T] = []; push(values, value); return values; }
        let names: [string] = []; print(append::<string>(names, \"R-01\")); print(names);
        print(singleton::<distance>(50cm)); print(append::<[number]>([], []));").output,
        ["[\"R-01\"]", "[]", "[0.5m]", "[[]]"]);
}

#[test]
fn generic_for_loops_return_the_last_item_without_empty_pop() {
    assert_eq!(
        run(&format!(
            "{OPTION}
        fn last<T>(values: [T]) -> Option<T> {{
            let result: Option<T> = Option::<T>::None;
            for value in values {{ result = Option::<T>::Some(value); }}
            return result;
        }}
        print(last::<number>([1, 2])); print(last::<string>([]));
        print(last::<distance>([50cm, 1m]));"
        ))
        .output,
        [
            "Option<number>::Some(2)",
            "Option<string>::None",
            "Option<distance>::Some(1m)"
        ]
    );
}

#[test]
fn nested_applications_of_the_same_template_are_finite_types() {
    assert_eq!(run(&format!("{OPTION} {ID}
        let nested: Option<Option<number>> = Option::<Option<number>>::Some(Option::<number>::Some(3));
        print(identity::<Option<Option<number>>>(nested));
        match nested {{ Option::Some(inner) => {{ match inner {{
            Option::Some(n) => {{ print(n); }}, Option::None => {{}}
        }} }}, Option::None => {{}} }}")).output,
        ["Option<Option<number>>::Some(Option<number>::Some(3))", "3"]);
}

#[test]
fn generic_equality_is_available_without_assuming_numeric_operations() {
    assert_eq!(
        run("struct Box<T> { value: T }
        fn same<T>(a: T, b: T) -> bool { return a == b; }
        print(same::<string>(\"日\", \"日\")); print(same::<[number]>([1], [2]));
        print(same::<Box<number>>(Box::<number>(value: 1), Box::<number>(value: 1)));")
        .output,
        ["true", "false", "true"]
    );
}

#[test]
fn unused_generic_bodies_cannot_assume_properties_of_t() {
    for body in [
        "return value + value;",
        "return -value;",
        "return +value;",
        "move(value); return value;",
        "if value { return value; } return value;",
        "print(len(value)); return value;",
        "print(str(value)); return value;",
        "print(value[0]); return value;",
        "print(value.x); return value;",
        "print(value < value); return value;",
    ] {
        assert!(
            parse(&format!("fn invalid<T>(value: T) -> T {{ {body} }}")).is_err(),
            "{body}"
        );
    }
    rejects(
        "fn invalid<T, U>(value: T) -> U { return value; }",
        "expected U, got T",
    );
    rejects(
        "fn invalid<T>(value: T) -> T { return 1; }",
        "expected T, got number",
    );
}

#[test]
fn missing_type_arguments_are_rejected_even_with_context_or_values() {
    rejects(
        &format!("{ID} print(identity(1));"),
        "expected 1 type arguments, got 0",
    );
    rejects(
        &format!("{OPTION} let value: Option<number> = Option::Some(1);"),
        "expected 1 type arguments, got 0",
    );
    rejects(
        &format!("{OPTION} let value: Option = Option::<number>::None;"),
        "expected 1 type arguments, got 0",
    );
    rejects(
        "struct Box<T> { value: T } let b = Box(value: 1);",
        "expected 1 type arguments, got 0",
    );
}

#[test]
fn type_argument_count_is_checked_for_functions_structs_and_enums() {
    rejects(
        &format!("{ID} identity::<number, string>(1);"),
        "expected 1 type arguments, got 2",
    );
    rejects(
        "struct Box<T> {} let b = Box::<number, bool>();",
        "expected 1 type arguments, got 2",
    );
    rejects(
        &format!("{OPTION} let b = Option::<number, bool>::None;"),
        "expected 1 type arguments, got 2",
    );
    rejects(
        "fn ordinary() {} ordinary::<number>();",
        "expected 0 type arguments, got 1",
    );
    rejects(
        "struct Ordinary {} let b: Ordinary<number> = Ordinary();",
        "expected 0 type arguments, got 1",
    );
}

#[test]
fn concrete_type_arguments_are_part_of_nominal_identity_even_without_payload() {
    rejects(
        &format!("{OPTION} let value = Option::<number>::None; value = Option::<string>::None;"),
        "expected Option<number>, got Option<string>",
    );
    rejects(
        "struct Tag<T> {} print(Tag::<number>() == Tag::<string>());",
        "expected Tag<number>, got Tag<string>",
    );
    assert_eq!(
        run(
            "struct Tag<T> {} print(Tag::<number>()); print(Tag::<string>());
        print(Tag::<number>() == Tag::<number>());"
        )
        .output,
        ["Tag<number>()", "Tag<string>()", "true"]
    );
}

#[test]
fn wrong_payloads_fields_parameters_and_assignments_are_rejected() {
    rejects(
        &format!("{OPTION} let b = Option::<distance>::Some(1s);"),
        "expected distance, got duration",
    );
    rejects(
        "struct Box<T> { value: T } let b = Box::<string>(value: 1);",
        "expected string, got number",
    );
    rejects(
        &format!("{ID} print(identity::<number>(\"x\"));"),
        "expected number, got string",
    );
    rejects(
        "struct Box<T> { value: T } let b = Box::<number>(value: 1); b.value = false;",
        "expected number, got boolean",
    );
}

#[test]
fn all_generic_match_arms_are_checked_for_payload_types_and_exhaustiveness() {
    rejects(
        &format!("{OPTION} match Option::<number>::None {{ Option::None => {{}} }}"),
        "non-exhaustive",
    );
    rejects(
        &format!(
            "{OPTION} match Option::<string>::None {{ Option::Some(value) => {{ move(value); }}, Option::None => {{}} }}"
        ),
        "got string",
    );
    rejects(
        &format!(
            "{OPTION} enum Other<T> {{ Some(T), None }} match Option::<number>::None {{ Other::Some(value) => {{}}, _ => {{}} }}"
        ),
        "expected Option<number>, got Other<number>",
    );
}

#[test]
fn parameters_are_definition_scoped_and_may_shadow_nominal_type_names() {
    assert_eq!(
        run("struct T { value: number }
        fn identity<T>(value: T) -> T { let copy: T = value; return copy; }
        fn ordinary(value: T) -> number { return value.value; }
        print(identity::<string>(\"x\")); print(ordinary(T(value: 2)));")
        .output,
        ["x", "2"]
    );
    rejects(
        "fn identity<T>(value: T) -> T { return value; } let value: T = 1;",
        "unknown type 'T'",
    );
    rejects("struct Box<T> { value: U }", "unknown type 'U'");
}

#[test]
fn type_parameter_and_argument_syntax_rejects_duplicates_empty_lists_and_primitives() {
    for source in [
        "fn bad<T, T>() {}",
        "struct Bad<T, T> {}",
        "enum Bad<T, T> { Empty }",
        "fn bad<>() {}",
        "struct Bad<> {}",
        "enum Bad<> { Empty }",
        "fn bad<number>() {}",
        "struct Bad<string> {}",
        "enum Bad<speed> { Empty }",
        "let value: number<string> = 1;",
        "fn bad<T>(value: T<number>) {}",
        "fn f<T>() {} f::<>();",
        "fn f<T>() {} f::<number>::<bool>();",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn type_parameter_and_argument_count_limits_accept_sixteen() {
    let parameters = (0..16)
        .map(|n| format!("T{n}"))
        .collect::<Vec<_>>()
        .join(",");
    let arguments = vec!["number"; 16].join(",");
    assert_eq!(
        run(&format!(
            "struct Tag<{parameters}> {{}} print(Tag::<{arguments}>());"
        ))
        .output
        .len(),
        1
    );
    rejects(
        &format!("struct Tag<{parameters}, Extra> {{}}"),
        "exceeds 16 type parameters",
    );
    rejects(
        &format!("struct Tag<{parameters}> {{}} Tag::<{arguments}, bool>();"),
        "exceeds 16 type arguments",
    );
}

#[test]
fn trailing_commas_and_comparison_tokens_remain_unambiguous() {
    assert_eq!(
        run("struct Box<T,> { value: T }
        fn identity<T,>(value: T) -> T { return value; }
        print(identity::<number,>(1) < 2); print(identity::<number>(3) > 2);
        let b: Box<number,> = Box::<number,>(value: 4); print(b.value);")
        .output,
        ["true", "true", "4"]
    );
}

#[test]
fn builtins_do_not_accept_type_arguments() {
    for call in [
        "print::<number>(1);",
        "move::<distance>(1m);",
        "len::<number>([1]);",
        "str::<number>(1);",
        "position_x::<number>();",
        "let values = [1]; push::<number>(values, 2);",
    ] {
        assert!(parse(call).is_err(), "{call}");
    }
}

#[test]
fn forward_and_mutually_recursive_generic_functions_preserve_type_environments() {
    assert_eq!(
        run("print(first::<string>(4, \"done\"));
        fn first<T>(n: number, value: T) -> T {
            if n == 0 { return value; } return second::<T>(n - 1, value);
        }
        fn second<U>(n: number, value: U) -> U { return first::<U>(n, value); }")
        .output,
        ["done"]
    );
}

#[test]
fn nested_calls_restore_caller_types_and_evaluate_arguments_in_caller_environment() {
    assert_eq!(
        run(&format!(
            "{OPTION} {ID}
        fn outer<T>(value: T) -> Option<T> {{
            print(identity::<string>(\"inside\"));
            return identity::<Option<T>>(Option::<T>::Some(identity::<T>(value)));
        }}
        print(outer::<distance>(50cm)); print(outer::<bool>(true));
        print(Option::<string>::None);"
        ))
        .output,
        [
            "inside",
            "Option<distance>::Some(0.5m)",
            "inside",
            "Option<boolean>::Some(true)",
            "Option<string>::None"
        ]
    );
}

#[test]
fn generic_constructor_and_function_arguments_run_once_in_source_order() {
    assert_eq!(
        run("struct Pair<A, B> { first: A, second: B }
        fn mark(n: number) -> number { print(n); return n; }
        fn pair<T>(a: T, b: T) -> Pair<T, T> { return Pair::<T, T>(second: b, first: a); }
        print(pair::<number>(mark(1), mark(2)));")
        .output,
        ["1", "2", "Pair<number, number>(first: 1, second: 2)"]
    );
}

#[test]
fn recursive_generic_functions_keep_the_sixty_four_call_boundary() {
    let source = "fn descend<T>(n: number, value: T) -> T {
        if n == 0 { return value; } return descend::<T>(n - 1, value);
    }";
    assert_eq!(
        run(&format!("{source} print(descend::<number>(63, 7));")).output,
        ["7"]
    );
    let program = parse(&format!("{source} print(descend::<number>(64, 7));")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth exceeds 64")
    );
}

#[test]
fn polymorphic_recursion_is_checked_at_runtime_before_type_depth_overflow() {
    let source = "fn grow<T>(n: number) { if n > 0 { grow::<[T]>(n - 1); } }";
    run(&format!("{source} grow::<number>(32);"));
    let program = parse(&format!("{source} grow::<number>(33);")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("aggregate type nesting exceeds 32")
    );
}

#[test]
fn exponential_type_arguments_are_bounded_before_expansion() {
    let source = "struct Pair<A, B> {}
        fn grow<T>(n: number) { if n > 0 { grow::<Pair<T, T>>(n - 1); } }";
    run(&format!("{source} grow::<number>(11);"));
    let program = parse(&format!("{source} grow::<number>(12);")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("generic type expansion exceeds 4096 nodes")
    );
}

#[test]
fn generic_instantiation_count_accepts_512_and_rejects_513() {
    let mut source = "struct Tag<T> {}".to_string();
    for n in 0..512 {
        source.push_str(&format!("struct S{n} {{}} let t{n} = Tag::<S{n}>();"));
    }
    run(&source);
    source.push_str("struct S512 {} let t512 = Tag::<S512>();");
    rejects(&source, "generic type instantiation count exceeds 512");
}

#[test]
fn expanded_fields_and_phantom_arguments_obey_the_aggregate_depth_limit() {
    let source = "struct Box<T> { value: T } struct Tag<T> {}";
    let kind = format!("{}number{}", "[".repeat(31), "]".repeat(31));
    assert!(parse(&format!("{source} fn accept(v: Box<{kind}>) {{}}")).is_ok());
    let deep = format!("[{kind}]");
    rejects(
        &format!("{source} fn accept(v: Box<{deep}>) {{}}"),
        "aggregate type nesting exceeds 32",
    );
    rejects(
        &format!("{source} let tag = Tag::<{deep}>();"),
        "aggregate type nesting exceeds 32",
    );
}

#[test]
fn recursive_templates_are_rejected_even_when_arguments_change_or_pass_through_arrays() {
    for source in [
        "struct Node<T> { next: Node<[T]> }",
        "enum Node<T> { Next([Node<T>]), End }",
        "struct A<T> { next: B<[T]> } enum B<U> { Next(A<U>) }",
        "struct Tag<T> {} struct Loop<T> { next: Tag<Loop<T>> }",
    ] {
        rejects(source, "recursive");
    }
}

#[test]
fn resolving_explicit_type_arguments_consumes_a_deterministic_budget() {
    let program = parse(&format!("{ID} print(identity::<[[number]]>([]));")).unwrap();
    let result = simulate(&program, 100).unwrap();
    assert_eq!(result.output, ["[]"]);
    assert_eq!(result.steps, 7); // print + call + three type nodes + array + return
    assert!(
        simulate(&program, 6)
            .unwrap_err()
            .message
            .contains("step limit")
    );
    let program = parse("struct Tag<T> {} let tag = Tag::<[number]>();").unwrap();
    assert_eq!(simulate(&program, 4).unwrap().steps, 4);
}

#[test]
fn imported_generic_types_functions_and_aliases_share_canonical_identity() {
    let program = parse_with_loader(ModuleSource { name: "main".into(), text: r#"
        import "library" as first; import "library" as second;
        struct Reading { x: distance }
        let reading = Reading(x: 50cm);
        let boxed: first::Box<Reading> = second::wrap::<Reading>(reading);
        print(first::unwrap::<Reading>(boxed).x);
        let optional: first::Option<first::Local> = second::local();
        match optional { second::Option::Some(value) => { print(value.name); }, second::Option::None => {} }
        print(first::identity::<string>("ok"));
        "#.into() }, |_, path| Ok(ModuleSource { name: path.into(), text: r#"
        struct Box<T> { value: T } enum Option<T> { Some(T), None }
        struct Local { name: string }
        fn identity<T>(value: T) -> T { return value; }
        fn wrap<T>(value: T) -> Box<T> { return Box::<T>(value: identity::<T>(value)); }
        fn unwrap<T>(value: Box<T>) -> T { return value.value; }
        fn local() -> Option<Local> { return Option::<Local>::Some(Local(name: "🤖")); }
        "#.into() })).unwrap();
    assert_eq!(
        simulate(&program, 1000).unwrap().output,
        ["0.5m", "🤖", "ok"]
    );
}

#[test]
fn imported_generic_diagnostics_keep_definition_or_argument_source() {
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
            "fn bad<T>(value: T) -> T { return value + value; }"
        )
        .unwrap_err()
        .source
        .as_deref(),
        Some("library")
    );
    let program = compile(
        "import \"library\" as lib; lib::fail::<string>();",
        "fn fail<T>() { let values: [T] = []; pop(values); }",
    )
    .unwrap();
    assert_eq!(
        simulate(&program, 100).unwrap_err().source.as_deref(),
        Some("library")
    );
    let program = compile(
        "import \"library\" as lib; lib::identity::<number>(1 / 0);",
        ID,
    )
    .unwrap();
    assert_eq!(
        simulate(&program, 100).unwrap_err().source.as_deref(),
        Some("main")
    );
}

#[test]
fn generic_example_reuses_definitions_and_handles_missing_data() {
    let result = run(include_str!("../examples/generics.robo"));
    assert_eq!(result.robot.x, 0.5);
    assert_eq!(result.robot.elapsed, 0.5);
    assert_eq!(result.frames.len(), 2);
    assert_eq!(
        &result.output[..6],
        [
            "42",
            "Box<string>(value: \"R-01 🤖\")",
            "Option<number>::Some(3)",
            "Option<string>::Some(\"ready\")",
            "Option<distance>::None",
            "no tasks"
        ]
    );
    assert_eq!(result.output.last().unwrap(), "Box<distance>(value: 0.5m)");
}

#[test]
fn large_written_types_and_field_substitutions_also_obey_the_node_limit() {
    let mut kind = "number".to_string();
    for _ in 0..11 {
        kind = format!("Pair<{kind},{kind}>");
    }
    assert!(parse(&format!("struct Pair<A,B> {{}} fn accept(v: {kind}) {{}}")).is_ok());
    rejects(
        &format!("struct Pair<A,B> {{}} fn accept(v: Pair<{kind},{kind}>) {{}}"),
        "generic type expansion exceeds 4096 nodes",
    );
    rejects(
        &format!(
            "struct Pair<A,B> {{}} struct Double<T> {{ value: Pair<T,T> }} fn accept(v: Double<{kind}>) {{}}"
        ),
        "generic type expansion exceeds 4096 nodes",
    );
}

#[test]
fn same_variant_names_in_nested_generic_matches_keep_the_right_subject() {
    assert_eq!(
        run(
            "enum First<T> { Some(T), None } enum Second<T> { Some(T), None }
        let first = First::<Second<string>>::Some(Second::<string>::Some(\"inside\"));
        match first { First::Some(inner) => {
            match inner { Second::Some(text) => { print(text); }, Second::None => {} }
        }, First::None => {} }"
        )
        .output,
        ["inside"]
    );
}

#[test]
fn generic_aggregate_recursion_returns_values_without_native_stack_overflow() {
    let source = "struct Box<T> { value: T }
        fn descend<T>(n: number, value: T) -> Box<T> {
            if n == 0 { return Box::<T>(value: value); }
            return descend::<T>(n - 1, value);
        }";
    assert_eq!(
        run(&format!("{source} print(descend::<string>(63, \"ok\"));")).output,
        ["Box<string>(value: \"ok\")"]
    );
    let program = parse(&format!("{source} print(descend::<string>(64, \"ok\"));")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth exceeds 64")
    );
}

#[test]
fn function_type_arguments_accept_the_same_depth_as_type_annotations() {
    let kind = format!("{}number{}", "[".repeat(32), "]".repeat(32));
    assert_eq!(
        run(&format!(
            "{ID} let value: {kind} = identity::<{kind}>([]); print(value);"
        ))
        .output,
        ["[]"]
    );
    rejects(
        &format!("{ID} print(identity::<[{kind}]>([]));"),
        "aggregate type nesting exceeds 32",
    );
}
