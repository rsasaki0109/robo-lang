use robo_lang::{parse, simulate};

#[test]
fn all_complete_tutorial_programs_parse_and_execute() {
    let tutorial = include_str!("../docs/tutorial.md");
    let expected_outputs = [
        ("Hello, Robo!", 0.5),
        ("travelled: 0.5m", 0.5),
        ("0.75m", 0.75),
        ("0.75m", 0.75),
    ];
    let mut programs = tutorial.split("```robo\n").skip(1);
    for (index, (output, x)) in expected_outputs.into_iter().enumerate() {
        let source = programs
            .next()
            .expect("tutorial program missing")
            .split_once("```")
            .unwrap()
            .0;
        let program =
            parse(source).unwrap_or_else(|error| panic!("tutorial program {}: {error}", index + 1));
        let result = simulate(&program, 10_000).unwrap();
        assert!(
            result.output.iter().any(|line| line == output),
            "tutorial program {}: {:?}",
            index + 1,
            result.output
        );
        assert_eq!(result.robot.x, x);
    }
    assert!(
        programs.next().is_none(),
        "new tutorial programs need documented outcomes"
    );
}
