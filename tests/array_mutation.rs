use robo_lang::{Obstacle, Simulation, World, parse, simulate, simulate_in_world};

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}

#[test]
fn history_example_collects_samples_and_retraces_only_completed_moves() {
    let program = parse(include_str!("../examples/history.robo")).unwrap();
    let result = simulate(&program, 1000).unwrap();
    assert_eq!(result.robot.x, 0.0);
    assert_eq!(result.robot.elapsed, 4.0);
    assert_eq!(result.frames.len(), 10);
    assert!(
        result
            .output
            .iter()
            .any(|line| line == "R-01 🤖 / 計測数: 5")
    );
    assert!(
        result
            .output
            .iter()
            .any(|line| line == "最新位置: 1m / 時刻: 2s")
    );
    assert_eq!(
        &result.output[result.output.len() - 2..],
        ["保存した履歴: 5", "帰還: 0m"]
    );
    let world = World::new(vec![Obstacle::new(1.0, -1.0, 1.1, 1.0).unwrap()], 10.0).unwrap();
    let result = simulate_in_world(&program, 1000, &world).unwrap();
    assert_eq!(result.robot.x, 0.0);
    assert_eq!(result.robot.elapsed, 2.0);
    assert_eq!(result.frames.len(), 6);
    assert!(
        result
            .output
            .iter()
            .any(|line| line == "最新位置: 0.5m / 時刻: 1s")
    );
    assert_eq!(
        &result.output[result.output.len() - 2..],
        ["保存した履歴: 3", "帰還: 0m"]
    );
}

#[test]
fn push_adds_typed_values_and_pop_returns_the_last_element() {
    let result = run(
        "let values: [distance] = []; push(values, 25cm); push(values, 1m);
        print(values); print(pop(values)); print(pop(values)); print(len(values));",
    );
    assert_eq!(result.output, ["[0.25m, 1m]", "1m", "0.25m", "0"]);
    assert_eq!(
        run(
            r#"let flags: [bool] = []; push(flags, true); print(pop(flags));
        let names: [string] = []; push(names, "🤖日本"); print(pop(names));"#
        )
        .output,
        ["true", "🤖日本"]
    );
}

#[test]
fn empty_nested_array_values_receive_the_element_type() {
    assert_eq!(
        run(
            "let rows: [[distance]] = []; push(rows, []); push(rows[0], 50cm);
        print(pop(rows)); print(rows);"
        )
        .output,
        ["[0.5m]", "[]"]
    );
}

