use robo_lang::{ModuleSource, Simulation, parse_file, parse_with_loader, simulate};

const IMPORTS: &str = "import \"option.robo\" as option;
    import \"result.robo\" as result; import \"array.robo\" as array;";

fn compile(body: &str) -> Result<robo_lang::Program, robo_lang::Error> {
    parse_with_loader(
        ModuleSource {
            name: "main.robo".into(),
            text: format!("{IMPORTS}{body}"),
        },
        |_, path| {
            let text = match path {
                "option.robo" => include_str!("../stdlib/option.robo"),
                "result.robo" => include_str!("../stdlib/result.robo"),
                "array.robo" => include_str!("../stdlib/array.robo"),
                _ => return Err("unknown module".into()),
            };
            Ok(ModuleSource {
                name: path.into(),
                text: text.into(),
            })
        },
    )
}

fn run(body: &str) -> Simulation {
    simulate(&compile(body).unwrap(), 100_000).unwrap()
}

#[test]
fn option_helpers_handle_values_absence_and_units() {
    assert_eq!(
        run("let some = option::Option::Some(50cm);
        let none: option::Option<distance> = option::Option::None;
        print(option::is_some(some)); print(option::is_none(some));
        print(option::is_some(none)); print(option::is_none(none));
        print(option::unwrap_or(some, 0m)); print(option::unwrap_or(none, 25cm));")
        .output,
        ["true", "false", "false", "true", "0.5m", "0.25m"]
    );
}

#[test]
fn result_helpers_keep_success_and_error_types_independent() {
    assert_eq!(
        run(
            "let ok: result::Result<distance, string> = result::Result::Ok(50cm);
        let err: result::Result<distance, string> = result::Result::Err(\"failed\");
        print(result::is_ok(ok)); print(result::is_err(ok));
        print(result::is_ok(err)); print(result::is_err(err));
        print(result::unwrap_or(ok, 0m)); print(result::unwrap_or(err, 25cm));"
        )
        .output,
        ["true", "false", "false", "true", "0.5m", "0.25m"]
    );
}

#[test]
fn array_accessors_return_optional_first_and_last_without_mutating_input() {
    assert_eq!(
        run("let values = [50cm, 25cm];
        let first: option::Option<distance> = array::first(values);
        let last: option::Option<distance> = array::last(values);
        print(option::unwrap_or(first, 0m)); print(option::unwrap_or(last, 0m));
        print(array::is_empty(values)); print(values);
        let empty: [distance] = [];
        print(option::is_none(array::first(empty))); print(option::is_none(array::last(empty)));
        print(array::is_empty(empty));")
        .output,
        [
            "0.5m",
            "0.25m",
            "false",
            "[0.5m, 0.25m]",
            "true",
            "true",
            "true"
        ]
    );
}

#[test]
fn array_accessors_infer_empty_input_from_the_receiving_type() {
    assert_eq!(
        run("let first: option::Option<number> = array::first([]);
        print(option::is_none(first));
        print(option::unwrap_or(array::last([]), \"fallback\"));
        print(array::is_empty::<bool>([]));")
        .output,
        ["true", "fallback", "true"]
    );
}

#[test]
fn generic_helpers_support_nested_arrays_records_and_enums_with_value_semantics() {
    assert_eq!(
        run("struct Box<T> { value: T }
        let source = [Box(value: [1])];
        let picked = option::unwrap_or(array::first(source), Box(value: []));
        push(picked.value, 2); print(picked); print(source);
        let nested = option::Option::Some(option::Option::Some(true));
        print(option::is_some(option::unwrap_or(nested, option::Option::None)));")
        .output,
        [
            "Box<[number]>(value: [1, 2])",
            "[Box<[number]>(value: [1])]",
            "true"
        ]
    );
}

#[test]
fn generic_callers_use_the_standard_library_without_losing_opaque_types() {
    assert_eq!(
        run("fn latest<T>(values: [T], fallback: T) -> T {
            return option::unwrap_or(array::last(values), fallback);
        }
        print(latest([], 1m)); print(latest([\"a\", \"b\"], \"fallback\"));")
        .output,
        ["1m", "b"]
    );
}

#[test]
fn standard_library_rejects_mismatched_fallbacks_and_ambiguous_phantom_types() {
    for (body, message) in [
        (
            "print(option::unwrap_or(option::Option::Some(1m), 1s));",
            "distance",
        ),
        (
            "print(result::unwrap_or(result::Result::<distance, string>::Ok(1m), 1s));",
            "distance",
        ),
        ("print(array::is_empty([]));", "cannot infer type argument"),
        (
            "print(result::is_err(result::Result::Err(\"failed\")));",
            "cannot infer type argument",
        ),
    ] {
        let error = compile(body).unwrap_err();
        assert!(error.message.contains(message), "{body}\n{error}");
    }
}

#[test]
fn fallbacks_are_evaluated_eagerly_like_other_function_arguments() {
    assert_eq!(
        run(
            "fn fallback() -> number { print(\"fallback evaluated\"); return 0; }
        print(option::unwrap_or(option::Option::Some(7), fallback()));"
        )
        .output,
        ["fallback evaluated", "7"]
    );
}

#[test]
fn imports_have_no_startup_effects_or_execution_steps() {
    let result = run("");
    assert!(result.output.is_empty());
    assert_eq!(result.steps, 0);
    assert_eq!(result.frames.len(), 1);
}

#[test]
fn shipped_standard_library_example_checks_and_preserves_sensor_history() {
    let program = parse_file(format!(
        "{}/examples/stdlib.robo",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let result = simulate(&program, 100_000).unwrap();
    assert_eq!(result.robot.x, 0.25);
    assert_eq!(result.robot.elapsed, 0.25);
    assert_eq!(result.frames.len(), 2);
    for line in [
        "empty: true",
        "fallback: 0m",
        "first: 0.5m",
        "latest: 0.25m",
        "ok: true",
        "error: true",
        "safe fallback: 0m",
        "[0.5m, 0.25m]",
    ] {
        assert!(
            result.output.iter().any(|output| output == line),
            "missing {line}"
        );
    }
}
