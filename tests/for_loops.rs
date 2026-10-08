use robo_lang::{Obstacle, Simulation, World, parse, simulate, simulate_in_world};

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}

#[test]
fn iterable_task_example_completes_and_can_stop_before_an_obstacle() {
    let program = parse(include_str!("../examples/tasks.robo")).unwrap();
    let result = simulate(&program, 1000).unwrap();
    assert_eq!(result.robot.x, 1.5);
    assert_eq!(result.robot.elapsed, 3.5);
    assert!(result.output.iter().any(|line| line == "点検A: 0.5m"));
    assert_eq!(result.output.last().unwrap(), "点検完了");
    assert_eq!(result.frames.len(), 5); // initial, speed, move, wait, move.
    let world = World::new(vec![Obstacle::new(1.0, -1.0, 1.1, 1.0).unwrap()], 10.0).unwrap();
    let blocked = simulate_in_world(&program, 1000, &world).unwrap();
    assert_eq!(blocked.robot.x, 0.5);
    assert_eq!(blocked.robot.elapsed, 1.5);
    assert_eq!(
        blocked.output.last().unwrap(),
        "停止: 点検B の経路に障害物があります"
    );
}

#[test]
fn arrays_iterate_in_order_with_inferred_element_types() {
    let result =
        run("let total = 0m; for step in [25cm, 50cm, 1m] { total = total + step; } print(total);");
    assert_eq!(result.output, ["1.75m"]);
    assert_eq!(
        run("for value in [true, false] { print(!value); }").output,
        ["false", "true"]
    );
    assert_eq!(
        run("for row in [[1, 2], [3]] { for value in row { print(value); } }").output,
        ["1", "2", "3"]
    );
}

