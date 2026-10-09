use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn stdin_run(args: &[&str], source: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(args)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let write = child.stdin.take().unwrap().write_all(source.as_bytes());
    // Invalid CLI options can terminate the process before it reads stdin.
    if let Err(error) = write {
        assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
    }
    child.wait_with_output().unwrap()
}

#[test]
fn sensor_history_example_checks_and_exports_the_returned_robot() {
    let path = format!("{}/examples/history.robo", env!("CARGO_MANIFEST_DIR"));
    let check = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--check", &path])
        .output()
        .unwrap();
    assert!(check.status.success(), "{:?}", check.stderr);
    let scratch = Scratch::new();
    let destination = scratch.file("history.html");
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--html", &destination, &path])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("保存した履歴: 5"));
    assert!(text.contains("final: x=0.000 y=0.000 heading=0.000 time=4.000"));
    assert!(
        std::fs::read_to_string(destination)
            .unwrap()
            .contains("最新位置: 1m / 時刻: 2s")
    );
}

#[test]
fn check_mode_validates_array_mutations_but_leaves_empty_pop_to_runtime() {
    for source in [
        "let values = [1m]; push(values, 1s);",
        "pop([1]);",
        "let values = [1]; print(push(values, 2));",
    ] {
        let output = stdin_run(&["--check"], source);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .starts_with("-:1:")
        );
    }
    let source = "let values: [number] = []; pop(values);";
    assert!(stdin_run(&["--check"], source).status.success());
    let scratch = Scratch::new();
    let destination = scratch.file("empty-pop.html");
    let output = stdin_run(&["--html", &destination], source);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("cannot pop an empty array")
    );
    assert!(!std::path::Path::new(&destination).exists());
}

#[test]
fn iterable_task_example_checks_and_exports_a_completed_mission() {
    let path = format!("{}/examples/tasks.robo", env!("CARGO_MANIFEST_DIR"));
    let check = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--check", &path])
        .output()
        .unwrap();
    assert!(check.status.success(), "{:?}", check.stderr);
    let scratch = Scratch::new();
    let destination = scratch.file("tasks.html");
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--html", &destination, &path])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("点検完了"));
    assert!(!text.contains("追加作業"));
    assert!(text.contains("final: x=1.500 y=0.000 heading=0.000 time=3.500"));
    assert!(
        std::fs::read_to_string(destination)
            .unwrap()
            .contains("点検B: 1.5m")
    );
}

#[test]
fn check_mode_validates_for_sources_bindings_scopes_and_skipped_bodies() {
    for source in [
        "for value in 1 {}",
        "for value in [1m] { wait(value); }",
        "for value in [1] {} print(value);",
        "for character in \"\" { move(character); }",
    ] {
        let output = stdin_run(&["--check"], source);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .starts_with("-:1:")
        );
    }
    let source = "for value in [1, 2, 3] {}";
    assert!(
        stdin_run(&["--check", "--max-steps", "1"], source)
            .status
            .success()
    );
    let scratch = Scratch::new();
    let destination = scratch.file("budget.html");
    let output = stdin_run(&["--max-steps", "7", "--html", &destination], source);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("execution step limit exceeded")
    );
    assert!(!std::path::Path::new(&destination).exists());
}

#[test]
fn file_execution_reports_robot_state() {
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .arg(format!(
            "{}/examples/square.robo",
            env!("CARGO_MANIFEST_DIR")
        ))
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Square complete!"));
    assert!(text.contains("final: x=0.000 y=0.000 heading=0.000 time=9.000"));
    assert!(output.stderr.is_empty());
}

