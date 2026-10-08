use robo_lang::{Simulation, parse, simulate};

const POINT: &str = "struct Point { x: distance, y: distance }";

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}

#[test]
fn named_struct_fields_keep_their_physical_types() {
    let result = run(&format!(
        "{POINT} let p = Point(y: 50cm, x: 1m); print(p); print(p.x); move(p.x); turn(90deg); move(p.y);"
    ));
    assert_eq!(&result.output[..2], ["Point(x: 1m, y: 0.5m)", "1m"]);
    assert_eq!(result.robot.x, 1.0);
    assert_eq!(result.robot.y, 0.5);
}

#[test]
fn struct_values_can_be_passed_returned_and_constructed_before_definitions() {
    let result = run(
        "let p: Point = make(); print(offset(p).x); fn make() -> Point { return Point(x: 1m); } fn offset(p: Point) -> Point { p.x = p.x + 25cm; return p; } struct Point { x: distance }",
    );
    assert_eq!(result.output, ["1.25m"]);
}

#[test]
fn nested_structs_and_arrays_allow_chained_access_and_updates() {
    let result = run(&format!(
        "{POINT} struct Path {{ points: [Point], enabled: bool }} let path = Path(points: [Point(x: 1m, y: 2m)], enabled: true); path.points[0].x = 50cm; path.enabled = false; print(path.points[0].x); print(path.enabled); print(Path(points: [], enabled: true).points);"
    ));
    assert_eq!(result.output, ["0.5m", "false", "[]"]);
}

#[test]
fn empty_structs_have_nominal_identity_and_print() {
    assert_eq!(
        run("struct Empty {} let e = Empty(); print(e); print(e == Empty()); Empty();").output,
        ["Empty()", "true"]
    );
    assert!(parse("struct A {} struct B {} print(A() == B());").is_err());
}

#[test]
fn nominal_structs_with_identical_fields_are_distinct_types() {
    for suffix in [
        "let a = A(x: 1); a = B(x: 1);",
        "fn f(a: A) {} f(B(x: 1));",
        "print(A(x: 1) == B(x: 1));",
    ] {
        assert!(
            parse(&format!(
                "struct A {{ x: number }} struct B {{ x: number }} {suffix}"
            ))
            .is_err()
        );
    }
}

#[test]
fn all_constructor_fields_must_be_present_unique_known_and_typed() {
    for suffix in [
        "let p = Point(x: 1m);",
        "let p = Point(x: 1m, y: 1m, z: 1m);",
        "let p = Point(x: 1m, x: 2m, y: 1m);",
        "let p = Point(x: 1s, y: 1m);",
        "Point(1m, 2m);",
        "Point();",
        "Missing(x: 1);",
    ] {
        assert!(parse(&format!("{POINT} {suffix}")).is_err(), "{suffix}");
    }
}

#[test]
fn fields_and_array_elements_do_not_support_implicit_unit_conversion() {
    for suffix in [
        "let p = Point(x: 1, y: 2m);",
        "let p = Point(x: 1m, y: 2m); p.x = 1;",
        "let a = [1m]; a[0] = 1s;",
        "let a: [distance] = [1];",
    ] {
        assert!(parse(&format!("{POINT} {suffix}")).is_err(), "{suffix}");
    }
}