#[test]
fn pop_preserves_record_enum_and_nested_array_types() {
    let result = run("struct P { x: distance } enum E { Travel(P) }
        let events: [E] = []; push(events, E::Travel(P(x: 50cm)));
        match pop(events) { E::Travel(point) => { print(point.x); } }
        let rows = [[1, 2], [3]]; let row: [number] = pop(rows); push(row, 4); print(row); print(rows);");
    assert_eq!(result.output, ["0.5m", "[3, 4]", "[[1, 2]]"]);
    assert!(parse("let values = [1m]; let value: duration = pop(values);").is_err());
}

#[test]
fn mutations_accept_variable_fields_and_nested_array_elements() {
    let result = run("struct History { rows: [[number]] } let history = History(rows: [[1], [2]]);
        push(history.rows[0], 3); push(history.rows, [4]); print(pop(history.rows[1])); print(history);");
    assert_eq!(result.output, ["2", "History(rows: [[1, 3], [], [4]])"]);
    assert_eq!(
        run("let rows = [[1]]; push((rows[0]), 2); print(pop((rows[0])));").output,
        ["2"]
    );
}

#[test]
fn snapshots_parameters_and_returned_elements_keep_value_semantics() {
    let result = run("struct P { values: [number] } enum E { Data([number]) }
        fn changed(values: [number]) -> [number] { push(values, 2); pop(values); push(values, 3); return values; }
        let original = [1]; let copy = original; push(copy, 2);
        let p = P(values: original); let q = p; push(q.values, 4);
        let e = E::Data(original); match e { E::Data(values) => { push(values, 5); } }
        print(original); print(copy); print(p); print(q); print(e); print(changed(original));
        let rows = [original, original]; let removed = pop(rows); push(removed, 6); print(rows); print(removed);");
    assert_eq!(
        result.output,
        [
            "[1]",
            "[1, 2]",
            "P(values: [1])",
            "P(values: [1, 4])",
            "E::Data([1])",
            "[1, 3]",
            "[[1]]",
            "[1, 6]"
        ]
    );
}

#[test]
fn for_keeps_its_initial_sequence_while_the_source_is_grown_or_emptied() {
    assert_eq!(
        run(
            "let values = [1, 2]; for value in values { print(value); push(values, value + 10); }
        print(values); for value in values { pop(values); } print(values);"
        )
        .output,
        ["1", "2", "[1, 2, 11, 12]", "[]"]
    );
}

#[test]
fn target_indices_then_added_value_are_evaluated_once_in_path_order() {
    let result = run("fn row() -> number { print(10); return 0; }
        fn column() -> number { print(20); return 0; }
        fn value() -> number { print(30); return 7; }
        let matrix = [[[1]]]; push(matrix[row()][column()], value());
        print(pop(matrix[row()][column()])); print(matrix);");
    assert_eq!(
        result.output,
        ["10", "20", "30", "10", "20", "7", "[[[1]]]"]
    );
}

#[test]
fn an_invalid_target_index_fails_before_evaluating_the_added_value() {
    let program =
        parse("fn fail() -> number { return 1 / 0; } let rows = [[1]]; push(rows[99], fail());")
            .unwrap();
    let error = simulate(&program, 1000).unwrap_err();
    assert!(error.message.contains("array index"));
    for index in ["-1", "0.5", "1e308"] {
        let program = parse(&format!("let rows = [[1]]; push(rows[{index}], 2);")).unwrap();
        assert!(
            simulate(&program, 1000)
                .unwrap_err()
                .message
                .contains("array index")
        );
    }
}

#[test]
fn nested_mutations_on_the_same_array_preserve_inner_changes() {
    assert_eq!(
        run(
            "let values = [1, 2, 3]; push(values, pop(values)); print(values);
        let rows = [[1, 2], [3, 4]]; push(rows[0], pop(rows[1])); print(rows);"
        )
        .output,
        ["[1, 2, 3]", "[[1, 2, 4], [3]]"]
    );
    assert_eq!(
        run("let rows = [[1, 2], [3, 4]]; let keys = [1, 0];
        push(rows[pop(keys)], pop(rows[pop(keys)])); print(rows); print(keys);")
        .output,
        ["[[1, 2, 4], [3]]", "[]"]
    );
}

#[test]
fn assignment_after_a_pop_uses_the_current_array_and_evaluates_indices_once() {
    assert_eq!(
        run(
            "let values = [1, 2, 3]; values[0] = pop(values); print(values);
        let keys = [0]; values[pop(keys)] = pop(values); print(values); print(keys);"
        )
        .output,
        ["[3, 2]", "[2]", "[]"]
    );
    assert_eq!(
        run("struct P { values: [number], result: number }
        let p = P(values: [1, 2], result: 0); p.result = pop(p.values); print(p);")
        .output,
        ["P(result: 2, values: [1])"]
    );
}

#[test]
fn invalidated_cached_indices_fail_cleanly_in_mutations_and_assignments() {
    for source in [
        "let rows = [[1], [2]]; push(rows[1], len(pop(rows)));",
        "let rows = [[1], [2]]; rows[1] = pop(rows);",
        "let values = [1]; values[0] = pop(values);",
        "let values = [0, 1]; values[pop(values)] = 99;",
    ] {
        let error = simulate(&parse(source).unwrap(), 1000).unwrap_err();
        assert!(error.message.contains("array"), "{error}");
        assert!(error.message.contains("index"), "{error}");
    }
}

#[test]
fn short_circuiting_skips_pop_and_evaluation_order_is_left_to_right() {
    assert_eq!(
        run("let values = [1, 2, 3]; print(pop(values) + pop(values));
        print(false && pop(values) == 1); print(true || pop(values) == 1); print(values);")
        .output,
        ["5", "false", "true", "[1]"]
    );
}

#[test]
fn targets_require_writable_arrays_and_push_has_no_return_value() {
    for source in [
        "push([1], 2);",
        "pop([1]);",
        "fn values() -> [number] { return [1]; } pop(values());",
        "struct P { values: [number] } push(P(values: [1]).values, 2);",
        "let value = 1; push(value, 2);",
        "let value = true; pop(value);",
        "let text = \"x\"; push(text, \"y\");",
        "let values = [1]; print(push(values, 2));",
        "let values = [1]; let value = push(values, 2);",
        "let values = [1]; push(values, true);",
        "let values = [1m]; push(values, 1s);",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn both_builtins_check_arity_and_cannot_be_redefined() {
    for source in [
        "push();",
        "push([1]);",
        "push([1], 2, 3);",
        "pop();",
        "pop([1], 2);",
        "fn push() {}",
        "fn pop() {}",
        "struct push {}",
        "struct pop {}",
        "enum push { A }",
        "enum pop { A }",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    assert_eq!(
        run("let push = [1]; let pop = 2; push(push, pop); print(pop(push));").output,
        ["2"]
    );
}

#[test]
fn unused_functions_and_skipped_branches_still_validate_mutations() {
    for source in [
        "fn unused() { let values = [1m]; push(values, 1s); }",
        "if false { pop([1]); }",
        "for character in \"\" { pop(character); }",
        "let values: [number] = []; if false { push(values, true); }",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    assert!(parse("let values: [number] = []; pop(values);").is_ok());
}

#[test]
fn empty_pop_is_a_runtime_error_at_the_call_location() {
    for suffix in ["pop(values);", "print(pop(values));"] {
        let source = format!("let values: [number] = [];\n{suffix}");
        let error = simulate(&parse(&source).unwrap(), 1000).unwrap_err();
        assert_eq!(error.message, "cannot pop an empty array");
        assert_eq!(error.location.line, 2);
        assert_eq!(
            error.location.column,
            if suffix.starts_with("print") { 7 } else { 1 }
        );
    }
}

#[test]
fn element_count_limit_accepts_ten_thousand_and_rejects_an_extra_push() {
    let source = format!(
        "let values = [{}]; push(values, 1); print(len(values));",
        vec!["0"; 9999].join(",")
    );
    assert_eq!(run(&source).output, ["10000"]);
    let program = parse(&(source + "push(values, 1);")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("10000 elements")
    );
}

#[test]
fn pushes_enforce_both_target_and_ancestor_logical_size_limits() {
    let text = "a".repeat(49_999);
    let program = parse(&format!(
        "let text = \"{text}\"; let values = [text]; push(values, text);"
    ))
    .unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("100000 cells")
    );
    let text = "a".repeat(49_998);
    let program = parse(&format!(
        "struct P {{ values: [string], flag: bool }}
        let text = \"{text}\"; let p = P(values: [text], flag: true); push(p.values, text);"
    ))
    .unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("100000 cells")
    );
    run(&format!(
        "let text = \"{text}\"; let values = [text]; push(values, text);"
    ));
}

#[test]
fn pop_recomputes_cached_sizes_so_space_can_be_reused() {
    let text = "a".repeat(49_998);
    assert_eq!(
        run(&format!(
            "struct P {{ values: [string] }} let text = \"{text}\";
        let p = P(values: [text, text]); pop(p.values); push(p.values, text);
        print(len(p.values)); print(len(pop(p.values))); print(len(p.values));"
        ))
        .output,
        ["2", "49998", "1"]
    );
    let large = "b".repeat(50_000);
    let program = parse(&format!(
        "let a = \"{text}\"; let b = \"{large}\";
        let values = [a, a]; pop(values); push(values, b);"
    ))
    .unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("100000 cells")
    );
}

#[test]
fn mutations_charge_for_array_copies_and_each_containing_record_or_array() {
    for (source, budget) in [
        ("let values = [1, 2, 3]; push(values, 4);", 10),
        ("let values = [1, 2, 3]; pop(values);", 10),
        (
            "struct P { values: [number] } let p = P(values: [1, 2]); push(p.values, 3);",
            12,
        ),
    ] {
        let program = parse(source).unwrap();
        assert_eq!(simulate(&program, budget).unwrap().steps, budget);
        assert!(
            simulate(&program, budget - 1)
                .unwrap_err()
                .message
                .contains("step limit")
        );
    }
    let program =
        parse("let values: [number] = []; while true { push(values, 1); pop(values); }").unwrap();
    assert!(
        simulate(&program, 20)
            .unwrap_err()
            .message
            .contains("step limit")
    );
}

#[test]
fn recursive_array_builders_preserve_the_call_depth_boundary() {
    let definition = "fn build(n: number, values: [number]) -> [number] {
        if n == 0 { return values; } push(values, n); return build(n - 1, values); }";
    assert_eq!(
        run(&format!("{definition} print(len(build(63, [])));")).output,
        ["63"]
    );
    let program = parse(&format!("{definition} build(64, []);")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth exceeds 64")
    );
}

#[test]
fn recursive_push_value_evaluation_keeps_the_call_depth_boundary() {
    let definition = "fn fill(n: number) -> number { let values: [number] = [];
        if n == 0 { return 0; } push(values, fill(n - 1)); return pop(values); }";
    assert_eq!(run(&format!("{definition} print(fill(63));")).output, ["0"]);
    let program = parse(&format!("{definition} fill(64);")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth exceeds 64")
    );
}