#[test]
fn state_controller_sample_checks_runs_and_exports_html() {
    let path = format!("{}/examples/states.robo", env!("CARGO_MANIFEST_DIR"));
    let check = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--check", &path])
        .output()
        .unwrap();
    assert!(check.status.success(), "{:?}", check.stderr);
    let free = Command::new(env!("CARGO_BIN_EXE_robo"))
        .arg(&path)
        .output()
        .unwrap();
    assert!(free.status.success());
    assert!(
        String::from_utf8(free.stdout)
            .unwrap()
            .contains("final: x=2.000 y=0.000 heading=0.000 time=4.000")
    );
    let scratch = Scratch::new();
    let destination = scratch.file("states.html");
    let blocked = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args([
            "--obstacle",
            "2",
            "-1",
            "2.1",
            "1",
            "--html",
            &destination,
            &path,
        ])
        .output()
        .unwrap();
    assert!(blocked.status.success(), "{:?}", blocked.stderr);
    let text = String::from_utf8(blocked.stdout).unwrap();
    assert!(text.contains("State::Stopped"));
    assert!(text.contains("final: x=1.500 y=0.000 heading=0.000 time=3.000"));
    assert!(
        std::fs::read_to_string(destination)
            .unwrap()
            .contains("State controller complete!")
    );
}

#[test]
fn check_mode_rejects_incomplete_matches_and_payload_type_errors() {
    for source in [
        "enum E { A, B } match E::A { E::A => {} }",
        "enum E { V(distance) } let value = E::V(1s);",
        "enum E { A } match E::A { E::A => { print(missing); } }",
    ] {
        let output = stdin_run(&["--check"], source);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .starts_with("-:1:")
        );
    }
}

#[test]
fn stdin_execution_and_check_mode_work() {
    let output = stdin_run(&[], "move(2); turn(90); move(1);");
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("final: x=2.000 y=1.000 heading=90.000 time=3.000")
    );
    let check = stdin_run(&["--check"], "speed(0);");
    assert!(check.status.success());
    assert_eq!(String::from_utf8(check.stdout).unwrap(), "-: OK\n");
}

#[test]
fn diagnostics_go_to_stderr_and_exit_with_failure() {
    let output = stdin_run(&[], "// first line\nmove(missing);");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("-:2:6: undefined variable 'missing'")
    );
    let runtime = stdin_run(&[], "speed(0);");
    assert!(!runtime.status.success());
    assert!(
        String::from_utf8(runtime.stderr)
            .unwrap()
            .contains("speed must be positive")
    );
}

#[test]
fn diagnostics_show_stdin_lines_carets_and_end_of_input() {
    let output = stdin_run(&["--check"], "// first line\n\tmove(missing);");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("-:2:7: undefined variable 'missing'\n"),
        "{stderr}"
    );
    assert!(
        stderr.contains("2 |     move(missing);\n  |          ^"),
        "{stderr}"
    );
    let output = stdin_run(&["--check"], "let value =");
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("1 | let value =\n  |            ^")
    );
}

#[test]
fn conditional_expressions_are_checked_and_runtime_failures_leave_no_html() {
    for source in [
        "print(if 1 { 2 } else { 3 });",
        "print(if true { 1m } else { 1s });",
        "let value = if true { 1 };",
    ] {
        let output = stdin_run(&["--check"], source);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr).unwrap().contains("1 | "));
    }
    let source = "print(if false { 1 } else { 1 / 0 });";
    assert!(stdin_run(&["--check"], source).status.success());
    let scratch = Scratch::new();
    let destination = scratch.file("failed-if.html");
    let output = stdin_run(&["--html", &destination], source);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!std::path::Path::new(&destination).exists());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("division by zero\n1 | print(if false"),
        "{stderr}"
    );
}

#[test]
fn conditional_and_standard_library_examples_check_run_and_export_html() {
    for (sample, final_state, log) in [
        (
            "if_values",
            "final: x=0.750 y=0.000 heading=0.000 time=1.250",
            "status: advancing",
        ),
        (
            "stdlib",
            "final: x=0.250 y=0.000 heading=0.000 time=0.250",
            "safe fallback: 0m",
        ),
    ] {
        let path = format!("{}/examples/{sample}.robo", env!("CARGO_MANIFEST_DIR"));
        assert!(
            Command::new(env!("CARGO_BIN_EXE_robo"))
                .args(["--check", &path])
                .output()
                .unwrap()
                .status
                .success()
        );
        let scratch = Scratch::new();
        let destination = scratch.file(&format!("{sample}.html"));
        let output = Command::new(env!("CARGO_BIN_EXE_robo"))
            .args(["--html", &destination, &path])
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains(final_state), "{text}");
        assert!(text.contains(log), "{text}");
        assert!(std::fs::read_to_string(destination).unwrap().contains(log));
    }
}

