use crate::{Action, Error, Location, Simulation, World};
use std::fmt::Write;

const TEMPLATE: &str = include_str!("viewer.html");

/// Render a portable, offline HTML viewer with action-by-action playback.
/// Pass the same world used to simulate the program. Source titles and output
/// are escaped as JSON data and displayed as text, never interpreted as HTML.
///
/// ```
/// use robo_lang::{World, parse, render_html, simulate_in_world};
/// let world = World::default();
/// let simulation = simulate_in_world(&parse("move(1m);")?, 100, &world)?;
/// let html = render_html(&simulation, &world, "example.robo")?;
/// assert!(html.starts_with("<!doctype html>"));
/// # Ok::<(), robo_lang::Error>(())
/// ```
pub fn render_html(simulation: &Simulation, world: &World, title: &str) -> Result<String, Error> {
    if simulation.frames.is_empty() {
        return Err(Error::new(
            Location { line: 1, column: 1 },
            "visualization requires at least one frame",
        ));
    }
    let mut data = String::from("{\"title\":");
    json_string(&mut data, title);
    write!(
        data,
        ",\"sensor_range\":{},\"steps\":{},\"obstacles\":[",
        world.sensor_range(),
        simulation.steps
    )
    .unwrap();
    for (index, obstacle) in world.obstacles().iter().enumerate() {
        if index > 0 {
            data.push(',');
        }
        let [x1, y1, x2, y2] = obstacle.bounds();
        write!(data, "[{x1},{y1},{x2},{y2}]").unwrap();
    }
    data.push_str("],\"frames\":[");
    for (index, frame) in simulation.frames.iter().enumerate() {
        let robot = frame.robot;
        let (action, value) = match frame.action {
            Action::Start => ("start", 0.0),
            Action::Move(value) => ("move", value),
            Action::Turn(value) => ("turn", value),
            Action::Speed(value) => ("speed", value),
            Action::Wait(value) => ("wait", value),
        };
        if ![
            robot.x,
            robot.y,
            robot.heading,
            robot.speed,
            robot.elapsed,
            value,
        ]
        .iter()
        .all(|value| value.is_finite())
            || !(0.0..360.0).contains(&robot.heading)
            || robot.speed <= 0.0
            || robot.elapsed < 0.0
        {
            return Err(Error::new(
                frame.location.unwrap_or(Location { line: 1, column: 1 }),
                "visualization requires finite, valid robot states and action values",
            ));
        }
        if index > 0 {
            data.push(',');
        }
        let location = frame.location.unwrap_or(Location { line: 0, column: 0 });
        let distance = world.distance_ahead(robot.x, robot.y, robot.heading);
        data.push_str("{\"source\":");
        if let Some(source) = &frame.source {
            json_string(&mut data, source);
        } else {
            data.push_str("null");
        }
        write!(data,
            ",\"x\":{},\"y\":{},\"heading\":{},\"speed\":{},\"elapsed\":{},\"action\":\"{}\",\"value\":{},\"line\":{},\"column\":{},\"step\":{},\"distance\":{}}}",
            robot.x, robot.y, robot.heading, robot.speed, robot.elapsed, action, value,
            location.line, location.column, frame.step, distance,
        ).unwrap();
    }
    data.push_str("],\"output\":[");
    for (index, line) in simulation.output.iter().enumerate() {
        if index > 0 {
            data.push(',');
        }
        json_string(&mut data, line);
    }
    data.push_str("]}");
    // Replace exactly once: program strings may contain the marker themselves.
    Ok(TEMPLATE.replacen("__ROBO_DATA__", &data, 1))
}

fn json_string(output: &mut String, value: &str) {
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '<' => output.push_str("\\u003c"),
            '>' => output.push_str("\\u003e"),
            '&' => output.push_str("\\u0026"),
            '\u{2028}' => output.push_str("\\u2028"),
            '\u{2029}' => output.push_str("\\u2029"),
            control if control <= '\u{1f}' => {
                write!(output, "\\u{:04x}", control as u32).unwrap();
            }
            other => output.push(other),
        }
    }
    output.push('"');
}
