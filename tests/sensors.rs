use robo_lang::{Obstacle, Simulation, World, parse, simulate, simulate_in_world};

fn world(bounds: &[[f64; 4]], range: f64) -> World {
    World::new(
        bounds
            .iter()
            .map(|b| Obstacle::new(b[0], b[1], b[2], b[3]).unwrap())
            .collect(),
        range,
    )
    .unwrap()
}

fn run(source: &str, world: &World) -> Simulation {
    simulate_in_world(&parse(source).unwrap(), 1000, world).unwrap()
}

fn reading(prefix: &str, world: &World) -> f64 {
    let result = run(&format!("{prefix} print(distance_ahead());"), world);
    result
        .output
        .last()
        .unwrap()
        .trim_end_matches('m')
        .parse()
        .unwrap()
}

#[test]
fn empty_world_returns_sensor_horizon_and_initial_state() {
    let program = parse(
        "print(distance_ahead()); print(position_x()); print(position_y()); print(heading()); print(elapsed());",
    ).unwrap();
    let result = simulate(&program, 100).unwrap();
    assert_eq!(result.output, ["10m", "0m", "0m", "0deg", "0s"]);
    assert_eq!(result.steps, 10);
    assert_eq!(reading("", &world(&[], 3.5)), 3.5);
}

#[test]
fn sensors_read_updated_robot_state_with_dimensional_types() {
    let result = run(
        "speed(50cm/s); move(1m); turn(90deg); move(50cm); wait(500ms); print(position_x()); print(position_y()); print(heading()); print(elapsed()); if position_y() == 50cm && elapsed() == 3.5s { print(true); }",
        &World::default(),
    );
    assert_eq!(&result.output[5..], ["1m", "0.5m", "90deg", "3.5s", "true"]);
}

#[test]
fn nearest_forward_hit_wins_and_obstacles_behind_are_ignored() {
    let world = world(
        &[
            [5.0, -1.0, 6.0, 1.0],
            [-3.0, -1.0, -2.0, 1.0],
            [2.0, -1.0, 3.0, 1.0],
        ],
        10.0,
    );
    assert_eq!(reading("", &world), 2.0);
    assert_eq!(reading("turn(180deg);", &world), 2.0);
    assert_eq!(reading("turn(90deg);", &world), 10.0);
}

#[test]
fn sensor_range_clips_distant_hits_and_accepts_endpoint_hits() {
    assert_eq!(reading("", &world(&[[2.0, -1.0, 3.0, 1.0]], 1.0)), 1.0);
    assert_eq!(reading("", &world(&[[2.0, -1.0, 3.0, 1.0]], 2.0)), 2.0);
    assert_eq!(reading("", &world(&[[2.0, -1.0, 3.0, 1.0]], 3.0)), 2.0);
}

#[test]
fn cardinal_headings_have_exact_rays_and_motion() {
    for (heading, bounds, distance) in [
        (0, [2.0, -1.0, 3.0, 1.0], 2.0),
        (90, [-1.0, 3.0, 1.0, 4.0], 3.0),
        (180, [-5.0, -1.0, -4.0, 1.0], 4.0),
        (270, [-1.0, -6.0, 1.0, -5.0], 5.0),
    ] {
        let world = world(&[bounds], 10.0);
        assert_eq!(reading(&format!("turn({heading}deg);"), &world), distance);
    }
    let result = run(
        "turn(90deg); move(1m); turn(180deg); move(2m);",
        &World::default(),
    );
    assert_eq!(result.robot.x, 0.0);
    assert_eq!(result.robot.y, -1.0);
}

#[test]
fn oblique_ray_distances_are_euclidean() {
    let world = world(&[[2.0, 1.0, 3.0, 3.0]], 10.0);
    assert!((reading("turn(45deg);", &world) - 2.0 * 2.0_f64.sqrt()).abs() < 1e-12);
    assert!(
        (reading("turn(45deg); move(1m);", &world) - (2.0 * 2.0_f64.sqrt() - 1.0)).abs() < 1e-12
    );
    assert_eq!(reading("turn(-45deg);", &world), 10.0);
}

#[test]
fn parallel_rays_miss_outside_slabs_and_detect_grazing_boundaries() {
    let above = world(&[[2.0, 0.1, 3.0, 1.0]], 10.0);
    assert_eq!(reading("", &above), 10.0);
    for bounds in [[2.0, 0.0, 3.0, 1.0], [2.0, -1.0, 3.0, 0.0]] {
        assert_eq!(reading("", &world(&[bounds], 10.0)), 2.0);
    }
    assert_eq!(
        reading("turn(90deg);", &world(&[[0.0, 2.0, 1.0, 3.0]], 10.0)),
        2.0
    );
}

#[test]
fn tiny_nonzero_ray_components_are_preserved_for_long_ranges() {
    let bounds = [1e12, 0.005, 1e12 + 1.0, 0.02];
    let distance = reading("turn(1e-12deg);", &world(&[bounds], 2e12));
    assert!((distance - 1e12).abs() < 1.0);
}

#[test]
fn readings_work_after_translation_and_in_functions() {
    let world = world(&[[3.0, 1.0, 4.0, 2.0]], 10.0);
    let result = run(
        "fn clearance() -> distance { return distance_ahead(); } turn(90deg); move(1.5m); turn(-90deg); move(1m); print(clearance()); print(position_x()); print(position_y());",
        &world,
    );
    assert_eq!(&result.output[4..], ["2m", "1m", "1.5m"]);
}