#[test]
fn budget_option_prevents_large_empty_loops() {
    let output = stdin_run(&["--max-steps", "10"], "repeat 1000000 {}");
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("execution step limit exceeded")
    );
}

#[test]
fn invalid_arguments_and_missing_files_fail() {
    for args in [
        vec![],
        vec!["--max-steps"],
        vec!["--max-steps", "0", "-"],
        vec!["--unknown"],
        vec!["a", "b"],
        vec!["/nonexistent/robo-test-input.robo"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_robo"))
            .args(&args)
            .output()
            .unwrap();
        assert!(!output.status.success(), "accepted {args:?}");
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn help_and_version_succeed() {
    for flag in ["--help", "--version"] {
        let output = Command::new(env!("CARGO_BIN_EXE_robo"))
            .arg(flag)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(!output.stdout.is_empty());
    }
}

#[test]
fn check_mode_validates_condition_types_and_execution_uses_branches() {
    let invalid = stdin_run(&["--check"], "if 1 { move(2); }");
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8(invalid.stderr)
            .unwrap()
            .contains("expected boolean")
    );
    let valid = stdin_run(&[], "if 1 < 2 { move(3); } else { move(10); }");
    assert!(valid.status.success());
    assert!(
        String::from_utf8(valid.stdout)
            .unwrap()
            .contains("final: x=3.000 y=0.000")
    );
}

#[test]
fn function_example_runs_and_invalid_signature_fails_check() {
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .arg(format!(
            "{}/examples/functions.robo",
            env!("CARGO_MANIFEST_DIR")
        ))
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Reusable functions complete!"));
    assert!(text.contains("final: x=0.000 y=0.000 heading=0.000 time=12.000"));
    let invalid = stdin_run(&["--check"], "fn f(x: number) {} f(true);");
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8(invalid.stderr)
            .unwrap()
            .contains("expected number")
    );
}

#[test]
fn check_mode_rejects_unit_mismatches_and_normalizes_valid_programs() {
    let invalid = stdin_run(&["--check"], "move(1s);");
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8(invalid.stderr)
            .unwrap()
            .contains("-:1:6: expected number or distance, got duration")
    );
    let valid = stdin_run(
        &[],
        "speed(50cm/s); move(100cm); wait(500ms); print(250ms);",
    );
    assert!(valid.status.success());
    let text = String::from_utf8(valid.stdout).unwrap();
    assert!(text.contains("0.25s\n"));
    assert!(text.contains("final: x=1.000 y=0.000 heading=0.000 time=2.500"));
}

#[test]
fn sensor_example_stops_before_configured_obstacle() {
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--obstacle", "2", "-1", "2.1", "1"])
        .arg(format!(
            "{}/examples/sensors.robo",
            env!("CARGO_MANIFEST_DIR")
        ))
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Obstacle approach complete!"));
    assert!(text.contains("final: x=1.700 y=0.000 heading=0.000"));
}

#[test]
fn repeated_obstacles_and_custom_sensor_range_work() {
    let output = stdin_run(
        &[
            "--obstacle",
            "5",
            "-1",
            "6",
            "1",
            "--obstacle",
            "2",
            "-1",
            "3",
            "1",
            "--sensor-range",
            "4",
        ],
        "print(distance_ahead()); turn(90deg); print(distance_ahead());",
    );
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("2m\n"));
    assert!(text.contains("\n4m\n"));
    let reverse = stdin_run(&["--obstacle", "-3", "-1", "-2", "1"], "move(-4m);");
    assert!(!reverse.status.success());
    assert!(reverse.stdout.is_empty());
    assert!(
        String::from_utf8(reverse.stderr)
            .unwrap()
            .contains("movement intersects an obstacle")
    );
}

