use robo_lang::{parse, simulate};
use std::{
    env, fs,
    io::{self, Read},
    process::ExitCode,
};

const HELP: &str = "Robo 0.1.0 — simulated robot programming language\n\nUsage: robo [--check] [--max-steps N] <file.robo | ->\n\n  --check        Validate syntax, variable bindings, and types without execution\n  --max-steps N  Statement/loop-iteration budget (default: 100000)\n  -              Read the program from stdin\n  -h, --help     Show this help\n  -V, --version  Show version\n\nUnits: move = metres, turn = counterclockwise degrees,\n       speed = metres/second, wait = simulated seconds.\nSuffixes: m, cm, s, ms, deg, m/s, cm/s.\n";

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
    let mut path = None;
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
    let path = path.ok_or_else(|| format!("missing input file\n{HELP}"))?;
    let mut source = String::new();
    if path == "-" {
        io::stdin()
            .read_to_string(&mut source)
            .map_err(|error| format!("stdin: {error}"))?;
    } else {
        source = fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
    }
    let program = parse(&source).map_err(|error| format!("{path}:{error}"))?;
    if check {
        println!("{path}: OK");
        return Ok(());
    }
    let simulation = simulate(&program, max_steps).map_err(|error| format!("{path}:{error}"))?;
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
    Ok(())
}