#[test]
fn sensors_have_zero_arguments_and_reserved_function_names() {
    for name in [
        "distance_ahead",
        "position_x",
        "position_y",
        "heading",
        "elapsed",
    ] {
        let error = parse(&format!("print({name}(1));")).unwrap_err();
        assert!(error.message.contains("expects 0 arguments"));
        assert!(parse(&format!("fn {name}() -> distance {{ return 1m; }}")).is_err());
        assert!(parse(&format!("if false {{ {name}(true); }}")).is_err());
    }
    assert_eq!(
        run(
            "let heading = 1; print(heading); print(heading());",
            &World::default()
        )
        .output,
        ["1", "0deg"]
    );
}

#[test]
fn sensor_types_are_checked_in_conditions_calls_and_assignments() {
    for source in [
        "if distance_ahead() {}",
        "print(distance_ahead() > 1);",
        "move(heading());",
        "wait(position_y());",
        "fn f(d: duration) {} f(distance_ahead());",
        "fn f() -> number { return elapsed(); }",
        "let d = distance_ahead(); d = 1s;",
        "fn unused() { print(heading() == 0); }",
    ] {
        assert!(parse(source).is_err(), "accepted {source}");
    }
}

#[test]
fn robot_must_start_outside_closed_obstacles() {
    for bounds in [
        [-1.0, -1.0, 1.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        [-1.0, 0.0, 1.0, 1.0],
    ] {
        let error =
            simulate_in_world(&parse("").unwrap(), 100, &world(&[bounds], 10.0)).unwrap_err();
        assert!(error.message.contains("starts inside or on"));
    }
}

#[test]
fn collision_checks_the_entire_segment_and_closed_endpoint() {
    let world = world(&[[2.0, -1.0, 2.1, 1.0]], 1.0);
    for source in ["move(2m);", "move(10m);", "move(1m); move(2m);"] {
        let error = simulate_in_world(&parse(source).unwrap(), 100, &world).unwrap_err();
        assert_eq!(error.message, "movement intersects an obstacle", "{source}");
    }
    assert_eq!(run("move(1.999m); move(0m);", &world).robot.x, 1.999);
}

#[test]
fn reverse_moves_and_grazing_paths_also_collide() {
    let behind = world(&[[-3.0, -1.0, -2.0, 1.0]], 10.0);
    assert_eq!(reading("", &behind), 10.0);
    assert!(simulate_in_world(&parse("move(-4m);").unwrap(), 100, &behind).is_err());
    let grazing = world(&[[2.0, 0.0, 3.0, 1.0]], 10.0);
    assert!(simulate_in_world(&parse("move(4m);").unwrap(), 100, &grazing).is_err());
    let above = world(&[[2.0, 0.1, 3.0, 1.0]], 10.0);
    assert_eq!(run("move(4m);", &above).robot.x, 4.0);
}

#[test]
fn collisions_work_in_all_directions_and_on_oblique_paths() {
    for (heading, bounds) in [
        (90, [-1.0, 2.0, 1.0, 3.0]),
        (180, [-3.0, -1.0, -2.0, 1.0]),
        (270, [-1.0, -3.0, 1.0, -2.0]),
        (45, [2.0, 1.0, 3.0, 3.0]),
    ] {
        let program = parse(&format!("turn({heading}deg); move(10m);")).unwrap();
        assert!(simulate_in_world(&program, 100, &world(&[bounds], 10.0)).is_err());
    }
}

#[test]
fn invalid_world_geometry_and_ranges_are_rejected() {
    for bounds in [
        [1.0, 0.0, 1.0, 1.0],
        [2.0, 0.0, 1.0, 1.0],
        [0.0, 0.0, 1.0, 0.0],
        [f64::NAN, 0.0, 1.0, 1.0],
        [0.0, 0.0, f64::INFINITY, 1.0],
        [-f64::MAX, 0.0, f64::MAX, 1.0],
    ] {
        assert!(Obstacle::new(bounds[0], bounds[1], bounds[2], bounds[3]).is_err());
    }
    for range in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(World::new(vec![], range).is_err());
    }
}

#[test]
fn extreme_finite_world_coordinates_keep_readings_finite() {
    let world = world(&[[1e308, 1e308, 1.5e308, 1.5e308]], f64::MAX);
    let result = reading("turn(45deg);", &world);
    assert!(result.is_finite());
    assert!((result / 1e308 - 2.0_f64.sqrt()).abs() < 1e-12);
    assert_eq!(reading("move(-1e308m);", &world), f64::MAX);
}

#[test]
fn collision_errors_point_at_the_move_statement() {
    let error = simulate_in_world(
        &parse("// wall\nmove(3m);").unwrap(),
        100,
        &world(&[[2.0, -1.0, 3.0, 1.0]], 10.0),
    )
    .unwrap_err();
    assert_eq!((error.location.line, error.location.column), (2, 1));
}

#[test]
fn sensor_feedback_sample_stops_thirty_centimetres_before_wall() {
    let world = world(&[[2.0, -1.0, 2.1, 1.0]], 10.0);
    let result = run(include_str!("../examples/sensors.robo"), &world);
    assert!((result.robot.x - 1.7).abs() < 1e-12);
    assert_eq!(result.robot.y, 0.0);
    assert_eq!(result.robot.heading, 0.0);
    assert!(
        result
            .output
            .iter()
            .any(|line| line == "Obstacle approach complete!")
    );
    let clearance: f64 = result
        .output
        .last()
        .unwrap()
        .trim_end_matches('m')
        .parse()
        .unwrap();
    assert!((clearance - 0.3).abs() < 1e-12);
    assert!(result.robot.elapsed >= 3.4 && result.robot.elapsed <= 5.1 + 1e-12);
}
