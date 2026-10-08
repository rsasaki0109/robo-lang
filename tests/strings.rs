use robo_lang::{Simulation, parse, simulate};

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}

#[test]
fn text_logging_example_preserves_names_events_and_sensor_units() {
    let result = run(include_str!("../examples/strings.robo"));
    assert_eq!(result.robot.x, 1.5);
    assert_eq!(result.robot.elapsed, 3.0);
    let logs: Vec<_> = result
        .output
        .iter()
        .filter(|line| !line.starts_with("speed(") && !line.starts_with("move("))
        .map(String::as_str)
        .collect();
    assert_eq!(
        logs,
        [
            "開始: R-01 🤖 / 前進",
            "現在位置 / 前進: 1m",
            "開始: R-01 🤖 / 仕上げ",
            "現在位置 / 仕上げ: 1.5m",
            "完了: R-01 🤖",
            "文字数: 6",
            "先頭: R"
        ]
    );
}

#[test]
fn strings_are_typed_values_with_empty_literals_and_whole_value_assignment() {
    let result = run(r#"let name: string = "robot"; let copy = name;
        name = name + "-01"; print(name); print(copy); let empty = ""; print(empty);"#);
    assert_eq!(result.output, ["robot-01", "robot", ""]);
    assert!(parse(r#"let name: string = 1;"#).is_err());
    assert!(parse(r#"let name = "robot"; name = true;"#).is_err());
}

#[test]
fn unicode_and_escapes_survive_variables_and_function_returns() {
    let source = r#"fn echo(value: string) -> string { return value; }
        let text = "🤖日本\n\t\r\0\"\\"; print(echo(text));"#;
    assert_eq!(run(source).output, ["🤖日本\n\t\r\0\"\\"]);
}

#[test]
fn concatenation_preserves_order_and_evaluates_each_operand_once() {
    let result = run(r#"fn first() -> string { print("first"); return "LEFT"; }
        fn second() -> string { print("second"); return "RIGHT"; }
        print(first() + "-" + second()); print("a" + ("b" + "c"));"#);
    assert_eq!(result.output, ["first", "second", "LEFT-RIGHT", "abc"]);
}

#[test]
fn comparison_uses_exact_contents_and_unicode_lexicographic_order() {
    let result = run(r#"print("a" == "a"); print("a" != "b");
        print("a" < "ab"); print("b" > "a"); print("a" <= "a"); print("b" >= "b");
        print("日" < "🤖"); print("é" == "é"); print("" == "");"#);
    assert_eq!(
        result.output,
        [
            "true", "true", "true", "true", "true", "true", "true", "false", "true"
        ]
    );
}

#[test]
fn length_counts_unicode_scalars_and_keeps_array_lengths() {
    let result = run(r#"print(len("🤖日本")); print(len(""));
        print(len("🇯🇵")); print(len("é")); print(len(["a", "日本"])); print(len([]));"#);
    assert_eq!(result.output, ["3", "0", "2", "2", "2", "0"]);
}

#[test]
fn indexing_reads_one_unicode_scalar_and_evaluates_base_then_index_once() {
    let result = run(r#"fn text() -> string { print("base"); return "🤖日本"; }
        fn index() -> number { print("index"); return 1; }
        print(text()[index()]); print("🤖日本"[0]); print("🤖日本"[2]);
        print(["abc", "日本"][1][1]); print(("a" + "b")[1]);"#);
    assert_eq!(
        result.output,
        ["base", "index", "日", "🤖", "本", "本", "b"]
    );
}

#[test]
fn string_index_bounds_are_runtime_errors_with_the_index_location() {
    for index in ["-1", "0.5", "3", "1e308"] {
        let program = parse(&format!("let text = \"🤖日本\";\nprint(text[{index}]);")).unwrap();
        let error = simulate(&program, 1000).unwrap_err();
        assert!(error.message.contains("string index must be an integer"));
        assert_eq!((error.location.line, error.location.column), (2, 12));
    }
    let program = parse(r#"print(""[0]);"#).unwrap();
    assert!(
        simulate(&program, 100)
            .unwrap_err()
            .message
            .contains("empty string")
    );
}

#[test]
fn indexed_strings_are_immutable_but_array_elements_and_record_fields_can_be_replaced() {
    for source in [
        r#"let s = "a"; s[0] = "b";"#,
        r#"let a = ["a"]; a[0][0] = "b";"#,
        r#"struct P { text: string } let p = P(text: "a"); p.text[0] = "b";"#,
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    assert_eq!(
        run(
            r#"struct P { text: string } let p = P(text: "a"); p.text = "b";
        let a: [string] = ["a"]; a[0] = p.text; print(a[0]);"#
        )
        .output,
        ["b"]
    );
}

#[test]
fn explicit_conversion_formats_numbers_units_booleans_and_strings() {
    let result = run(r#"print(str(12)); print(str(true)); print(str(false));
        print(str(100cm)); print(str(250ms)); print(str(-90deg)); print(str(50cm/s));
        print(str("日本")); print("position=" + str(position_x()));"#);
    assert_eq!(
        result.output,
        [
            "12",
            "true",
            "false",
            "1m",
            "0.25s",
            "-90deg",
            "0.5m/s",
            "日本",
            "position=0m"
        ]
    );
}

#[test]
fn conversion_requires_one_scalar_and_cannot_be_redefined() {
    for source in [
        "str();",
        "str(1, 2);",
        "str([1]);",
        "struct P {} str(P());",
        "enum E { A } str(E::A);",
        "fn f() {} str(f());",
        "fn str() {}",
        "struct str {}",
        "enum str { A }",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    assert_eq!(
        run(r#"let str = "name"; print(str); print(str(2));"#).output,
        ["name", "2"]
    );
}

#[test]
fn string_operations_reject_implicit_conversion_and_incompatible_operators() {
    for expression in [
        r#""1" + 1"#,
        r#"1 + "1""#,
        r#""1" == 1"#,
        r#""a" < true"#,
        r#""a" - "b""#,
        r#""a" * 2"#,
        r#""a" / "b""#,
        r#"-"a""#,
        r#"+"a""#,
        r#"!"a""#,
        r#""a" && true"#,
    ] {
        assert!(
            parse(&format!("print({expression});")).is_err(),
            "{expression}"
        );
    }
}

#[test]
fn strings_are_not_robot_units_conditions_counters_or_indices() {
    for source in [
        r#"move("1m");"#,
        r#"wait("1");"#,
        r#"speed("1");"#,
        r#"turn("90");"#,
        r#"if "true" {}"#,
        r#"while "false" {}"#,
        r#"repeat "2" {}"#,
        r#"print("abc"[1m]);"#,
        r#"print("abc"[true]);"#,
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn strings_work_in_records_enums_arrays_and_typed_functions() {
    let result = run(
        r#"struct Task { name: string } enum Message { Text(string) }
        fn label(task: Task) -> string { return "task:" + task.name; }
        let tasks = [Task(name: "前進")]; let message = Message::Text(label(tasks[0]));
        match message { Message::Text(value) => { print(value); } }
        let lines: [string] = []; lines = ["one", "two"]; print(lines[1]);"#,
    );
    assert_eq!(result.output, ["task:前進", "two"]);
    assert!(parse(r#"fn f(x: string) {} f(1);"#).is_err());
    assert!(parse(r#"fn f() -> string { return 1m; }"#).is_err());
    assert!(parse(r#"let values = ["a", 1];"#).is_err());
}

#[test]
fn aggregate_display_quotes_strings_while_scalar_prints_keep_raw_text() {
    let result = run(r#"struct P { text: string } enum E { Text(string) }
        print(["a\nb", "🤖"]); print(P(text: "x\"y")); print(E::Text("label"));
        print("a\nb");"#);
    assert_eq!(
        result.output,
        [
            "[\"a\\nb\", \"🤖\"]",
            "P(text: \"x\\\"y\")",
            "E::Text(\"label\")",
            "a\nb"
        ]
    );
}

#[test]
fn copies_and_pattern_bindings_preserve_string_value_semantics() {
    let result = run(r#"struct P { label: string } enum E { Text(string) }
        let original = P(label: "robot"); let changed = original; changed.label = changed.label + "!";
        let value = E::Text(original.label); let copy = value;
        match copy { E::Text(text) => { text = text + "?"; copy = E::Text(text); } }
        print(original.label); print(changed.label); print(value); print(copy);
        print([original.label] == ["robot"]);"#);
    assert_eq!(
        result.output,
        [
            "robot",
            "robot!",
            "E::Text(\"robot\")",
            "E::Text(\"robot?\")",
            "true"
        ]
    );
}

#[test]
fn short_circuiting_skips_effectful_string_calls_and_unselected_overflows() {
    let result = run(r#"fn effect() -> string { print("effect"); return "x"; }
        print(false && effect() == "x"); print(true || effect() == "x");"#);
    assert_eq!(result.output, ["false", "true"]);
    let text = "x".repeat(40_000);
    run(&format!("let s = \"{text}\"; if false {{ print(s + s); }}"));
}

#[test]
fn string_errors_are_checked_even_in_unused_functions_and_unselected_branches() {
    for source in [
        r#"fn unused() -> string { return "x" + 1; }"#,
        r#"if false { let s: string = true; }"#,
        r#"enum E { A, B } match E::A { E::A => {}, E::B => { print("x" + 1m); } }"#,
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn primitive_type_names_and_builtin_names_cannot_be_type_definitions() {
    for source in [
        "struct string {}",
        "enum string { A }",
        "struct str {}",
        "enum str { A }",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn literal_size_limit_counts_decoded_utf8_bytes_and_accepts_the_boundary() {
    let ascii = "a".repeat(65_536);
    assert_eq!(run(&format!("print(len(\"{ascii}\"));")).output, ["65536"]);
    let emoji = "🤖".repeat(16_384);
    assert_eq!(run(&format!("print(len(\"{emoji}\"));")).output, ["16384"]);
    for text in [format!("{ascii}a"), format!("{emoji}🤖")] {
        assert!(
            parse(&format!("let text = \"{text}\";"))
                .unwrap_err()
                .message
                .contains("65536 UTF-8 bytes")
        );
    }
    assert_eq!(
        run(&format!("print(len(\"{}\"));", "\\n".repeat(65_536))).output,
        ["65536"]
    );
}

#[test]
fn concatenation_checks_size_before_allocating_an_oversized_value() {
    assert_eq!(
        run(r#"let s = "a"; repeat 16 { s = s + s; } print(len(s));"#).output,
        ["65536"]
    );
    assert_eq!(
        run(r#"let s = "🤖"; repeat 14 { s = s + s; } print(len(s));"#).output,
        ["16384"]
    );
    let program = parse(r#"let s = "a"; repeat 17 { s = s + s; }"#).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("65536 UTF-8 bytes")
    );
}

#[test]
fn aggregate_limits_count_shared_string_bytes_in_every_occurrence() {
    let text = "🤖".repeat(12_500); // 50000 UTF-8 bytes; 12500 Unicode scalars.
    for suffix in [
        "let value = [s, s];",
        "struct P { a: string, b: string } let value = P(a: s, b: s);",
        "enum E { Pair(string, string) } let value = E::Pair(s, s);",
        "let values = [s, \"\"]; values[1] = s;",
    ] {
        let program = parse(&format!("let s = \"{text}\"; {suffix}")).unwrap();
        assert!(
            simulate(&program, 100_000)
                .unwrap_err()
                .message
                .contains("100000 cells")
        );
    }
    let allowed = "a".repeat(49_999);
    run(&format!(
        "let s = \"{allowed}\"; let values = [s, \"{}\"];",
        "a".repeat(49_998)
    ));
}

#[test]
fn long_prints_comparisons_concatenation_and_character_scans_consume_budget() {
    let text = "a".repeat(1000);
    for source in [
        format!("print(\"{text}\");"),
        format!("print(\"{text}\" == \"{text}\");"),
        format!("let s = \"{text}\" + \"{text}\";"),
        format!("print(\"{text}\"[999]);"),
    ] {
        assert!(
            simulate(&parse(&source).unwrap(), 5)
                .unwrap_err()
                .message
                .contains("step limit")
        );
    }
    let program = parse(r#"let s = ""; repeat 100 { s = s + ""; }"#).unwrap();
    assert!(
        simulate(&program, 20)
            .unwrap_err()
            .message
            .contains("step limit")
    );
}

#[test]
fn recursive_string_functions_keep_the_call_depth_boundary() {
    let definition =
        r#"fn fill(n: number) -> string { if n == 0 { return ""; } return "a" + fill(n - 1); }"#;
    assert_eq!(
        run(&format!("{definition} print(fill(63));")).output,
        ["a".repeat(63)]
    );
    let program = parse(&format!("{definition} print(fill(64));")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth")
    );
}
