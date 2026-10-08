use robo_lang::{Action, Obstacle, Robot, World, parse, render_html, simulate, simulate_in_world};

#[test]
fn history_captures_initial_state_and_successful_robot_commands() {
    let result = simulate(
        &parse("// start\nspeed(50cm/s); move(1m); turn(90deg); move(-50cm); wait(500ms); print(position_x());").unwrap(),
        100,
    ).unwrap();
    assert_eq!(result.frames.len(), 6);
    let first = &result.frames[0];
    assert_eq!(first.robot, Robot::default());
    assert_eq!(first.action, Action::Start);
    assert_eq!(first.location, None);
    assert_eq!(first.step, 0);
    assert_eq!(result.frames[1].action, Action::Speed(0.5));
    assert_eq!(result.frames[2].action, Action::Move(1.0));
    assert_eq!(result.frames[2].robot.x, 1.0);
    assert_eq!(result.frames[2].robot.elapsed, 2.0);
    assert_eq!(result.frames[3].action, Action::Turn(90.0));
    assert_eq!(result.frames[4].action, Action::Move(-0.5));
    assert_eq!(result.frames[4].robot.y, -0.5);
    assert_eq!(result.frames[5].action, Action::Wait(0.5));
    assert_eq!(result.frames[5].robot, result.robot);
    assert_eq!(result.frames[5].step, 5);
    assert_eq!(result.steps, 7); // print and its sensor call have no frames
    let location = result.frames[2].location.unwrap();
    assert_eq!((location.line, location.column), (2, 16));
}

#[test]
fn history_records_effectful_expression_calls_in_execution_order() {
    let result = simulate(&parse(
        "fn advance(d: distance) -> distance { move(d); return d; } move(advance(25cm) + advance(50cm));",
    ).unwrap(), 100).unwrap();
    assert_eq!(result.frames.len(), 4);
    assert_eq!(result.frames[1].action, Action::Move(0.25));
    assert_eq!(result.frames[2].action, Action::Move(0.5));
    assert_eq!(result.frames[3].action, Action::Move(0.75));
    assert_eq!(result.robot.x, 1.5);
    assert!(
        result
            .frames
            .windows(2)
            .all(|pair| pair[0].step < pair[1].step)
    );
}

#[test]
fn frame_recording_preserves_budget_and_skips_nonrobot_statements() {
    let result = simulate(&parse(include_str!("../examples/square.robo")).unwrap(), 17).unwrap();
    assert_eq!(result.steps, 17);
    assert_eq!(result.frames.len(), 11);
    let result = simulate(
        &parse("repeat 10 {} while false {} print(true); distance_ahead();").unwrap(),
        100,
    )
    .unwrap();
    assert_eq!(result.frames.len(), 1);
    assert_eq!(simulate(&parse("").unwrap(), 0).unwrap().frames.len(), 1);
}

#[test]
fn visualization_sample_finishes_the_detour_without_colliding() {
    let world = World::new(vec![Obstacle::new(2.0, -1.0, 2.1, 1.0).unwrap()], 10.0).unwrap();
    let result = simulate_in_world(
        &parse(include_str!("../examples/visualization.robo")).unwrap(),
        1000,
        &world,
    )
    .unwrap();
    assert_eq!(result.robot.x, 3.0);
    assert_eq!(result.robot.y, 0.0);
    assert_eq!(result.robot.heading, 0.0);
    assert_eq!(result.robot.elapsed, 12.0);
    assert_eq!(result.frames.len(), 15);
    assert_eq!(result.frames.last().unwrap().robot, result.robot);
}

#[test]
fn html_contains_world_and_sensor_values_at_each_action() {
    let world = World::new(vec![Obstacle::new(2.0, -1.0, 2.1, 1.0).unwrap()], 5.0).unwrap();
    let result = simulate_in_world(&parse("move(1m); turn(90deg);").unwrap(), 100, &world).unwrap();
    let html = render_html(&result, &world, "wall.robo").unwrap();
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("\"title\":\"wall.robo\""));
    assert!(html.contains("\"sensor_range\":5"));
    assert!(html.contains("\"obstacles\":[[2,-1,2.1,1]]"));
    assert!(html.contains("\"step\":0,\"distance\":2}"));
    assert!(html.contains("\"step\":1,\"distance\":1}"));
    assert!(html.contains("\"step\":2,\"distance\":5}"));
    assert!(html.contains("\"output\":[\"move(1) -\\u003e"));
}

#[test]
fn titles_and_output_cannot_close_the_data_script_or_inject_markup() {
    let mut result = simulate(&parse("").unwrap(), 0).unwrap();
    result.output =
        vec!["</script><script>alert(1)</script>\n\t\"\\&\0\u{2028}\u{2029}日本語".into()];
    let title = "</ScRiPt><img src=x onerror=alert(2)>__ROBO_DATA__";
    let html = render_html(&result, &World::default(), title).unwrap();
    assert!(!html.contains(title));
    assert!(!html.contains("<script>alert(1)"));
    assert_eq!(html.matches("</script>").count(), 2);
    assert!(html.contains("\\u003c/ScRiPt\\u003e"));
    assert!(html.contains("\\u0026\\u0000\\u2028\\u2029日本語"));
    assert!(html.contains("\\u000a\\u0009\\\"\\\\"));
    assert_eq!(html.matches("__ROBO_DATA__").count(), 1); // marker in the title remains data
}

#[test]
fn renderer_rejects_missing_or_invalid_public_frames() {
    let mut result = simulate(&parse("").unwrap(), 0).unwrap();
    let frame = result.frames[0].clone();
    for invalid in [
        Robot {
            x: f64::NAN,
            ..Robot::default()
        },
        Robot {
            y: f64::INFINITY,
            ..Robot::default()
        },
        Robot {
            heading: 360.0,
            ..Robot::default()
        },
        Robot {
            speed: 0.0,
            ..Robot::default()
        },
        Robot {
            elapsed: -1.0,
            ..Robot::default()
        },
    ] {
        result.frames[0].robot = invalid;
        assert!(render_html(&result, &World::default(), "invalid").is_err());
    }
    result.frames[0] = frame;
    result.frames[0].action = Action::Move(f64::INFINITY);
    assert!(render_html(&result, &World::default(), "invalid").is_err());
    result.frames.clear();
    assert!(render_html(&result, &World::default(), "empty").is_err());
}

#[test]
fn world_accessors_preserve_validated_geometry() {
    let obstacle = Obstacle::new(-2.0, 3.0, -1.0, 4.0).unwrap();
    assert_eq!(obstacle.bounds(), [-2.0, 3.0, -1.0, 4.0]);
    let world = World::new(vec![obstacle], 25.0).unwrap();
    assert_eq!(world.obstacles(), &[obstacle]);
    assert_eq!(world.sensor_range(), 25.0);
}

#[test]
fn extreme_finite_states_are_exported_without_losing_precision() {
    let result = simulate(
        &parse("speed(2m/s); move(1e308m); turn(90deg); move(1e308m);").unwrap(),
        100,
    )
    .unwrap();
    let world = World::new(vec![], f64::MAX).unwrap();
    let html = render_html(&result, &world, "large").unwrap();
    assert!(!html.contains("\"x\":null"));
    assert!(html.contains(&format!("\"x\":{}", result.robot.x)));
    assert!(html.contains(&format!("\"distance\":{}", f64::MAX)));
}
