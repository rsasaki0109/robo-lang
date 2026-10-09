use robo_lang::{Obstacle, World, parse, parse_file, render_html, simulate_in_world};
use std::{
    env, fs,
    io::{self, Read, Write},
    process::ExitCode,
};

const HELP: &str = "Robo 0.1.0 — simulated robot programming language\n\nUsage: robo [options] <file.robo | ->\n\n  --check                 Validate syntax, bindings, and types without execution\n  --html FILE             Export an offline HTML viewer (new file only)\n  --max-steps N           Execution step budget (default: 100000)\n  --obstacle X1 Y1 X2 Y2  Add a rectangle in metres (repeatable; X1<X2, Y1<Y2)\n  --sensor-range METRES   Maximum front sensing distance (default: 10)\n  -                       Read the program from stdin\n  -h, --help              Show this help\n  -V, --version           Show version\n\nUnits: move = metres, turn = counterclockwise degrees,\n       speed = metres/second, wait = simulated seconds.\nSuffixes: m, cm, s, ms, deg, m/s, cm/s.\n";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let mut check = false;
    let mut max_steps = 100_000;
    let mut obstacles = Vec::new();
    let mut sensor_range = 10.0;
    let mut path = None;
    let mut html_path = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("robo {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--check" => check = true,
            "--html" => {
                let destination = args.next().ok_or("--html requires an output file path")?;
                if destination.is_empty() || destination.starts_with('-') {
                    return Err("--html requires an output file path".into());
                }
                if html_path.replace(destination).is_some() {
                    return Err("--html may only be specified once".into());
                }
            }
            "--max-steps" => {
                max_steps = args
                    .next()
                    .ok_or("--max-steps requires a positive integer")?
                    .parse::<usize>()
                    .map_err(|_| "--max-steps requires a positive integer")?;
                if max_steps == 0 {
                    return Err("--max-steps requires a positive integer".into());
                }
            }
            "--obstacle" => {
                let mut bounds = [0.0; 4];
                for bound in &mut bounds {
                    *bound = args
                        .next()
                        .ok_or("--obstacle requires four numeric coordinates in metres")?
                        .parse::<f64>()
                        .map_err(|_| "--obstacle requires four numeric coordinates in metres")?;
                }
                obstacles.push(
                    Obstacle::new(bounds[0], bounds[1], bounds[2], bounds[3])
                        .map_err(|error| format!("--obstacle: {}", error.message))?,
                );
            }
            "--sensor-range" => {
                sensor_range = args
                    .next()
                    .ok_or("--sensor-range requires a positive number in metres")?
                    .parse::<f64>()
                    .map_err(|_| "--sensor-range requires a positive number in metres")?;
            }
            _ if arg.starts_with('-') && arg != "-" => {
                return Err(format!("unknown option '{arg}'\n{HELP}"));
            }
            _ => {
                if path.replace(arg).is_some() {
                    return Err("expected exactly one input file".into());
                }
            }
        }
    }
    if check && html_path.is_some() {
        return Err(
            "--check cannot be combined with --html (visualization requires execution)".into(),
        );
    }
    let world = World::new(obstacles, sensor_range)
        .map_err(|error| format!("--sensor-range: {}", error.message))?;
    let path = path.ok_or_else(|| format!("missing input file\n{HELP}"))?;
    let mut source = String::new();
    if path == "-" {
        io::stdin()
            .read_to_string(&mut source)
            .map_err(|error| format!("stdin: {error}"))?;
    }
    let diagnostic = |error: robo_lang::Error| {
        if path == "-" {
            format!("{path}:{}", error.render(&source))
        } else {
            let name = error.source.as_deref().unwrap_or(&path);
            let mut text = String::new();
            // Imported errors refer to the imported file, not the entry point.
            // Bound this best-effort read using the compiler's source budget.
            if fs::File::open(name)
                .and_then(|file| file.take(16 * 1024 * 1024 + 1).read_to_string(&mut text))
                .is_ok()
                && text.len() <= 16 * 1024 * 1024
            {
                error.render(&text)
            } else if error.source.is_some() {
                error.to_string()
            } else {
                format!("{path}:{error}")
            }
        }
    };
    let program = if path == "-" {
        parse(&source)
    } else {
        parse_file(&path)
    }
    .map_err(diagnostic)?;
    if check {
        println!("{path}: OK");
        return Ok(());
    }
    let simulation = simulate_in_world(&program, max_steps, &world).map_err(diagnostic)?;
    if let Some(destination) = &html_path {
        let html = render_html(&simulation, &world, &path).map_err(diagnostic)?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)
            .map_err(|error| format!("{destination}: {error} (choose a new output path)"))?;
        if let Err(error) = file.write_all(html.as_bytes()) {
            drop(file);
            let _ = fs::remove_file(destination);
            return Err(format!("{destination}: {error}"));
        }
    }
    for line in simulation.output {
        println!("{line}");
    }
    let robot = simulation.robot;
    let clean = |value: f64| if value.abs() < 0.0005 { 0.0 } else { value };
    println!(
        "final: x={:.3} y={:.3} heading={:.3} time={:.3} steps={}",
        clean(robot.x),
        clean(robot.y),
        clean(robot.heading),
        clean(robot.elapsed),
        simulation.steps
    );
    if let Some(destination) = html_path {
        println!("html: {destination}");
    }
    Ok(())
}