#[test]
fn unicode_text_iterates_scalars_in_one_pass_including_escapes() {
    assert_eq!(
        run(r#"for character in "🤖日本é🇯🇵\n\0" { print(character); }"#).output,
        ["🤖", "日", "本", "e", "́", "🇯", "🇵", "\n", "\0"]
    );
    assert_eq!(
        run(r#"for character in "ab" + "🤖" { print(len(character)); }"#).output,
        ["1", "1", "1"]
    );
}

#[test]
fn typed_empty_arrays_and_empty_text_skip_execution() {
    let result = run(
        r#"let values: [distance] = []; for value in values { move(value); print(1 / 0); }
        for character in "" { print(1 / 0); }"#,
    );
    assert!(result.output.is_empty());
    assert_eq!(result.steps, 4); // let, empty array construction, two for statements.
    assert!(
        parse("for value in [] {}")
            .unwrap_err()
            .message
            .contains("empty array")
    );
}

#[test]
fn source_is_evaluated_once_before_creating_the_binding() {
    let result = run("fn values() -> [number] { print(99); return [1, 2, 3]; }
        let value = [4, 5]; for value in value { print(value); }
        for item in values() { print(item); } print(value);");
    assert_eq!(result.output, ["4", "5", "99", "1", "2", "3", "[4, 5]"]);
    assert_eq!(
        run(r#"fn text() -> string { print("source"); return "ab"; }
        for character in text() { print(character); }"#)
        .output,
        ["source", "a", "b"]
    );
}

#[test]
fn source_mutation_and_reassignment_do_not_change_the_initial_sequence() {
    assert_eq!(
        run(
            "let values = [1, 2, 3]; for value in values { print(value); values[1] = 99; }
        print(values); for value in values { print(value); values = []; } print(values);"
        )
        .output,
        ["1", "2", "3", "[1, 99, 3]", "1", "99", "3", "[]"]
    );
    assert_eq!(
        run(
            r#"let text = "ab🤖"; for character in text { print(character); text = ""; }
        print(text);"#
        )
        .output,
        ["a", "b", "🤖", ""]
    );
}

#[test]
fn element_copies_do_not_mutate_nested_records_arrays_or_enum_payloads() {
    let result = run("struct Point { x: distance } enum Event { Route([Point]) }
        let points = [Point(x: 1m), Point(x: 2m)];
        for point in points { point.x = 0m; }
        let rows = [[1, 2]]; for row in rows { row[0] = 99; }
        let events = [Event::Route(points)];
        for event in events { match event { Event::Route(route) => { route[0].x = 3m; event = Event::Route(route); } } }
        print(points[0].x); print(rows); print(events);");
    assert_eq!(
        result.output,
        [
            "1m",
            "[[1, 2]]",
            "[Event::Route([Point(x: 1m), Point(x: 2m)])]"
        ]
    );
}

#[test]
fn each_iteration_has_a_fresh_scope_and_preserves_outer_bindings() {
    let result = run("let value = 99; let sum = 0; for value in [1, 2, 3] {
        let local = value; value = value + 10; sum = sum + local; print(value); }
        print(value); print(sum);");
    assert_eq!(result.output, ["11", "12", "13", "99", "6"]);
    assert_eq!(
        run("for value in [1, 2] { if true { let value = true; print(value); } print(value); }")
            .output,
        ["true", "1", "true", "2"]
    );
    for source in [
        "for value in [1] {} print(value);",
        "for value in [1] { let local = 1; } print(local);",
        "for value in [1] { let value = 2; }",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn continue_advances_and_break_stops_without_running_later_iterations() {
    assert_eq!(
        run("for value in [1, 2, 3, 4, 5] {
        if value == 2 { continue; } if value == 4 { break; } print(value); }")
        .output,
        ["1", "3"]
    );
    assert_eq!(
        run(
            r#"for character in "ab🤖c" { if character == "b" { continue; }
        if character == "c" { break; } print(character); }"#
        )
        .output,
        ["a", "🤖"]
    );
}

#[test]
fn nested_loops_apply_control_to_the_nearest_loop_of_each_kind() {
    for inner in ["for inner in [1, 2]", "repeat 2", "while true"] {
        assert_eq!(
            run(&format!(
                "for outer in [1, 2] {{ {inner} {{ print(outer); break; }} print(9); }}"
            ))
            .output,
            ["1", "9", "2", "9"]
        );
    }
    for outer in ["repeat 2", "let n = 0; while n < 2"] {
        let update = if outer.starts_with("let") {
            "n = n + 1;"
        } else {
            ""
        };
        assert_eq!(run(&format!("{outer} {{ {update} for inner in [1, 2] {{ if inner == 1 {{ continue; }} print(inner); }} print(9); }}")).output,
            ["2", "9", "2", "9"]);
    }
    assert_eq!(
        run("for value in [1, 2] { for value in [3, 4] { continue; } print(value); }").output,
        ["1", "2"]
    );
}

#[test]
fn match_control_and_returns_restore_all_iteration_scopes() {
    let result = run("enum Event { Skip, Move(distance), Stop }
        for event in [Event::Skip, Event::Move(50cm), Event::Stop, Event::Move(2m)] {
            match event { Event::Skip => { continue; }, Event::Move(d) => { move(d); }, Event::Stop => { break; } }
        }
        fn find(values: [number]) -> number { for value in values { if value > 2 { return value; } } return 0; }
        fn stop() { for character in \"ab\" { return; } print(99); }
        let value = 99; print(find([1, 3, 4])); print(find([])); stop(); print(value);");
    assert_eq!(result.robot.x, 0.5);
    assert_eq!(&result.output[1..], ["3", "0", "99"]);
}

#[test]
fn return_analysis_requires_a_fallback_even_for_nonempty_literals() {
    for source in [
        "fn f() -> number { for value in [1] { return value; } }",
        "fn f() -> string { for character in \"a\" { return character; } }",
    ] {
        assert!(parse(source).unwrap_err().message.contains("return"));
    }
    assert_eq!(
        run("fn f() -> number { for value in [1] { return value; } return 0; } print(f());").output,
        ["1"]
    );
}

#[test]
fn loop_control_cannot_cross_function_boundaries() {
    for source in [
        "fn stop() { break; } for value in [1] { stop(); }",
        "fn skip() { continue; } for value in [1] { skip(); }",
    ] {
        assert!(parse(source).unwrap_err().message.contains("same function"));
    }
    assert_eq!(run("fn stop() { for value in [1] { break; } } for value in [1, 2] { stop(); print(value); }").output, ["1", "2"]);
}

#[test]
fn sources_must_be_iterable_and_binders_keep_their_element_type() {
    for expression in [
        "1",
        "true",
        "1m",
        "position_x()",
        "Point(x: 1m)",
        "Event::Idle",
    ] {
        let source = format!(
            "struct Point {{ x: distance }} enum Event {{ Idle }} fn empty() {{}} for value in {expression} {{}}"
        );
        assert!(
            parse(&source)
                .unwrap_err()
                .message
                .contains("for requires an array or string"),
            "{source}"
        );
    }
    assert!(parse("fn empty() {} for value in empty() {}").is_err());
    for source in [
        "for value in [1m] { wait(value); }",
        "for value in [true] { value = 1; }",
        "for character in \"ab\" { character = true; }",
        "for value in [1, true] {}",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn skipped_bodies_unused_functions_and_unreachable_statements_are_checked() {
    for source in [
        "let values: [number] = []; for value in values { print(missing); }",
        "for character in \"\" { move(character); }",
        "fn unused() { for value in [1m] { wait(value); } }",
        "for value in [1] { break; print(missing); }",
        "if false { for value in 1 {} }",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn for_and_in_are_reserved_across_identifier_positions() {
    for keyword in ["for", "in"] {
        for source in [
            format!("let {keyword} = 1;"),
            format!("fn {keyword}() {{}}"),
            format!("fn f({keyword}: number) {{}}"),
            format!("struct {keyword} {{}}"),
            format!("struct P {{ {keyword}: number }}"),
            format!("enum E {{ {keyword} }}"),
            format!("import \"a\" as {keyword};"),
            format!("for {keyword} in [1] {{}}"),
            format!("enum E {{ V(number) }} match E::V(1) {{ E::V({keyword}) => {{}} }}"),
        ] {
            assert!(
                parse(&source)
                    .unwrap_err()
                    .message
                    .contains("reserved keyword"),
                "{source}"
            );
        }
    }
}

#[test]
fn malformed_syntax_fails_at_the_expected_token() {
    for source in [
        "for {}",
        "for value [1] {}",
        "for value in {}",
        "for value in [1] print(value);",
        "for value in [1] {",
        "for value in [1] {};",
        "for value: number in [1] {}",
        "for a, b in [1] {}",
        "in;",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    let error = parse("// header\nfor value [1] {}").unwrap_err();
    assert_eq!(error.message, "expected 'in'");
    assert_eq!((error.location.line, error.location.column), (2, 11));
}

#[test]
fn iterable_and_body_errors_keep_their_source_locations() {
    let error = parse("// header\nfor value in 1 {}").unwrap_err();
    assert_eq!((error.location.line, error.location.column), (2, 14));
    let program = parse("// header\nfor value in [1, 2] {\n print(1 / 0);\n}").unwrap();
    let error = simulate(&program, 100).unwrap_err();
    assert_eq!(error.location.line, 3);
    let program = parse("// header\nfor character in \"abc\" {}").unwrap();
    let error = simulate(&program, 2).unwrap_err();
    assert_eq!((error.location.line, error.location.column), (2, 1));
}

#[test]
fn each_iteration_consumes_budget_even_with_an_empty_body() {
    let program = parse("for value in [1, 2, 3] {}").unwrap();
    assert_eq!(simulate(&program, 8).unwrap().steps, 8); // for + array + three elements + three iterations.
    assert!(
        simulate(&program, 7)
            .unwrap_err()
            .message
            .contains("step limit")
    );
    let program = parse("for character in \"abc\" {}").unwrap();
    assert_eq!(simulate(&program, 4).unwrap().steps, 4);
    assert!(
        simulate(&program, 3)
            .unwrap_err()
            .message
            .contains("step limit")
    );
    let program = parse("for value in [1, 2, 3] { continue; }").unwrap();
    assert_eq!(simulate(&program, 11).unwrap().steps, 11);
    assert!(simulate(&program, 10).is_err());
}

#[test]
fn unicode_iteration_cost_is_linear_and_does_not_materialize_an_array() {
    let text = "🤖".repeat(16_384);
    let program = parse(&format!("for character in \"{text}\" {{}}")).unwrap();
    assert_eq!(simulate(&program, 16_385).unwrap().steps, 16_385);
    assert!(simulate(&program, 16_384).is_err());
    let ascii = "a".repeat(65_536);
    let program = parse(&format!("for character in \"{ascii}\" {{ break; }}")).unwrap();
    assert_eq!(simulate(&program, 3).unwrap().steps, 3);
}

#[test]
fn nested_for_loops_preserve_parser_and_execution_depth_limits() {
    let allowed = format!("{}{}", "for value in [1] {".repeat(64), "}".repeat(64));
    assert!(simulate(&parse(&allowed).unwrap(), 1000).is_ok());
    let excessive = format!("{}{}", "for value in [1] {".repeat(65), "}".repeat(65));
    assert!(
        parse(&excessive)
            .unwrap_err()
            .message
            .contains("block nesting exceeds 64")
    );
    let source = format!(
        "fn f() {{ {} f(); {} }} f();",
        "for value in [1] {".repeat(60),
        "}".repeat(60)
    );
    assert!(
        simulate(&parse(&source).unwrap(), 100_000)
            .unwrap_err()
            .message
            .contains("execution nesting exceeds 256")
    );
}

#[test]
fn recursive_calls_through_for_keep_the_call_depth_boundary() {
    let definition = "fn f(n: number) -> number { if n == 0 { return 0; } for value in [n] { return f(value - 1); } return 0; }";
    assert_eq!(run(&format!("{definition} print(f(63));")).output, ["0"]);
    let program = parse(&format!("{definition} print(f(64));")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth exceeds 64")
    );
}
