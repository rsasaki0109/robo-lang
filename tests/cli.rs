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
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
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