#[test]
fn invalid_world_arguments_fail_including_check_mode() {
    for args in [
        vec!["--obstacle"],
        vec!["--obstacle", "1", "2", "3"],
        vec!["--obstacle", "a", "0", "1", "1"],
        vec!["--obstacle", "0", "0", "0", "1"],
        vec!["--obstacle", "1", "0", "0", "1"],
        vec!["--obstacle", "0", "0", "inf", "1"],
        vec!["--obstacle", "NaN", "0", "1", "1"],
        vec!["--sensor-range"],
        vec!["--sensor-range", "0"],
        vec!["--sensor-range", "-1"],
        vec!["--sensor-range", "inf"],
        vec!["--sensor-range", "NaN"],
        vec!["--sensor-range", "1m"],
        vec!["--check", "--sensor-range", "0"],
    ] {
        let output = stdin_run(&args, "");
        assert!(!output.status.success(), "accepted {args:?}");
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn check_mode_validates_sensor_and_loop_types_without_simulation() {
    let args = ["--check", "--obstacle", "0", "0", "1", "1"];
    let output = stdin_run(&args, "while true { move(100m); break; }");
    assert!(output.status.success()); // starting collisions are execution errors
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "-: OK\n");
    for source in ["while distance_ahead() {}", "break;", "position_x(1);"] {
        assert!(!stdin_run(&["--check"], source).status.success());
    }
    let output = stdin_run(&["--obstacle", "0", "0", "1", "1"], "");
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("robot starts inside or on an obstacle")
    );
    let output = stdin_run(&["--max-steps", "10"], "while true {}");
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("execution step limit exceeded")
    );
}

struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "robo-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn file(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn modular_route_runs_from_another_directory_and_exports_source_files() {
    let scratch = Scratch::new();
    let path = format!("{}/examples/modules/main.robo", env!("CARGO_MANIFEST_DIR"));
    let destination = scratch.file("modules.html");
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .current_dir(&scratch.0)
        .args(["--html", &destination, &path])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Modular route complete!"));
    assert!(text.contains("final: x=0.000 y=0.000 heading=0.000 time=8.000"));
    let html = std::fs::read_to_string(destination).unwrap();
    assert!(html.contains("modules/motion.robo"));
    assert!(html.contains("modules/main.robo"));
    let check = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--check", &path])
        .output()
        .unwrap();
    assert!(check.status.success());
}

#[test]
fn relative_imports_use_each_importers_directory_and_canonical_type_identity() {
    let scratch = Scratch::new();
    std::fs::create_dir(scratch.0.join("lib")).unwrap();
    std::fs::write(scratch.file("types.robo"), "struct Point { x: distance }").unwrap();
    std::fs::write(
        scratch.file("lib/helper.robo"),
        "import \"../types.robo\" as geo; fn make() -> geo::Point { return geo::Point(x: 2m); }",
    )
    .unwrap();
    let main = scratch.file("main.robo");
    std::fs::write(
        &main,
        "import \"lib/helper.robo\" as helper; import \"./types.robo\" as geo;
         let p: geo::Point = helper::make(); move(p.x);",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--check", &main])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let program = robo_lang::parse_file(&main).unwrap();
    assert_eq!(robo_lang::simulate(&program, 100).unwrap().robot.x, 2.0);
}

#[test]
fn check_mode_and_runtime_report_imported_files_and_produce_no_success_output() {
    let scratch = Scratch::new();
    let main = scratch.file("main.robo");
    let helper = scratch.file("helper.robo");
    std::fs::write(
        &main,
        "import \"helper.robo\" as helper; helper::run(); move(1m);",
    )
    .unwrap();
    for (source, flags, expected) in [
        (
            "fn run() {\n move(1s);\n}",
            vec!["--check"],
            "expected number or distance, got duration",
        ),
        (
            "fn run() {\n speed(0m/s);\n}",
            vec![],
            "speed must be positive",
        ),
        (
            "fn run() {\n while true {}\n}",
            vec!["--max-steps", "20"],
            "execution step limit exceeded",
        ),
    ] {
        std::fs::write(&helper, source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_robo"))
            .args(flags)
            .arg(&main)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains(&format!("{helper}:2:")), "{stderr}");
        assert!(stderr.contains(expected), "{stderr}");
        let offending = source.split('\n').nth(1).unwrap();
        assert!(stderr.contains(&format!("2 | {offending}")), "{stderr}");
        assert!(!stderr.contains("2 | import"), "{stderr}");
    }
}

