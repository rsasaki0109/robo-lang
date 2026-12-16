//! WebAssembly entry points for the browser playground.
//!
//! The host writes UTF-8 input into memory obtained from `robo_alloc`, calls
//! `robo_run`, and then reads the text and HTML results. No JS glue crate is
//! needed: every export uses plain integers, floats, and linear memory.

use robo_lang::{ModuleSource, Obstacle, World, parse_with_loader, render_html, simulate_in_world};
use std::cell::RefCell;

/// Example programs and the standard library, addressable by relative imports.
const FILES: &[(&str, &str)] = &[
    ("stdlib/array.robo", include_str!("../../stdlib/array.robo")),
    (
        "stdlib/option.robo",
        include_str!("../../stdlib/option.robo"),
    ),
    (
        "stdlib/result.robo",
        include_str!("../../stdlib/result.robo"),
    ),
    (
        "examples/modules/geometry.robo",
        include_str!("../../examples/modules/geometry.robo"),
    ),
    (
        "examples/modules/motion.robo",
        include_str!("../../examples/modules/motion.robo"),
    ),
    (
        "examples/modules/telemetry.robo",
        include_str!("../../examples/modules/telemetry.robo"),
    ),
];

thread_local! {
    static TEXT: RefCell<String> = const { RefCell::new(String::new()) };
    static HTML: RefCell<String> = const { RefCell::new(String::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn robo_alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len.max(1));
    let pointer = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    pointer
}

/// # Safety
/// `pointer` and `len` must come from one `robo_alloc` call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn robo_free(pointer: *mut u8, len: usize) {
    drop(unsafe { Vec::from_raw_parts(pointer, 0, len.max(1)) });
}

#[unsafe(no_mangle)]
pub extern "C" fn robo_text_ptr() -> *const u8 {
    TEXT.with(|text| text.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn robo_text_len() -> usize {
    TEXT.with(|text| text.borrow().len())
}

#[unsafe(no_mangle)]
pub extern "C" fn robo_html_ptr() -> *const u8 {
    HTML.with(|html| html.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn robo_html_len() -> usize {
    HTML.with(|html| html.borrow().len())
}

/// Run a program. Returns 0 on success, 1 on a diagnostic. `obstacles` holds
/// `count * 4` floats (min x, min y, max x, max y) in metres. `check` skips
/// execution and only validates.
///
/// # Safety
/// The pointers must reference live memory of the given lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn robo_run(
    name: *const u8,
    name_len: usize,
    source: *const u8,
    source_len: usize,
    obstacles: *const f64,
    count: usize,
    sensor_range: f64,
    max_steps: usize,
    check: u32,
) -> u32 {
    let name = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(name, name_len) });
    let source = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(source, source_len) });
    let bounds: &[f64] = if count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(obstacles, count * 4) }
    };
    let (status, text, html) =
        match run(&name, &source, bounds, sensor_range, max_steps, check != 0) {
            Ok((text, html)) => (0, text, html),
            Err(text) => (1, text, String::new()),
        };
    TEXT.with(|slot| *slot.borrow_mut() = text);
    HTML.with(|slot| *slot.borrow_mut() = html);
    status
}

fn run(
    name: &str,
    source: &str,
    bounds: &[f64],
    sensor_range: f64,
    max_steps: usize,
    check: bool,
) -> Result<(String, String), String> {
    let mut obstacles = Vec::new();
    let (chunks, _) = bounds.as_chunks::<4>();
    for b in chunks {
        obstacles.push(
            Obstacle::new(b[0], b[1], b[2], b[3])
                .map_err(|error| format!("障害物: {}", error.message))?,
        );
    }
    let world = World::new(obstacles, sensor_range)
        .map_err(|error| format!("センサー範囲: {}", error.message))?;
    let diagnostic = |error: robo_lang::Error| {
        let file = error.source.clone().unwrap_or_else(|| name.to_owned());
        let text = if file == name {
            Some(source)
        } else {
            FILES
                .iter()
                .find(|(path, _)| *path == file)
                .map(|(_, text)| *text)
        };
        match text {
            // Errors from the loader already carry their source in the header.
            Some(text) if error.source.is_some() => error.render(text),
            Some(text) => format!("{file}:{}", error.render(text)),
            None => error.to_string(),
        }
    };
    let entry = ModuleSource {
        name: name.to_owned(),
        text: source.to_owned(),
    };
    let program = parse_with_loader(entry, |importer, requested| {
        let path = resolve(importer, requested);
        FILES
            .iter()
            .find(|(file, _)| *file == path)
            .map(|(file, text)| ModuleSource {
                name: (*file).to_owned(),
                text: (*text).to_owned(),
            })
            .ok_or_else(|| format!("module '{requested}' is not available in the playground"))
    })
    .map_err(diagnostic)?;
    if check {
        return Ok((format!("{name}: OK"), String::new()));
    }
    let simulation = simulate_in_world(&program, max_steps, &world).map_err(diagnostic)?;
    let html = render_html(&simulation, &world, name).map_err(diagnostic)?;
    let mut text = simulation.output.join("\n");
    let robot = simulation.robot;
    let clean = |value: f64| if value.abs() < 0.0005 { 0.0 } else { value };
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&format!(
        "final: x={:.3} y={:.3} heading={:.3} time={:.3} steps={}",
        clean(robot.x),
        clean(robot.y),
        clean(robot.heading),
        clean(robot.elapsed),
        simulation.steps
    ));
    Ok((text, html))
}

/// Join `requested` to the importer's directory and normalise `.` and `..`.
fn resolve(importer: &str, requested: &str) -> String {
    let mut parts: Vec<&str> = importer.split('/').collect();
    parts.pop();
    for part in requested.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn resolves_relative_imports() {
        assert_eq!(
            resolve("examples/stdlib.robo", "../stdlib/option.robo"),
            "stdlib/option.robo"
        );
        assert_eq!(
            resolve("examples/modules/main.robo", "geometry.robo"),
            "examples/modules/geometry.robo"
        );
    }
}