#[test]
fn definitions_reject_duplicate_fields_unknown_types_and_name_collisions() {
    for source in [
        "struct P { x: number, x: bool }",
        "struct P {} struct P {}",
        "struct P {} fn P() {}",
        "fn P() {} struct P {}",
        "struct number {}",
        "struct bool {}",
        "struct move {}",
        "struct len {}",
        "struct heading {}",
        "struct P { x: Missing }",
        "fn unused(x: [Missing]) {}",
        "let unused: Missing = 1;",
        "struct P { x: void }",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn struct_definitions_are_top_level_and_keyword_is_reserved() {
    for source in [
        "if false { struct P {} }",
        "fn f() { struct P {} }",
        "let struct = 1;",
        "fn struct() {}",
        "struct P { struct: number }",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn recursive_types_are_rejected_even_through_arrays_and_forward_names() {
    for source in [
        "struct Node { next: Node }",
        "struct Node { children: [Node] }",
        "struct A { b: B } struct B { a: A }",
    ] {
        assert!(
            parse(source)
                .unwrap_err()
                .message
                .contains("recursive struct type")
        );
    }
}

#[test]
fn homogeneous_arrays_allow_dynamic_lengths_and_multidimensional_values() {
    let result = run(
        "let a = [1, 2, 3,]; print(a[1] + 4); print(len(a)); a = [7]; print(a); let rows = [[1, 2], [3]]; rows[1] = [4, 5]; rows[0][1] = 9; print(rows); print(rows[1][1]);",
    );
    assert_eq!(result.output, ["6", "3", "[7]", "[[1, 9], [4, 5]]", "5"]);
}

#[test]
fn arrays_infer_units_and_booleans_and_preserve_arithmetic_precedence() {
    let result = run(
        "let a = [25cm, 1m]; let flags = [true, false]; print(-a[0] + a[1] * 2); print(!flags[1] && flags[0]); print(([3, 4])[1] * 2); print(len([1, 2]) + 3);",
    );
    assert_eq!(result.output, ["1.75m", "true", "8", "5"]);
}

#[test]
fn explicit_types_contextualize_empty_arrays_in_bindings_calls_returns_and_fields() {
    let result = run(
        "struct Group { members: [[number]] } fn empty() -> [number] { return []; } fn count(a: [number]) -> number { return len(a); } let a: [number] = []; a = []; let rows: [[number]] = [[], [1]]; rows[1] = []; print(a); print(empty()); print(count([])); print(len([])); print(Group(members: []).members); print(rows);",
    );
    assert_eq!(result.output, ["[]", "[]", "0", "0", "[]", "[[], []]"]);
    assert!(
        parse("let a = [];")
            .unwrap_err()
            .message
            .contains("cannot infer empty array type")
    );
}

#[test]
fn explicit_annotations_check_scalars_structs_and_nested_arrays() {
    assert_eq!(run(&format!("{POINT} let n: number = 1; let p: Point = Point(x: 0m, y: 1m); let a: [[bool]] = [[true], []]; print(n); print(p.y); print(a);" )).output, ["1", "1m", "[[true], []]"]);
    for source in [
        "let n: bool = 1;",
        "let a: [number] = [true];",
        "let a: [[number]] = [1];",
        "let a: number = [1];",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn arrays_support_deep_equality_with_strict_element_types() {
    assert_eq!(run(&format!("{POINT} print([1, 2] == [1, 2]); print([1] != [1, 2]); let a: [number] = []; print(a == []); print([Point(x: 1m, y: 2m)] == [Point(y: 2m, x: 1m)]); print([[true]] == [[false]]);")).output, ["true", "true", "true", "true", "false"]);
    assert!(parse("print([1m] == [1s]);").is_err());
}

#[test]
fn malformed_or_mixed_data_expressions_are_rejected() {
    for source in [
        "let a = [1, true];",
        "let a = [1m, 1s];",
        "let a = [1, [1]];",
        "let a = [1 2];",
        "let a = [1;",
        "let a: [] = [];",
        "struct P { x number }",
        "struct P { x: number y: number }",
        "struct P { x: number } P(x: 1, 2);",
        "struct P { x: number } P(x:);",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn only_arrays_can_be_indexed_and_indices_are_unitless_numbers() {
    for source in [
        "let x = 1; print(x[0]);",
        "print([1][true]);",
        "print([1][1m]);",
        "let a = [1]; a[false] = 2;",
        "let n = 1; n[0] = 2;",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn len_requires_exactly_one_array_and_cannot_be_redefined() {
    for source in [
        "len();",
        "len([1], [2]);",
        "len(1);",
        "len(true);",
        "fn len() {}",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
    assert_eq!(
        run("let len = 3; print(len); print(len([1, 2]));").output,
        ["3", "2"]
    );
}

#[test]
fn field_access_and_updates_require_existing_struct_fields() {
    for suffix in [
        "let p = Point(x: 1m, y: 2m); print(p.z);",
        "let p = Point(x: 1m, y: 2m); p.z = 1m;",
        "let n = 1; print(n.x);",
        "let a = [1]; a.x = 2;",
        "missing.x = 1;",
    ] {
        assert!(parse(&format!("{POINT} {suffix}")).is_err(), "{suffix}");
    }
}

#[test]
fn fractional_negative_huge_and_out_of_range_indices_fail_at_runtime() {
    for index in ["-1", "0.5", "1", "1e100", "1 / 0"] {
        for operation in [format!("print(a[{index}]);"), format!("a[{index}] = 2;")] {
            let program = parse(&format!("let a = [1]; {operation}")).unwrap();
            assert!(simulate(&program, 100).is_err(), "accepted {operation}");
        }
    }
    let error = simulate(&parse("let a: [number] = []; print(a[0]);").unwrap(), 100).unwrap_err();
    assert_eq!(error.message, "cannot index an empty array");
    assert_eq!(run("print([1, 2][-0]);").output, ["1"]);
}

#[test]
fn data_errors_preserve_source_locations() {
    let error = parse("let a = [1];\na[0] = true;").unwrap_err();
    assert_eq!((error.location.line, error.location.column), (2, 8));
    let error = simulate(&parse("let a = [1];\nprint(a[2]);").unwrap(), 100).unwrap_err();
    assert_eq!((error.location.line, error.location.column), (2, 9));
}

#[test]
fn unused_functions_and_unselected_branches_are_data_checked() {
    for suffix in [
        "if false { let p = Point(x: 1s, y: 2m); }",
        "fn unused(a: [Point]) { a[0].missing = 1m; }",
        "while false { let a = [1, true]; }",
    ] {
        assert!(parse(&format!("{POINT} {suffix}")).is_err());
    }
    assert!(parse("if false { print([1][-1]); }").is_ok()); // values checked during execution
}

#[test]
fn copies_and_function_parameters_are_independent_on_nested_updates() {
    let result = run(&format!(
        "{POINT} fn changed(a: [Point]) -> [Point] {{ a[0].x = 9m; return a; }} let a = [Point(x: 1m, y: 2m)]; let b = a; b[0].y = 3m; let c = changed(a); print(a); print(b); print(c);"
    ));
    assert_eq!(
        result.output,
        [
            "[Point(x: 1m, y: 2m)]",
            "[Point(x: 1m, y: 3m)]",
            "[Point(x: 9m, y: 2m)]"
        ]
    );
}

#[test]
fn sibling_rows_and_struct_fields_do_not_alias_after_copy() {
    let result = run(
        "struct Pair { a: [number], b: [number] } let row = [1, 2]; let matrix = [row, row]; matrix[0][0] = 7; let pair = Pair(a: row, b: row); pair.a[1] = 9; print(matrix); print(pair); print(row);",
    );
    assert_eq!(
        result.output,
        ["[[7, 2], [1, 2]]", "Pair(a: [1, 9], b: [1, 2])", "[1, 2]"]
    );
}

#[test]
fn replacing_nested_arrays_recomputes_logical_size_and_preserves_copies() {
    let result = run(
        "let a = [[1], [2]]; let b = a; a[0] = [3, 4, 5]; a[1] = []; print(a); print(b); print(a == [[3, 4, 5], []]);",
    );
    assert_eq!(result.output, ["[[3, 4, 5], []]", "[[1], [2]]", "true"]);
}

#[test]
fn constructors_arrays_and_assignment_indices_evaluate_once_left_to_right() {
    let result = run(
        "struct Pair { a: number, b: number } fn effect(n: number) -> number { print(n); return n; } let p = Pair(b: effect(2), a: effect(1)); let a = [effect(3), effect(4)]; a[effect(0)] = effect(5); print(p); print(a);",
    );
    assert_eq!(
        result.output,
        ["2", "1", "3", "4", "0", "5", "Pair(a: 1, b: 2)", "[5, 4]"]
    );
}

#[test]
fn assignment_validates_target_before_executing_the_right_hand_side() {
    let program =
        parse("fn fail() -> number { return 1 / 0; } let a = [1]; a[2] = fail();").unwrap();
    assert!(
        simulate(&program, 100)
            .unwrap_err()
            .message
            .contains("array index")
    );
}

#[test]
fn nested_assignment_indices_evaluate_in_path_order() {
    let result = run(
        "fn index(n: number) -> number { print(n); return n; } let a = [[1, 2]]; a[index(0)][index(1)] = index(5); print(a);",
    );
    assert_eq!(result.output, ["0", "1", "5", "[[1, 5]]"]);
}

#[test]
fn data_operations_respect_short_circuiting_loop_scope_and_returns() {
    let result = run(
        "fn first(a: [number]) -> number { while true { return a[0]; } return 0; } let a = [1]; repeat 2 { let a = [2]; print(first(a)); } print(first(a)); print(false && a[-1] == 0); print(true || a[-1] == 0);",
    );
    assert_eq!(result.output, ["2", "2", "1", "false", "true"]);
}

#[test]
fn construction_printing_equality_and_updates_consume_budget() {
    for source in [
        "let a = [1, 2, 3];",
        "struct S { a: number, b: number } let s = S(a: 1, b: 2);",
        "let a = [1, 2, 3]; print(a);",
        "let a = [1, 2, 3]; print(a == a);",
        "let a = [1, 2, 3]; a[0] = 4;",
    ] {
        let program = parse(source).unwrap();
        let result = simulate(&program, 100).unwrap();
        assert!(result.steps > 1);
        assert_eq!(
            simulate(&program, result.steps).unwrap().steps,
            result.steps
        );
        assert!(simulate(&program, result.steps - 1).is_err(), "{source}");
    }
    assert_eq!(run("let a = [1, 2, 3];").steps, 5);
    assert_eq!(run("let a = [1, 2, 3]; print(a);").steps, 9);
}

#[test]
fn struct_field_limit_accepts_64_and_rejects_65() {
    let fields = (0..64)
        .map(|i| format!("f{i}: number"))
        .collect::<Vec<_>>()
        .join(",");
    let values = (0..64)
        .map(|i| format!("f{i}: {i}"))
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(
        run(&format!("struct S {{{fields}}} print(S({values}).f63);")).output,
        ["63"]
    );
    assert!(
        parse(&format!("struct S {{{fields}, extra: number}}"))
            .unwrap_err()
            .message
            .contains("64 fields")
    );
    assert!(
        parse(&format!("struct S {{{fields}}} S({values}, extra: 0);"))
            .unwrap_err()
            .message
            .contains("64 fields")
    );
}

#[test]
fn aggregate_nesting_is_bounded_for_annotations_inference_and_struct_graphs() {
    let allowed_type = format!("{}number{}", "[".repeat(32), "]".repeat(32));
    let value = format!("{}1{}", "[".repeat(32), "]".repeat(32));
    assert!(parse(&format!("let a: {allowed_type} = {value};")).is_ok());
    let excessive = format!("{}1{}", "[".repeat(33), "]".repeat(33));
    assert!(
        parse(&format!("let a = {excessive};"))
            .unwrap_err()
            .message
            .contains("32")
    );
    let mut graph = String::from("struct S0 {}");
    for i in 1..32 {
        graph.push_str(&format!("struct S{i} {{ a: S{}, b: S{} }}", i - 1, i - 1));
    }
    assert!(parse(&graph).is_ok());
    graph.push_str("struct S32 { a: S31 }");
    assert!(parse(&graph).unwrap_err().message.contains("32"));
}

#[test]
fn forward_type_chains_fail_cleanly_before_recursing_too_deeply() {
    let mut source = String::new();
    for i in 0..1000 {
        source.push_str(&format!("struct S{i} {{ next: S{} }}", i + 1));
    }
    source.push_str("struct S1000 {}");
    assert!(parse(&source).unwrap_err().message.contains("32"));
}

#[test]
fn array_literal_limit_accepts_10000_and_rejects_10001_elements() {
    let values = vec!["1"; 10_000].join(",");
    assert_eq!(run(&format!("print(len([{values}]));")).output, ["10000"]);
    assert!(
        parse(&format!("let a = [{values}, 1];"))
            .unwrap_err()
            .message
            .contains("10000 elements")
    );
}

#[test]
fn shared_values_cannot_evade_logical_aggregate_size_limit() {
    let values = vec!["1"; 10_000].join(",");
    let repeated = ["row"; 10].join(",");
    let program = parse(&format!("let row = [{values}]; let huge = [{repeated}];")).unwrap();
    assert_eq!(
        simulate(&program, 1_000_000).unwrap_err().message,
        "aggregate value exceeds 100000 cells"
    );
    let program = parse(&format!("let row = [{values}]; let a: [[number]] = [[],[],[],[],[],[],[],[],[],[]]; let i = 0; while i < 10 {{ a[i] = row; i = i + 1; }}")).unwrap();
    assert_eq!(
        simulate(&program, 1_000_000).unwrap_err().message,
        "aggregate value exceeds 100000 cells"
    );
}

#[test]
fn record_field_sharing_also_counts_toward_aggregate_limit() {
    let values = vec!["1"; 10_000].join(",");
    let fields = (0..10)
        .map(|i| format!("f{i}: [number]"))
        .collect::<Vec<_>>()
        .join(",");
    let arguments = (0..10)
        .map(|i| format!("f{i}: row"))
        .collect::<Vec<_>>()
        .join(",");
    let program = parse(&format!(
        "struct S {{{fields}}} let row = [{values}]; let s = S({arguments});"
    ))
    .unwrap();
    assert_eq!(
        simulate(&program, 1_000_000).unwrap_err().message,
        "aggregate value exceeds 100000 cells"
    );
}

#[test]
fn route_sample_uses_data_and_returns_to_origin() {
    let result = run(include_str!("../examples/route.robo"));
    assert_eq!(result.robot.x, 0.0);
    assert_eq!(result.robot.y, 0.0);
    assert_eq!(result.robot.heading, 0.0);
    assert_eq!(result.robot.elapsed, 8.0);
    assert_eq!(result.output.last().unwrap(), "Data-driven route complete!");
    assert!(
        result
            .output
            .iter()
            .any(|line| line == "Point(x: 0m, y: 1m)")
    );
}