#[test]
fn missing_and_self_imports_fail_at_the_import_line() {
    let scratch = Scratch::new();
    let main = scratch.file("main.robo");
    for (path, message) in [
        ("missing.robo", "cannot import"),
        ("./main.robo", "cyclic import"),
    ] {
        std::fs::write(&main, format!("// entry\nimport \"{path}\" as helper;")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_robo"))
            .args(["--check", &main])
            .output()
            .unwrap();
        assert!(!output.status.success());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains(&format!("{main}:2:1:")), "{stderr}");
        assert!(stderr.contains(message), "{stderr}");
    }
}

#[cfg(unix)]
#[test]
fn symlink_import_aliases_share_nominal_types() {
    let scratch = Scratch::new();
    let types = scratch.file("types.robo");
    std::fs::write(&types, "struct Point { x: distance }").unwrap();
    std::os::unix::fs::symlink(&types, scratch.file("alias.robo")).unwrap();
    let main = scratch.file("main.robo");
    std::fs::write(
        &main,
        "import \"types.robo\" as a; import \"alias.robo\" as b;
        let p: a::Point = b::Point(x: 1m); move(p.x);",
    )
    .unwrap();
    assert_eq!(
        robo_lang::simulate(&robo_lang::parse_file(main).unwrap(), 100)
            .unwrap()
            .robot
            .x,
        1.0
    );
}

#[test]
fn text_logging_example_checks_runs_and_exports_unicode_output() {
    let scratch = Scratch::new();
    let path = format!("{}/examples/strings.robo", env!("CARGO_MANIFEST_DIR"));
    let check = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--check", &path])
        .output()
        .unwrap();
    assert!(check.status.success(), "{:?}", check.stderr);
    let destination = scratch.file("strings.html");
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--html", &destination, &path])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("完了: R-01 🤖"));
    assert!(text.contains("final: x=1.500 y=0.000 heading=0.000 time=3.000"));
    assert!(
        std::fs::read_to_string(destination)
            .unwrap()
            .contains("現在位置 / 仕上げ: 1.5m")
    );
}

#[test]
fn check_mode_rejects_string_type_errors_and_leaves_bounds_for_runtime() {
    for source in [
        r#"let text: string = 1;"#,
        r#"print("a" + 1);"#,
        r#"print("a"[true]);"#,
    ] {
        let output = stdin_run(&["--check"], source);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr).unwrap().contains("-:1:"));
    }
    let source = r#"print("🤖"[1]);"#;
    assert!(stdin_run(&["--check"], source).status.success());
    let scratch = Scratch::new();
    let destination = scratch.file("invalid-index.html");
    let output = stdin_run(&["--html", &destination], source);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("string index")
    );
    assert!(!std::path::Path::new(&destination).exists());
}

#[test]
fn html_export_contains_executed_program_and_world() {
    let scratch = Scratch::new();
    let destination = scratch.file("viewer.html");
    let output = stdin_run(
        &["--html", &destination, "--obstacle", "2", "-1", "3", "1"],
        "move(1m); print(distance_ahead());",
    );
    assert!(output.status.success(), "{:?}", output.stderr);
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("final: x=1.000 y=0.000"));
    assert!(text.contains(&format!("html: {destination}")));
    let html = std::fs::read_to_string(&destination).unwrap();
    assert!(html.contains("\"obstacles\":[[2,-1,3,1]]"));
    assert!(html.contains("\"step\":1,\"distance\":1}"));
}

#[test]
fn html_export_does_not_overwrite_an_existing_output() {
    let scratch = Scratch::new();
    let destination = scratch.file("viewer.html");
    std::fs::write(&destination, "existing content").unwrap();
    let output = stdin_run(&["--html", &destination], "move(1m);");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("choose a new output path")
    );
    assert_eq!(
        std::fs::read_to_string(&destination).unwrap(),
        "existing content"
    );
}

