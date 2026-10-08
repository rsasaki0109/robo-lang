use robo_lang::{Simulation, parse, simulate};

fn run(source: &str) -> Simulation {
    simulate(&parse(source).unwrap(), 1000).unwrap()
}

#[test]
fn while_reevaluates_condition_and_outer_assignments() {
    let result = run("let n = 0; while n < 3 { move(1m); n = n + 1; } print(n);");
    assert_eq!(result.robot.x, 3.0);
    assert_eq!(result.output.last().unwrap(), "3");
}

#[test]
fn false_while_skips_body_and_still_checks_condition() {
    let result = run("while false { print(1 / 0); }");
    assert!(result.output.is_empty());
    assert_eq!(result.steps, 2);
}

#[test]
fn while_conditions_can_call_functions_with_effects() {
    let result = run(
        "fn next() -> bool { move(1m); return position_x() < 3m; } while next() { print(true); }",
    );
    assert_eq!(result.robot.x, 3.0);
    assert_eq!(
        result.output.iter().filter(|line| *line == "true").count(),
        2
    );
}

#[test]
fn loop_scopes_reset_shadow_and_do_not_leak() {
    let result = run(
        "let n = 0; let value = 5; while n < 3 { let value = value + 1; print(value); n = n + 1; } print(value);",
    );
    assert_eq!(result.output, ["6", "6", "6", "5"]);
    assert!(parse("while false { let local = 1; } print(local);").is_err());
    assert!(parse("while false { let local = 1; let local = 2; }").is_err());
}

#[test]
fn break_leaves_while_and_skips_remaining_statements() {
    let result =
        run("let n = 0; while true { n = n + 1; if n == 3 { break; } move(1m); } print(n);");
    assert_eq!(result.robot.x, 2.0);
    assert_eq!(result.output.last().unwrap(), "3");
}

#[test]
fn continue_rechecks_while_condition() {
    let result = run("let n = 0; while n < 3 { n = n + 1; if n == 2 { continue; } print(n); }");
    assert_eq!(result.output, ["1", "3"]);
}

#[test]
fn repeat_honors_break_and_continue() {
    let result = run(
        "let n = 0; repeat 10 { n = n + 1; if n == 2 { continue; } if n == 4 { break; } print(n); } print(n);",
    );
    assert_eq!(result.output, ["1", "3", "4"]);
}

#[test]
fn break_affects_only_the_nearest_loop_of_either_kind() {
    assert_eq!(
        run("repeat 2 { while true { print(1); break; } print(2); }").output,
        ["1", "2", "1", "2"]
    );
    assert_eq!(
        run("let n = 0; while n < 2 { repeat 5 { print(1); break; } print(2); n = n + 1; }").output,
        ["1", "2", "1", "2"]
    );
}

#[test]
fn continue_affects_only_the_nearest_loop_and_restores_scopes() {
    let result = run(
        "let n = 0; while n < 2 { let local = 5; repeat 2 { let local = 7; if true { print(local); continue; } print(99); } print(local); n = n + 1; }",
    );
    assert_eq!(result.output, ["7", "7", "5", "7", "7", "5"]);
    let reverse =
        run("repeat 2 { let n = 0; while n < 2 { n = n + 1; continue; print(99); } print(n); }");
    assert_eq!(reverse.output, ["2", "2"]);
}

#[test]
fn returns_escape_while_and_restore_caller_scopes() {
    let result = run(
        "fn find(n: number) -> number { while n < 10 { if n == 3 { return n; } n = n + 1; } return 10; } fn stop() { while true { repeat 2 { return; } } } let n = 99; print(find(0)); stop(); print(n);",
    );
    assert_eq!(result.output, ["3", "99"]);
}

#[test]
fn loop_control_cannot_cross_a_function_boundary() {
    for source in [
        "break;",
        "continue;",
        "if false { break; }",
        "fn unused() { continue; }",
        "fn f() { break; } while true { f(); }",
        "fn f() { continue; } repeat 2 { f(); }",
        "fn f() { return; break; }",
    ] {
        assert!(
            parse(source).unwrap_err().message.contains("same function"),
            "accepted {source}"
        );
    }
    assert_eq!(
        run("fn f() { repeat 2 { break; } } repeat 2 { f(); print(true); }").output,
        ["true", "true"]
    );
}

#[test]
fn while_requires_boolean_and_validates_unexecuted_bodies() {
    for source in [
        "while 1 {}",
        "while 1m {}",
        "while false { move(missing); }",
        "while false { wait(1m); }",
        "fn unused() { while 1 {} }",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
    assert!(parse("fn f() -> number { while true { return 1; } }").is_err());
}

#[test]
fn new_keywords_and_malformed_loop_syntax_are_rejected() {
    for source in [
        "let while = 1;",
        "fn break() {}",
        "fn f(continue: number) {}",
        "while {}",
        "while true move(1);",
        "while true {",
        "while true { break }",
        "while true { continue(1); }",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn while_nesting_has_the_existing_block_limit() {
    let allowed = format!("{}{}", "while false {".repeat(64), "}".repeat(64));
    assert!(parse(&allowed).is_ok());
    let excessive = format!("{}{}", "while false {".repeat(65), "}".repeat(65));
    assert!(parse(&excessive).unwrap_err().message.contains("64"));
}

#[test]
fn nonterminating_empty_and_continue_loops_cannot_evade_budget() {
    for source in [
        "while true {}",
        "while true { continue; }",
        "while true { while false {} }",
        "fn always() -> bool { return true; } while always() {}",
    ] {
        let error = simulate(&parse(source).unwrap(), 20).unwrap_err();
        assert_eq!(error.message, "execution step limit exceeded", "{source}");
    }
}

#[test]
fn condition_checks_and_sensor_calls_share_the_budget() {
    let program = parse("while position_x() < 1m { move(1m); }").unwrap();
    let result = simulate(&program, 6).unwrap();
    assert_eq!(result.steps, 6); // while + two checks + two readings + move
    assert!(simulate(&program, 5).is_err());
    let program = parse("distance_ahead();").unwrap();
    assert_eq!(simulate(&program, 2).unwrap().steps, 2);
    assert!(simulate(&program, 1).is_err());
}

#[test]
fn loop_errors_preserve_source_locations() {
    let error = parse("// comment\ncontinue;").unwrap_err();
    assert_eq!((error.location.line, error.location.column), (2, 1));
    let error = simulate(&parse("// comment\nwhile true {}").unwrap(), 10).unwrap_err();
    assert_eq!((error.location.line, error.location.column), (2, 1));
}
