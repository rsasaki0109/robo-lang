use robo_lang::{Error, Location, parse, simulate};

fn error(line: usize, column: usize) -> Error {
    Error {
        location: Location { line, column },
        message: "problem".into(),
        source: Some("main.robo".into()),
    }
}

#[test]
fn renders_exact_line_column_and_source_for_type_and_runtime_errors() {
    let source = "// first line\nmove(missing);";
    assert_eq!(
        parse(source).unwrap_err().render(source),
        "2:6: undefined variable 'missing'\n2 | move(missing);\n  |      ^"
    );
    let source = "// first line\nprint(1 / 0);";
    let diagnostic = simulate(&parse(source).unwrap(), 100)
        .unwrap_err()
        .render(source);
    assert!(
        diagnostic.contains("2:9: division by zero\n2 | print(1 / 0);\n  |         ^"),
        "{diagnostic}"
    );
    assert_eq!(
        error(1, 1).render("move(1m);"),
        "main.robo:1:1: problem\n1 | move(1m);\n  | ^"
    );
}

#[test]
fn unicode_columns_are_scalar_based_and_tabs_have_visible_width() {
    assert_eq!(
        error(1, 4).render("\tαβx"),
        "main.robo:1:4: problem\n1 |     αβx\n  |       ^"
    );
    assert_eq!(
        error(1, 3).render("🤖日x"),
        "main.robo:1:3: problem\n1 | 🤖日x\n  |   ^"
    );
}

#[test]
fn source_and_message_controls_are_escaped() {
    let mut diagnostic = error(1, 3);
    diagnostic.message = "unexpected \u{1b}[31m".into();
    let rendered = diagnostic.render("\0\u{1b}x");
    assert_eq!(
        rendered,
        "main.robo:1:3: unexpected \\u{1b}[31m\n1 | \\u{0}\\u{1b}x\n  |            ^"
    );
    assert!(!rendered.contains('\u{1b}'));
}

#[test]
fn eof_empty_input_crlf_and_double_digit_gutters_are_supported() {
    assert_eq!(
        error(1, 4).render("abc"),
        "main.robo:1:4: problem\n1 | abc\n  |    ^"
    );
    assert_eq!(
        error(1, 1).render(""),
        "main.robo:1:1: problem\n1 | \n  | ^"
    );
    assert_eq!(
        error(2, 1).render("abc\n"),
        "main.robo:2:1: problem\n2 | \n  | ^"
    );
    assert_eq!(
        error(2, 2).render("abc\r\nx\r\n"),
        "main.robo:2:2: problem\n2 | x\n  |  ^"
    );
    assert_eq!(
        error(10, 1).render(&format!("{}x", "\n".repeat(9))),
        "main.robo:10:1: problem\n10 | x\n   | ^"
    );
}

#[test]
fn invalid_locations_fall_back_without_panics() {
    for (line, column) in [(0, 1), (1, 0), (2, 1), (1, 5), (usize::MAX, usize::MAX)] {
        let diagnostic = error(line, column);
        assert_eq!(diagnostic.render("abc"), diagnostic.to_string());
    }
}

#[test]
fn long_lines_are_cropped_around_the_error_with_bounded_caret_padding() {
    let source = format!("{}missing{}", "α".repeat(5000), "x".repeat(5000));
    let rendered = error(1, 5001).render(&source);
    assert!(rendered.len() < 400);
    assert!(rendered.contains("...α"));
    assert!(rendered.contains("missing"));
    assert!(rendered.lines().nth(1).unwrap().ends_with("..."));
    assert!(
        rendered
            .lines()
            .nth(2)
            .unwrap()
            .ends_with(&format!("{}^", " ".repeat(43)))
    );
    let eof = error(1, 10_008).render(&source);
    assert!(eof.len() < 200);
    assert!(eof.ends_with(&format!("{}^", " ".repeat(43))));
}