#[test]
fn html_export_cannot_overwrite_the_source_file() {
    let scratch = Scratch::new();
    let source_path = scratch.file("program.robo");
    let source = "move(1m);";
    std::fs::write(&source_path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--html", &source_path, &source_path])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(std::fs::read_to_string(&source_path).unwrap(), source);
}

#[test]
fn failed_programs_produce_no_html_or_success_output() {
    let scratch = Scratch::new();
    for (index, source) in ["move(missing);", "speed(0);", "move(3m);", "while true {}"]
        .iter()
        .enumerate()
    {
        let destination = scratch.file(&format!("failure-{index}.html"));
        let output = stdin_run(
            &[
                "--html",
                &destination,
                "--obstacle",
                "2",
                "-1",
                "3",
                "1",
                "--max-steps",
                "10",
            ],
            source,
        );
        assert!(!output.status.success(), "accepted {source}");
        assert!(output.stdout.is_empty());
        assert!(!std::path::Path::new(&destination).exists());
    }
}

#[test]
fn html_and_check_mode_cannot_be_combined() {
    let scratch = Scratch::new();
    let destination = scratch.file("check.html");
    let output = stdin_run(&["--check", "--html", &destination], "speed(0);");
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("--check cannot be combined with --html")
    );
    assert!(!std::path::Path::new(&destination).exists());
}

#[test]
fn malformed_html_options_fail() {
    for args in [
        vec!["--html"],
        vec!["--html", ""],
        vec!["--html", "-"],
        vec!["--html", "--check"],
        vec!["--html", "a", "--html", "b"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_robo"))
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn html_filesystem_errors_are_reported() {
    let scratch = Scratch::new();
    let destination = scratch.file("missing/viewer.html");
    let output = stdin_run(&["--html", &destination], "");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains(&destination)
    );
}

#[test]
fn data_route_sample_runs_and_can_be_exported_as_html() {
    let scratch = Scratch::new();
    let destination = scratch.file("route.html");
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--html", &destination])
        .arg(format!(
            "{}/examples/route.robo",
            env!("CARGO_MANIFEST_DIR")
        ))
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Data-driven route complete!"));
    assert!(text.contains("final: x=0.000 y=0.000 heading=0.000 time=8.000"));
    let html = std::fs::read_to_string(destination).unwrap();
    assert!(html.contains("Point(x: 0m, y: 1m)"));
}

#[test]
fn check_mode_validates_struct_and_array_types() {
    for source in [
        "struct P { x: distance } let p = P(x: 1s);",
        "let a: [number] = [true];",
        "let a = [1]; a[0] = true;",
        "struct P { x: Missing }",
    ] {
        let output = stdin_run(&["--check"], source);
        assert!(!output.status.success(), "accepted {source}");
        assert!(output.stdout.is_empty());
    }
    assert!(
        stdin_run(&["--check"], include_str!("../examples/route.robo"))
            .status
            .success()
    );
}

#[test]
fn check_mode_leaves_array_bounds_to_execution() {
    let source = "let a = [1]; print(a[2]);";
    assert!(stdin_run(&["--check"], source).status.success());
    let output = stdin_run(&[], source);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("array index")
    );
}

#[test]
fn check_mode_validates_generic_definitions_calls_and_concrete_type_arguments() {
    for source in [
        "fn bad<T>(value: T) -> T { return value + value; }",
        "fn empty<T>() -> [T] { return []; } empty();",
        "enum Option<T> { Some(T), None } let value: Option<number> = Option::<string>::None;",
        "struct Box<T> { value: T } let box = Box::<number>(value: false);",
    ] {
        let output = stdin_run(&["--check"], source);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .starts_with("-:1:")
        );
    }
    let source = "fn grow<T>(n: number) { if n > 0 { grow::<[T]>(n - 1); } } grow::<number>(33);";
    assert!(stdin_run(&["--check"], source).status.success());
    let output = stdin_run(&[], source);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("aggregate type nesting exceeds 32")
    );
}

