use robo_lang::{Simulation, parse, simulate};

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 100_000).unwrap()
}

const STATE: &str = "enum State { Idle, Moving(distance), Stopped }";

#[test]
fn enum_values_construct_print_and_compare_by_variant_and_payload() {
    let result = run(&format!("{STATE}
        print(State::Idle); print(State::Stopped()); print(State::Moving(50cm));
        print(State::Idle == State::Idle()); print(State::Idle != State::Stopped);
        print(State::Moving(1m) == State::Moving(100cm)); print(State::Moving(1m) == State::Moving(2m));"));
    assert_eq!(
        result.output,
        [
            "State::Idle",
            "State::Stopped",
            "State::Moving(0.5m)",
            "true",
            "true",
            "true",
            "false"
        ]
    );
}

#[test]
fn exhaustive_match_selects_one_arm_and_extracts_typed_payloads() {
    let result = run(&format!(
        "{STATE} let state = State::Moving(75cm);
        match state {{ State::Idle => {{ print(\"idle\"); }},
            State::Moving(d) => {{ move(d); }}, State::Stopped => {{ print(\"stop\"); }} }}"
    ));
    assert_eq!(result.robot.x, 0.75);
    assert_eq!(result.output.len(), 1);
    assert_eq!(result.frames.len(), 2);
}

#[test]
fn payloads_support_records_arrays_nested_enums_and_empty_array_context() {
    let result = run("struct Point { x: distance } enum Inner { Yes(bool) }
        enum Packet { Data(Point, [number], Inner) }
        let packet = Packet::Data(Point(x: 1m), [], Inner::Yes(true));
        match packet { Packet::Data(p, values, flag) => {
            move(p.x); print(len(values)); match flag { Inner::Yes(enabled) => { print(enabled); } }
        } }");
    assert_eq!(result.robot.x, 1.0);
    assert_eq!(&result.output[1..], ["0", "true"]);
}

#[test]
fn payload_arguments_and_match_subject_evaluate_once_in_source_order() {
    let result = run("enum Pair { Values(number, number) }
        fn first() -> number { print(\"first\"); return 1; }
        fn second() -> number { print(\"second\"); return 2; }
        fn subject() -> Pair { print(\"subject\"); return Pair::Values(first(), second()); }
        match subject() { Pair::Values(a, b) => { print(a + b); } }");
    assert_eq!(result.output, ["subject", "first", "second", "3"]);
}

#[test]
fn wildcard_discards_remaining_variants_and_payload_underscores_do_not_bind() {
    let result = run("enum Event { Idle, Pair(number, number, number) }
        let n = 7;
        match Event::Pair(1, 2, 3) { Event::Pair(_, n, _) => { print(n); }, _ => { print(0); } }
        print(n);
        match Event::Idle { _ => { print(\"wildcard\"); } }");
    assert_eq!(result.output, ["2", "7", "wildcard"]);
}

#[test]
fn arm_bindings_shadow_outer_names_and_stay_local() {
    let result = run("enum E { Value(number), Empty } let x = 9; let total = 0;
        match E::Value(2) { E::Value(x) => { total = x; x = 3; print(x); },
            E::Empty => { let x = 4; print(x); } }
        print(x); print(total);");
    assert_eq!(result.output, ["3", "9", "2"]);
    assert!(parse("enum E { V(number) } match E::V(1) { E::V(x) => {} } print(x);").is_err());
    assert!(parse("enum E { V(number) } match E::V(1) { E::V(x) => { let x = 2; } }").is_err());
}

#[test]
fn extracting_and_updating_aggregate_payloads_preserves_value_semantics() {
    let result = run("struct Point { x: distance } enum E { Data([Point]) }
        let points = [Point(x: 1m)]; let original = E::Data(points); let copy = original;
        match copy { E::Data(items) => { items[0].x = 2m; copy = E::Data(items); } }
        match original { E::Data(items) => { print(items[0].x); } }
        match copy { E::Data(items) => { print(items[0].x); } }
        print(points[0].x);");
    assert_eq!(result.output, ["1m", "2m", "1m"]);
}

#[test]
fn enums_work_in_array_elements_record_fields_function_parameters_and_returns() {
    let result = run("let events: [E] = [make()]; events[0] = E::Done;
        struct Box { state: E } enum E { Work(distance), Done }
        fn make() -> E { return E::Work(1m); }
        fn distance_of(e: E) -> distance { match e { E::Work(d) => { return d; }, E::Done => { return 0m; } } }
        let box = Box(state: events[0]); box.state = make(); print(distance_of(box.state));
        print(events == [E::Done]);");
    assert_eq!(result.output, ["1m", "true"]);
}

#[test]
fn return_requires_every_exhaustive_arm_to_return() {
    let valid = "enum E { Some(number), None }
        fn value(e: E) -> number { match e { E::Some(n) => { return n; }, _ => { return 0; } } }
        print(value(E::None));";
    assert_eq!(run(valid).output, ["0"]);
    assert!(
        parse(
            "enum E { A, B } fn f(e: E) -> number { match e { E::A => { return 1; }, E::B => {} } }"
        )
        .is_err()
    );
    assert!(parse("enum E { A } match E::A { E::A => { return; } }").is_err());
}

#[test]
fn break_and_continue_inside_match_target_the_enclosing_loop() {
    let result = run("enum E { Tick, Skip, Stop } let n = 0; let sum = 0;
        while true { n = n + 1; let e = E::Tick;
            if n == 2 { e = E::Skip; } if n == 4 { e = E::Stop; }
            match e { E::Tick => { sum = sum + n; }, E::Skip => { continue; }, E::Stop => { break; } }
        } print(sum);");
    assert_eq!(result.output, ["4"]);
    for control in ["break", "continue"] {
        assert!(
            parse(&format!(
                "enum E {{ A }} match E::A {{ E::A => {{ {control}; }} }}"
            ))
            .is_err()
        );
        assert!(parse(&format!("enum E {{ A }} fn f() {{ match E::A {{ E::A => {{ {control}; }} }} }} repeat 2 {{ f(); }}")).is_err());
    }
}

#[test]
fn short_circuiting_skips_enum_construction_with_effectful_arguments() {
    let result = run(
        "enum E { V(number) } fn effect() -> number { print(\"effect\"); return 1; }
        print(false && E::V(effect()) == E::V(1));
        print(true || E::V(effect()) == E::V(1));",
    );
    assert_eq!(result.output, ["false", "true"]);
}

#[test]
fn match_reports_missing_variants_even_when_the_subject_is_a_known_constant() {
    let error = parse("enum E { A, B, C }\nmatch E::A { E::A => {} }").unwrap_err();
    assert!(error.message.contains("missing variants: B, C"));
    assert_eq!(error.location.line, 2);
    assert!(parse("enum E { A } match E::A {}").is_err());
}

#[test]
fn duplicate_and_unreachable_arms_are_rejected() {
    for arms in [
        "E::A => {} E::A => {} E::B => {}",
        "_ => {} E::A => {}",
        "E::A => {} E::B => {} _ => {}",
        "_ => {} _ => {}",
    ] {
        let error = parse(&format!("enum E {{ A, B }} match E::A {{ {arms} }}")).unwrap_err();
        assert!(
            error.message.contains("duplicate match arm")
                || error.message.contains("unreachable match arm"),
            "{error}"
        );
    }
}

#[test]
fn patterns_require_the_subjects_enum_and_correct_number_of_unique_bindings() {
    for arms in [
        "Other::A => {}",
        "E::Missing => {}",
        "E::V => {}",
        "E::V(x) => {}",
        "E::V(x, x) => {}",
        "E::V(x, y, z) => {}",
        "V(x, y) => {}",
    ] {
        assert!(
            parse(&format!(
                "enum E {{ V(number, bool) }} enum Other {{ A }} match E::V(1, true) {{ {arms} }}"
            ))
            .is_err(),
            "{arms}"
        );
    }
}

#[test]
fn non_enum_subjects_and_direct_enum_payload_access_fail_cleanly() {
    for source in [
        "match 1 { _ => {} }",
        "match true { _ => {} }",
        "match [] { _ => {} }",
        "struct P {} match P() { _ => {} }",
        "enum E { V(number) } let e = E::V(1); print(e.x);",
        "enum E { V(number) } let e = E::V(1); e.x = 1;",
        "enum E { V(number) } print(E::V(1)[0]);",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn constructor_and_match_payload_types_remain_strict() {
    for tail in [
        "let x = State::Moving;",
        "let x = State::Moving();",
        "let x = State::Moving(1);",
        "let x = State::Moving(1s);",
        "let x = State::Idle(1);",
        "let x = State::Missing;",
        "let x = State::Missing();",
        "let x = State();",
        "let x = State::Moving(d: 1m);",
        "match State::Moving(1m) { State::Moving(d) => { wait(d); }, _ => {} }",
    ] {
        assert!(parse(&format!("{STATE} {tail}")).is_err(), "{tail}");
    }
}

#[test]
fn nominal_enums_remain_distinct_even_with_identical_variants() {
    for tail in [
        "let e: A = B::V;",
        "let e = A::V; e = B::V;",
        "print(A::V == B::V);",
        "fn f(a: A) {} f(B::V);",
        "let items = [A::V, B::V];",
    ] {
        assert!(
            parse(&format!("enum A {{ V }} enum B {{ V }} {tail}")).is_err(),
            "{tail}"
        );
    }
}

#[test]
fn definitions_reject_duplicates_empty_enums_unknown_types_and_name_collisions() {
    for source in [
        "enum E {}",
        "enum E { A, A }",
        "enum E { A } enum E { B }",
        "enum E { V(Missing) }",
        "enum E { A } struct E {}",
        "enum E { A } fn E() {}",
        "enum move { A }",
        "enum number { A }",
        "enum E { V(void) }",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn enums_are_top_level_and_enum_match_are_reserved_keywords() {
    for source in [
        "if true { enum E { A } }",
        "fn f() { enum E { A } }",
        "let enum = 1;",
        "fn match() {}",
        "enum E { match }",
        "struct P { enum: number }",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn malformed_patterns_arrows_and_unbraced_arms_are_rejected() {
    for source in [
        "match E::A { E::A -> {} }",
        "match E::A { E::A => print(1); }",
        "match E::A { E::A => {",
        "match E::A { _(x) => {} }",
        "match E::A { E::A(1) => {} }",
        "match E::A { E::A => {} , , }",
    ] {
        assert!(
            parse(&format!("enum E {{ A }} {source}")).is_err(),
            "{source}"
        );
    }
}

#[test]
fn unselected_match_arms_and_unused_enum_functions_are_checked() {
    for tail in [
        "match E::A { E::A => {}, E::B(x) => { print(missing); } }",
        "fn unused(e: E) { match e { E::A => {}, E::B(x) => { if x { move(1m); } } } }",
        "if false { let e = E::B(1m); }",
    ] {
        assert!(
            parse(&format!("enum E {{ A, B(number) }} {tail}")).is_err(),
            "{tail}"
        );
    }
}

#[test]
fn trailing_commas_are_accepted_in_declarations_patterns_and_arms() {
    let result = run("enum E { Pair(number, bool,), }
        match E::Pair(1, true) { E::Pair(x, enabled,) => { print(x); print(enabled); }, }");
    assert_eq!(result.output, ["1", "true"]);
}

#[test]
fn recursive_enum_types_are_rejected_including_arrays_and_struct_cycles() {
    for source in [
        "enum E { End, Next(E) }",
        "enum E { Next([E]) }",
        "enum E { V(P) } struct P { value: E }",
        "enum A { V(B) } enum B { V(A) }",
    ] {
        let error = parse(source).unwrap_err();
        assert!(error.message.contains("recursive"), "{error}");
    }
}

#[test]
fn variant_payload_and_aggregate_type_limits_have_clear_boundaries() {
    let variants = (0..64)
        .map(|n| format!("V{n}"))
        .collect::<Vec<_>>()
        .join(",");
    run(&format!("enum E {{ {variants} }} print(E::V63);"));
    assert!(
        parse(&format!("enum E {{ {variants}, TooMany }}"))
            .unwrap_err()
            .message
            .contains("64 variants")
    );
    let types = vec!["number"; 64].join(",");
    let values = vec!["1"; 64].join(",");
    let bindings = vec!["_"; 64].join(",");
    run(&format!(
        "enum E {{ V({types}) }} match E::V({values}) {{ E::V({bindings}) => {{}} }}"
    ));
    assert!(
        parse(&format!("enum E {{ V({types}, number) }}"))
            .unwrap_err()
            .message
            .contains("64 payload values")
    );
    let allowed = format!("enum E {{ V({}number{}) }}", "[".repeat(31), "]".repeat(31));
    parse(&allowed).unwrap();
    let too_deep = format!("enum E {{ V({}number{}) }}", "[".repeat(32), "]".repeat(32));
    assert!(
        parse(&too_deep)
            .unwrap_err()
            .message
            .contains("nesting exceeds 32")
    );
}

#[test]
fn enum_payload_cells_count_shared_values_each_time_they_occur() {
    let row = vec!["0"; 99].join(",");
    let rows = vec!["row"; 999].join(",");
    let prefix =
        format!("enum E {{ Data([[number]], [number]) }} let row = [{row}]; let rows = [{rows}];");
    let allowed = vec!["0"; 97].join(",");
    let too_large = vec!["0"; 98].join(",");
    run(&format!("{prefix} let value = E::Data(rows, [{allowed}]);"));
    let program = parse(&format!(
        "{prefix} let value = E::Data(rows, [{too_large}]);"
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
fn enum_construction_match_comparisons_and_printing_obey_execution_budget() {
    for source in [
        "enum E { A } repeat 100 { E::A(); }",
        "enum E { A } repeat 100 { match E::A { E::A => {} } }",
    ] {
        assert!(
            simulate(&parse(source).unwrap(), 20)
                .unwrap_err()
                .message
                .contains("step limit")
        );
    }
    let data = vec!["0"; 100].join(",");
    let prefix = format!("enum E {{ Data([number]) }} let e = E::Data([{data}]);");
    let construction_steps = run(&prefix).steps;
    for tail in ["print(e);", "print(e == e);"] {
        let program = parse(&format!("{prefix} {tail}")).unwrap();
        assert!(
            simulate(&program, construction_steps + 10)
                .unwrap_err()
                .message
                .contains("step limit")
        );
    }
}

#[test]
fn recursive_match_functions_and_deep_match_blocks_fail_at_language_limits() {
    let definition = "enum E { Value(number) } fn count(e: E) -> number {
        let n = 0; match e { E::Value(value) => { n = value; } }
        if n == 0 { return 0; } return 1 + count(E::Value(n - 1));
    }";
    assert_eq!(
        run(&format!("{definition} print(count(E::Value(63))); ")).output,
        ["63"]
    );
    let program = parse(&format!("{definition} print(count(E::Value(64))); ")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("call depth")
    );
    let body = format!(
        "{}again();{}",
        "match E::A { E::A => {".repeat(60),
        "}}".repeat(60)
    );
    let program = parse(&format!("enum E {{ A }} fn again() {{ {body} }} again();")).unwrap();
    assert!(
        simulate(&program, 100_000)
            .unwrap_err()
            .message
            .contains("execution nesting")
    );
}

#[test]
fn state_controller_finishes_or_stops_before_an_obstacle() {
    use robo_lang::{Obstacle, World, simulate_in_world};
    let program = parse(include_str!("../examples/states.robo")).unwrap();
    let free = simulate(&program, 1000).unwrap();
    assert_eq!((free.robot.x, free.robot.elapsed), (2.0, 4.0));
    assert_eq!(
        &free.output[free.output.len() - 2..],
        ["State::Stopped", "State controller complete!"]
    );
    let world = World::new(vec![Obstacle::new(2.0, -1.0, 2.1, 1.0).unwrap()], 10.0).unwrap();
    let blocked = simulate_in_world(&program, 1000, &world).unwrap();
    assert_eq!((blocked.robot.x, blocked.robot.elapsed), (1.5, 3.0));
    assert_eq!(blocked.frames.len(), 8);
}
