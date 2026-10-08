use robo_lang::{
    Error, ModuleSource, Program, World, parse, parse_with_loader, render_html, simulate,
};

fn compile(entry: &str, files: &[(&str, &str)]) -> Result<Program, Error> {
    parse_with_loader(
        ModuleSource {
            name: "main.robo".into(),
            text: entry.into(),
        },
        |_, path| {
            files
                .iter()
                .find(|(name, _)| *name == path)
                .map(|(name, text)| ModuleSource {
                    name: (*name).into(),
                    text: (*text).into(),
                })
                .ok_or_else(|| "not found".into())
        },
    )
}

#[test]
fn imported_array_mutations_preserve_nominal_types_and_parameter_copies() {
    let program = compile(
        r#"import "history" as history;
        let readings: [history::Sample] = []; let grown = history::add(readings);
        print(len(readings)); print(pop(grown).x); print(len(grown));"#,
        &[(
            "history",
            "struct Sample { x: distance }
        fn add(values: [Sample]) -> [Sample] { push(values, Sample(x: 50cm)); return values; }",
        )],
    )
    .unwrap();
    assert_eq!(simulate(&program, 1000).unwrap().output, ["0", "0.5m", "0"]);
}

#[test]
fn imported_array_mutation_errors_keep_the_correct_source() {
    for source in [
        "fn unused() { let values = [1m]; push(values, 1s); }",
        "fn unused() { pop([1]); }",
    ] {
        assert_eq!(
            compile(r#"import "bad" as bad;"#, &[("bad", source)])
                .unwrap_err()
                .source
                .as_deref(),
            Some("bad")
        );
    }
    let program = compile(
        r#"import "bad" as bad; bad::run();"#,
        &[(
            "bad",
            "fn run() { let values: [number] = [];\n pop(values);\n}",
        )],
    )
    .unwrap();
    let error = simulate(&program, 100).unwrap_err();
    assert_eq!(error.source.as_deref(), Some("bad"));
    assert_eq!(error.location.line, 2);
    let program = compile(
        r#"import "bad" as bad; let values: [number] = []; push(values, bad::fail());"#,
        &[("bad", "fn fail() -> number { return 1 / 0; }")],
    )
    .unwrap();
    assert_eq!(
        simulate(&program, 100).unwrap_err().source.as_deref(),
        Some("bad")
    );
    for alias in ["push", "pop"] {
        assert!(compile(&format!("import \"empty\" as {alias};"), &[("empty", "")]).is_err());
    }
}

#[test]
fn imported_for_loops_resolve_sources_body_constructors_and_enum_patterns() {
    let program = compile(
        r#"import "route" as route;
        for point in route::points() { route::visit(point); }
        route::run(); print(route::sum([1, 2]));"#,
        &[("route", r#"struct Point { x: distance }
        enum Task { Travel(Point), Skip }
        fn points() -> [Point] { return [Point(x: 50cm), Point(x: 1m)]; }
        fn visit(point: Point) { move(point.x); }
        fn run() { for point in points() {
            let task = Task::Travel(Point(x: point.x));
            match task { Task::Travel(target) => { visit(target); }, Task::Skip => { continue; } }
        } }
        fn sum(values: [number]) -> number { let sum = 0; for value in values { sum = sum + value; } return sum; }"#)],
    ).unwrap();
    let result = simulate(&program, 1000).unwrap();
    assert_eq!(result.robot.x, 3.0);
    assert_eq!(result.output.last().unwrap(), "3");
    assert!(
        result
            .frames
            .iter()
            .skip(1)
            .all(|frame| frame.source.as_deref() == Some("route"))
    );
}

#[test]
fn imported_for_type_and_runtime_errors_keep_module_sources() {
    for source in [
        "fn unused() { for value in 1 {} }",
        "fn unused() { for value in [1m] { wait(value); } }",
    ] {
        let error = compile(r#"import "route" as route;"#, &[("route", source)]).unwrap_err();
        assert_eq!(error.source.as_deref(), Some("route"));
    }
    let program = compile(
        r#"import "route" as route; route::run();"#,
        &[(
            "route",
            "fn run() { for value in [1] {\n print(1 / 0);\n} }",
        )],
    )
    .unwrap();
    let error = simulate(&program, 1000).unwrap_err();
    assert_eq!(error.source.as_deref(), Some("route"));
    assert_eq!(error.location.line, 2);
    let program = compile(
        r#"import "route" as route; for value in route::fail() {}"#,
        &[("route", "fn fail() -> [number] { return [1 / 0]; }")],
    )
    .unwrap();
    assert_eq!(
        simulate(&program, 1000).unwrap_err().source.as_deref(),
        Some("route")
    );
}

#[test]
fn imported_functions_records_and_enums_preserve_string_types() {
    let program = compile(
        r#"import "labels" as log;
        let task: log::Task = log::Task(name: "前進");
        let event = log::Event::Text(log::label(task));
        match event { log::Event::Text(text) => { print(text); } }
        print(log::echo("🤖日本")[1]);"#,
        &[(
            "labels",
            r#"struct Task { name: string } enum Event { Text(string) }
        fn label(task: Task) -> string { return "task:" + task.name; }
        fn echo(text: string) -> string { return text; }"#,
        )],
    )
    .unwrap();
    assert_eq!(
        simulate(&program, 1000).unwrap().output,
        ["task:前進", "日"]
    );
    let error = compile(
        r#"import "labels" as log; log::echo(1);"#,
        &[("labels", "fn echo(text: string) -> string { return text; }")],
    )
    .unwrap_err();
    assert_eq!(error.source.as_deref(), Some("main.robo"));
    assert!(error.message.contains("expected string"));
}

#[test]
fn imported_string_errors_distinguish_function_body_from_caller_arguments() {
    let error = compile(
        r#"import "bad" as bad;"#,
        &[("bad", r#"fn unused() -> string { return "x" + 1; }"#)],
    )
    .unwrap_err();
    assert_eq!(error.source.as_deref(), Some("bad"));
    let text = "a".repeat(40_000);
    let helper = "fn double(text: string) -> string { return text + text; }";
    for (argument, expected) in [
        (format!("\"{text}\""), "bad"),
        (format!("\"{text}\" + \"{text}\""), "main.robo"),
    ] {
        let program = compile(
            &format!("import \"bad\" as bad; bad::double({argument});"),
            &[("bad", helper)],
        )
        .unwrap();
        let error = simulate(&program, 10_000).unwrap_err();
        assert_eq!(error.source.as_deref(), Some(expected));
        assert!(error.message.contains("65536 UTF-8 bytes"));
    }
}

#[test]
fn import_aliases_cannot_hide_the_string_type_or_conversion_builtin() {
    for name in ["string", "str"] {
        assert!(compile(&format!("import \"empty\" as {name};"), &[("empty", "")]).is_err());
    }
}

#[test]
fn typed_imports_cover_constructors_arrays_fields_and_empty_records() {
    let program = compile(
        r#"
        import "geometry" as geo;
        let points: [geo::Point] = [geo::Point(x: 1m)];
        points[0].x = 50cm;
        let empty: geo::Empty = geo::Empty();
        move(geo::shift(points[0], 25cm).x);
        print(empty == geo::Empty());
    "#,
        &[(
            "geometry",
            "struct Point { x: distance } struct Empty {}
        fn shift(p: Point, d: distance) -> Point { p.x = p.x + d; return p; }",
        )],
    )
    .unwrap();
    let result = simulate(&program, 1000).unwrap();
    assert_eq!(result.robot.x, 0.75);
    assert_eq!(result.output.last().unwrap(), "true");
}

#[test]
fn imported_enums_and_patterns_preserve_identity_through_diamond_aliases() {
    let program = compile(
        r#"
        import "controller" as control; import "types" as states; import "types" as other;
        let state: states::Event = control::start();
        print(control::distance_of(state)); print(other::Event::Idle == states::Event::Idle());
        match state { states::Event::Idle => {}, states::Event::Move(d) => { move(d); } }
    "#,
        &[
            ("types", "enum Event { Idle, Move(distance) }"),
            (
                "controller",
                "import \"types\" as t;
         fn start() -> t::Event { return t::Event::Move(1m); }
         fn distance_of(e: t::Event) -> distance {
             match e { t::Event::Idle => { return 0m; }, t::Event::Move(d) => { return d; } }
         }",
            ),
        ],
    )
    .unwrap();
    let result = simulate(&program, 1000).unwrap();
    assert_eq!(&result.output[..2], ["1m", "true"]);
    assert_eq!(result.robot.x, 1.0);
}

#[test]
fn module_enum_definition_match_and_runtime_errors_keep_the_correct_source() {
    for source in [
        "enum Bad { V(Missing) }",
        "enum E { A, B } fn unused(e: E) { match e { E::A => {} } }",
    ] {
        let error = compile("import \"bad\" as bad;", &[("bad", source)]).unwrap_err();
        assert_eq!(error.source.as_deref(), Some("bad"));
    }
    let program = compile(
        "import \"bad\" as bad; bad::run();",
        &[(
            "bad",
            "enum E { A } fn run() { match E::A { E::A => {\n speed(0);\n} } }",
        )],
    )
    .unwrap();
    let error = simulate(&program, 100).unwrap_err();
    assert_eq!(error.source.as_deref(), Some("bad"));
    assert_eq!(error.location.line, 2);
}

#[test]
fn imported_enums_remain_nominal_and_import_aliases_cannot_hide_them() {
    let files = [("a", "enum E { V }"), ("b", "enum E { V }")];
    for tail in [
        "let e: a::E = b::E::V;",
        "match a::E::V { b::E::V => {} }",
        "let e = a::E::Missing;",
        "let e = a::E::Missing();",
    ] {
        assert!(
            compile(
                &format!("import \"a\" as a; import \"b\" as b; {tail}"),
                &files
            )
            .is_err()
        );
    }
    assert!(compile("enum State { A } import \"a\" as State;", &files).is_err());
}

#[test]
fn local_helpers_forward_types_and_recursion_resolve_in_their_module() {
    let program = compile(
        "import \"math\" as math; print(math::factorial(5));",
        &[(
            "math",
            "fn factorial(n: number) -> number { return helper(n); }
         fn helper(n: number) -> number { if n <= 1 { return 1; } return n * factorial(n - 1); }",
        )],
    )
    .unwrap();
    assert_eq!(simulate(&program, 1000).unwrap().output, ["120"]);
}

#[test]
fn imported_recursion_retains_the_call_limit_and_source_diagnostics() {
    let files = [(
        "math",
        "fn count(n: number) -> number { if n == 0 { return 0; } return 1 + count(n - 1); }",
    )];
    let program = compile("import \"math\" as math; print(math::count(63));", &files).unwrap();
    assert_eq!(simulate(&program, 1000).unwrap().output, ["63"]);
    let program = compile("import \"math\" as math; print(math::count(64));", &files).unwrap();
    let error = simulate(&program, 1000).unwrap_err();
    assert!(error.message.contains("call depth"));
    assert_eq!(error.source.as_deref(), Some("math"));
}

#[test]
fn nested_imports_and_same_named_functions_are_isolated() {
    let program = compile(
        r#"
        import "a" as a; import "b" as b;
        fn value() -> number { return 3; }
        print(a::value()); print(b::value()); print(value());
    "#,
        &[
            (
                "a",
                "import \"b\" as helper; fn value() -> number { return helper::value() + 1; }",
            ),
            ("b", "fn value() -> number { return 1; }"),
        ],
    )
    .unwrap();
    assert_eq!(simulate(&program, 100).unwrap().output, ["2", "1", "3"]);
}

#[test]
fn duplicate_aliases_preserve_nominal_type_and_diamond_import_identity() {
    let program = compile(
        r#"
        import "a" as a; import "geometry" as geo; import "geometry" as other;
        let p: other::Point = a::make();
        print(p == geo::Point(x: 1m));
    "#,
        &[
            (
                "a",
                "import \"geometry\" as g; fn make() -> g::Point { return g::Point(x: 1m); }",
            ),
            ("geometry", "struct Point { x: distance }"),
        ],
    )
    .unwrap();
    assert_eq!(simulate(&program, 100).unwrap().output, ["true"]);
}

#[test]
fn different_files_with_matching_records_have_different_nominal_types() {
    let error = compile(
        r#"import "a" as a; import "b" as b;
        let p: a::Point = b::Point(x: 1m);"#,
        &[
            ("a", "struct Point { x: distance }"),
            ("b", "struct Point { x: distance }"),
        ],
    )
    .unwrap_err();
    assert!(
        error.message.contains("expected a::Point, got b::Point"),
        "{error}"
    );
    assert_eq!(error.source.as_deref(), Some("main.robo"));
}

#[test]
fn invalid_unused_functions_and_struct_fields_report_their_file() {
    for source in ["fn unused() { move(1s); }", "struct Point { x: Missing }"] {
        let error = compile("import \"bad\" as bad;", &[("bad", source)]).unwrap_err();
        assert_eq!(error.source.as_deref(), Some("bad"), "{error}");
        assert!(error.to_string().starts_with("bad:1:"));
    }
}

#[test]
fn runtime_errors_follow_nested_calls_but_argument_errors_belong_to_caller() {
    let files = [
        ("a", "import \"b\" as b; fn run() { b::fail(1); }"),
        ("b", "fn fail(n: number) {\n print(n / 0);\n}"),
    ];
    let program = compile("import \"a\" as a; a::run();", &files).unwrap();
    let error = simulate(&program, 100).unwrap_err();
    assert_eq!(error.source.as_deref(), Some("b"));
    assert_eq!(error.location.line, 2);
    let program = compile("import \"b\" as b; b::fail(1 / 0);", &files).unwrap();
    assert_eq!(
        simulate(&program, 100).unwrap_err().source.as_deref(),
        Some("main.robo")
    );
}

#[test]
fn frames_restore_caller_source_and_escape_source_names_in_html() {
    let name = "</script><img src=x>";
    let program = compile(
        &format!("import \"{name}\" as m; m::run(); move(1m);"),
        &[(name, "fn run() {\n move(1m);\n}")],
    )
    .unwrap();
    let result = simulate(&program, 100).unwrap();
    assert_eq!(result.frames[1].source.as_deref(), Some(name));
    assert_eq!(result.frames[1].location.unwrap().line, 2);
    assert_eq!(result.frames[2].source.as_deref(), Some("main.robo"));
    let html = render_html(&result, &World::default(), "modules").unwrap();
    assert!(html.contains("\\u003c/script\\u003e\\u003cimg src=x\\u003e"));
    assert!(!html.contains(name));
}

#[test]
fn missing_and_cyclic_imports_report_the_import_site() {
    let error = compile("// entry\nimport \"missing\" as m;", &[]).unwrap_err();
    assert_eq!(error.source.as_deref(), Some("main.robo"));
    assert_eq!(error.location.line, 2);
    assert!(error.message.contains("cannot import"));
    let error = compile(
        "import \"a\" as a;",
        &[
            ("a", "import \"b\" as b;"),
            ("b", "// nested\nimport \"a\" as a;"),
        ],
    )
    .unwrap_err();
    assert_eq!(error.source.as_deref(), Some("b"));
    assert_eq!(error.location.line, 2);
    assert!(error.message.contains("cyclic import"));
}

#[test]
fn alias_conflicts_and_reserved_names_are_rejected() {
    for source in [
        r#"import "a" as x; import "a" as x;"#,
        r#"import "a" as f; fn f() {}"#,
        r#"struct P {} import "a" as P;"#,
        r#"import "a" as move;"#,
        r#"import "a" as number;"#,
        r#"import "a" as import;"#,
    ] {
        assert!(compile(source, &[("a", "")]).is_err(), "{source}");
    }
}

#[test]
fn modules_cannot_execute_statements_capture_entry_bindings_or_reexport_aliases() {
    for source in ["move(1m);", "let global = 1;", "print(1);"] {
        let error = compile("import \"a\" as a;", &[("a", source)]).unwrap_err();
        assert!(
            error
                .message
                .contains("only functions, structs, enums, and imports")
        );
        assert_eq!(error.source.as_deref(), Some("a"));
    }
    for source in ["fn run() { print(global); }", "fn run() { helper(); }"] {
        let error = compile(
            "let global = 1; fn helper() {} import \"a\" as a;",
            &[("a", source)],
        )
        .unwrap_err();
        assert_eq!(error.source.as_deref(), Some("a"));
    }
    let error = compile(
        "import \"a\" as a; a::b::run();",
        &[("a", "import \"b\" as b;"), ("b", "fn run() {}")],
    )
    .unwrap_err();
    assert!(error.message.contains("no export"));
}

#[test]
fn unknown_namespaces_exports_and_unqualified_imports_are_rejected() {
    for source in [
        "missing::run();",
        "a::absent();",
        "let x: a::Absent = a::P();",
        "run();",
    ] {
        let error = compile(
            &format!("import \"a\" as a; {source}"),
            &[("a", "struct P {} fn run() {}")],
        )
        .unwrap_err();
        assert_eq!(error.source.as_deref(), Some("main.robo"));
    }
}

#[test]
fn import_syntax_is_top_level_and_requires_an_explicit_loader() {
    let error = parse("import \"a\" as a;").unwrap_err();
    assert!(
        error
            .message
            .contains("require parse_file or parse_with_loader")
    );
    for source in [
        "fn f() { import \"a\" as a; }",
        "import a as a;",
        "import \"\" as a;",
        "import \"a\" a;",
        "import \"a\" as a",
        "let import = 1;",
        "fn as() {}",
    ] {
        assert!(compile(source, &[("a", "")]).is_err(), "{source}");
    }
}

#[test]
fn parse_errors_and_return_path_errors_keep_module_source() {
    for source in [
        "// module\nfn bad( {",
        "fn bad() -> number {}",
        "struct P {} fn P() {}",
    ] {
        assert_eq!(
            compile("import \"bad\" as b;", &[("bad", source)])
                .unwrap_err()
                .source
                .as_deref(),
            Some("bad")
        );
    }
}

#[test]
fn loader_receives_importer_and_empty_identity_is_rejected() {
    let mut calls = Vec::new();
    parse_with_loader(
        ModuleSource {
            name: "main".into(),
            text: "import \"a\" as a;".into(),
        },
        |importer, path| {
            calls.push((importer.to_owned(), path.to_owned()));
            Ok(ModuleSource {
                name: path.into(),
                text: if path == "a" {
                    "import \"b\" as b;".into()
                } else {
                    String::new()
                },
            })
        },
    )
    .unwrap();
    assert_eq!(
        calls,
        [("main".into(), "a".into()), ("a".into(), "b".into())]
    );
    assert!(
        parse_with_loader(
            ModuleSource {
                name: String::new(),
                text: String::new()
            },
            |_, _| unreachable!()
        )
        .unwrap_err()
        .message
        .contains("identity")
    );
}

#[test]
fn import_nesting_and_total_module_count_are_bounded() {
    parse_with_loader(
        ModuleSource {
            name: "0".into(),
            text: "import \"1\" as next;".into(),
        },
        |_, path| {
            let n = path.parse::<usize>().unwrap();
            Ok(ModuleSource {
                name: path.into(),
                text: if n < 31 {
                    format!("import \"{}\" as next;", n + 1)
                } else {
                    String::new()
                },
            })
        },
    )
    .unwrap();
    let error = parse_with_loader(
        ModuleSource {
            name: "0".into(),
            text: "import \"1\" as next;".into(),
        },
        |_, path| {
            Ok(ModuleSource {
                name: path.into(),
                text: format!("import \"{}\" as next;", path.parse::<usize>().unwrap() + 1),
            })
        },
    )
    .unwrap_err();
    assert!(error.message.contains("import nesting exceeds 32"));
    let allowed = (0..63)
        .map(|i| format!("import \"{i}\" as m{i};"))
        .collect::<String>();
    parse_with_loader(
        ModuleSource {
            name: "entry".into(),
            text: allowed,
        },
        |_, path| {
            Ok(ModuleSource {
                name: path.into(),
                text: String::new(),
            })
        },
    )
    .unwrap();
    let entry = (0..64)
        .map(|i| format!("import \"{i}\" as m{i};"))
        .collect::<String>();
    let error = parse_with_loader(
        ModuleSource {
            name: "entry".into(),
            text: entry,
        },
        |_, path| {
            Ok(ModuleSource {
                name: path.into(),
                text: String::new(),
            })
        },
    )
    .unwrap_err();
    assert!(error.message.contains("64 modules"));
}

#[test]
fn token_and_source_budgets_apply_to_the_whole_program() {
    let many_tokens = format!("fn f() {{ {} }}", "print(1);".repeat(11000));
    let error = compile(
        "import \"a\" as a; import \"b\" as b;",
        &[("a", &many_tokens), ("b", &many_tokens)],
    )
    .unwrap_err();
    assert!(error.message.contains("tokens across modules"), "{error}");
    let comment = format!("//{}", " ".repeat(9 * 1024 * 1024));
    let error = compile(
        "import \"a\" as a; import \"b\" as b;",
        &[("a", &comment), ("b", &comment)],
    )
    .unwrap_err();
    assert!(error.message.contains("16 MiB"));
}