#[test]
fn generic_example_checks_runs_and_exports_concrete_type_names() {
    let path = format!("{}/examples/generics.robo", env!("CARGO_MANIFEST_DIR"));
    let check = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--check", &path])
        .output()
        .unwrap();
    assert!(check.status.success(), "{:?}", check.stderr);
    let scratch = Scratch::new();
    let destination = scratch.file("generics.html");
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--html", &destination, &path])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Option<distance>::None"));
    assert!(text.contains("Box<distance>(value: 0.5m)"));
    assert!(text.contains("final: x=0.500 y=0.000 heading=0.000 time=0.500"));
    let html = std::fs::read_to_string(destination).unwrap();
    assert!(html.contains("Option\\u003cstring\\u003e::Some"));
    assert!(html.contains("no tasks"));
}

#[test]
fn check_mode_and_execution_infer_types_from_values_and_receiving_context() {
    let source = "enum Option<T> { Some(T), None }
        fn identity<T>(value: T) -> T { return value; }
        fn or_else<T>(value: Option<T>, fallback: T) -> T {
            match value { Option::Some(item) => { return item; }, Option::None => { return fallback; } }
        }
        let reading: Option<distance> = identity(Option::None);
        print(identity(\"🤖\")); move(or_else(reading, 50cm));";
    assert!(stdin_run(&["--check"], source).status.success());
    let output = stdin_run(&[], source);
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("🤖"));
    assert!(text.contains("final: x=0.500 y=0.000 heading=0.000 time=0.500"));
}

#[test]
fn ambiguous_inference_and_conflicting_types_fail_without_success_output_or_html() {
    for source in [
        "enum Option<T> { Some(T), None } print(Option::None);",
        "fn same<T>(a: T, b: T) {} same(1m, 1s);",
    ] {
        let check = stdin_run(&["--check"], source);
        assert!(!check.status.success());
        assert!(check.stdout.is_empty());
        let scratch = Scratch::new();
        let destination = scratch.file("inference.html");
        let output = stdin_run(&["--html", &destination], source);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!std::path::Path::new(&destination).exists());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.starts_with("-:1:"));
        assert!(
            error.contains("cannot infer type argument")
                || error.contains("expected distance, got duration")
        );
    }
}

#[test]
fn match_expressions_are_checked_for_result_types_patterns_and_exhaustiveness() {
    for source in [
        "enum E { A, B } print(match E::A { E::A => 1 });",
        "enum E { A, B } print(match E::A { E::A => 1m, E::B => 1s });",
        "enum E { A, B } fn unused() -> number { return match E::A { E::A => 1, E::B => false }; }",
        "enum E { A, B } print(match E::A { E::A => [], E::B => [] });",
    ] {
        let output = stdin_run(&["--check"], source);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .starts_with("-:1:")
        );
    }
    let source = "enum E { A, B } let values: [number] = match E::A { E::A => [], E::B => [] }; print(values);";
    assert!(stdin_run(&["--check"], source).status.success());
    let output = stdin_run(&[], source);
    assert!(output.status.success(), "{:?}", output.stderr);
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .starts_with("[]\n")
    );
}

#[test]
fn match_arm_runtime_failures_leave_no_success_output_or_html() {
    let source = "enum E { A, B } let values: [number] = []; print(match E::B { E::A => 0, E::B => pop(values) });";
    assert!(stdin_run(&["--check"], source).status.success());
    let scratch = Scratch::new();
    let destination = scratch.file("failed-match.html");
    let output = stdin_run(&["--html", &destination], source);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!std::path::Path::new(&destination).exists());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("cannot pop an empty array")
    );
}

#[test]
fn match_value_example_checks_runs_and_exports_the_selected_robot_actions() {
    let path = format!("{}/examples/match_values.robo", env!("CARGO_MANIFEST_DIR"));
    let check = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--check", &path])
        .output()
        .unwrap();
    assert!(check.status.success(), "{:?}", check.stderr);
    let scratch = Scratch::new();
    let destination = scratch.file("match-values.html");
    let output = Command::new(env!("CARGO_BIN_EXE_robo"))
        .args(["--html", &destination, &path])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("fallback: no reading"));
    assert!(text.contains("final: x=0.750 y=0.000 heading=0.000 time=1.250"));
    let html = std::fs::read_to_string(destination).unwrap();
    assert!(html.contains("position: 0.5m"));
    assert!(html.contains("pause: 0.5s"));
}
