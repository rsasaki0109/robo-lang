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
