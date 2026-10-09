//! Robo language: parse, validate, and simulate robot programs.
//!
//! ```
//! let program = robo_lang::parse("move(2m); turn(90deg); move(100cm);")?;
//! let result = robo_lang::simulate(&program, 1000)?;
//! assert!((result.robot.x - 2.0).abs() < 1e-9);
//! assert!((result.robot.y - 1.0).abs() < 1e-9);
//! # Ok::<(), robo_lang::Error>(())
//! ```
//!
//! Typed records and arrays can describe reusable robot data:
//! ```
//! let program = robo_lang::parse(
//!     "struct Point { x: distance, y: distance }
//!      let route: [Point] = [Point(x: 1m, y: 0m)];
//!      route[0].x = 50cm;
//!      move(route[0].x);"
//! )?;
//! assert_eq!(robo_lang::simulate(&program, 1000)?.robot.x, 0.5);
//! # Ok::<(), robo_lang::Error>(())
//! ```
//!
//! Model typed robot states with exhaustive matching:
//! ```
//! let program = robo_lang::parse(
//!     "enum State { Idle, Moving(distance) }
//!      let state = State::Moving(50cm);
//!      match state {
//!          State::Idle => {},
//!          State::Moving(d) => { move(d); },
//!      }"
//! )?;
//! assert_eq!(robo_lang::simulate(&program, 1000)?.robot.x, 0.5);
//! # Ok::<(), robo_lang::Error>(())
//! ```
//!
//! Configure static obstacles and use sensor feedback:
//! ```
//! use robo_lang::{Obstacle, World, parse, simulate_in_world};
//! let world = World::new(vec![Obstacle::new(2.0, -1.0, 2.1, 1.0)?], 10.0)?;
//! let program = parse("while distance_ahead() > 50cm { move(25cm); }")?;
//! let result = simulate_in_world(&program, 1000, &world)?;
//! assert_eq!(result.robot.x, 1.5);
//! # Ok::<(), robo_lang::Error>(())
//! ```
//! String values support Unicode text, concatenation, and explicit conversion:
//! ```
//! let program = robo_lang::parse(
//!     "let name: string = \"🤖日本\";
//!      print(name[0] + \" / \" + str(len(name)));"
//! )?;
//! assert_eq!(robo_lang::simulate(&program, 1000)?.output, ["🤖 / 3"]);
//! # Ok::<(), robo_lang::Error>(())
//! ```
//! Iterate typed route data without maintaining an index:
//! ```
//! let program = robo_lang::parse(
//!     "let route: [distance] = [25cm, 50cm];
//!      for step in route { move(step); }"
//! )?;
//! assert_eq!(robo_lang::simulate(&program, 1000)?.robot.x, 0.75);
//! # Ok::<(), robo_lang::Error>(())
//! ```
//! Collect typed sensor data and take the most recent reading:
//! ```
//! let program = robo_lang::parse(
//!     "let history: [distance] = [];
//!      move(50cm); push(history, position_x());
//!      let latest: distance = pop(history); print(latest);"
//! )?;
//! assert_eq!(robo_lang::simulate(&program, 1000)?.output.last().unwrap(), "0.5m");
//! # Ok::<(), robo_lang::Error>(())
//! ```
//! Generic definitions preserve the selected type across calls and matches:
//! ```
//! let program = robo_lang::parse(
//!     "enum Option<T> { Some(T), None }
//!      fn identity<T>(value: T) -> T { return value; }
//!      let reading = identity::<Option<distance>>(Option::<distance>::Some(50cm));
//!      match reading {
//!          Option::Some(value) => { move(value); },
//!          Option::None => {},
//!      }"
//! )?;
//! assert_eq!(robo_lang::simulate(&program, 1000)?.robot.x, 0.5);
//! # Ok::<(), robo_lang::Error>(())
//! ```
//! Infer generic arguments from values and the receiving type:
//! ```
//! let program = robo_lang::parse(
//!     "enum Option<T> { Some(T), None }
//!      fn identity<T>(value: T) -> T { return value; }
//!      print(identity(42));
//!      let reading: Option<distance> = identity(Option::None);
//!      print(reading);"
//! )?;
//! assert_eq!(robo_lang::simulate(&program, 1000)?.output,
//!            ["42", "Option<distance>::None"]);
//! # Ok::<(), robo_lang::Error>(())
//! ```
//! Match expressions return typed values and check every variant:
//! ```
//! let program = robo_lang::parse(
//!     "enum Option<T> { Some(T), None }
//!      let reading = Option::Some(50cm);
//!      let step = match reading {
//!          Option::Some(value) => value,
//!          Option::None => 0m,
//!      };
//!      move(step);"
//! )?;
//! assert_eq!(robo_lang::simulate(&program, 1000)?.robot.x, 0.5);
//! # Ok::<(), robo_lang::Error>(())
//! ```
//! Conditional expressions choose a value and evaluate only one branch:
//! ```
//! let program = robo_lang::parse(
//!     "let ready = true; move(if ready { 50cm } else { 0m });"
//! )?;
//! assert_eq!(robo_lang::simulate(&program, 100)?.robot.x, 0.5);
//! # Ok::<(), robo_lang::Error>(())
//! ```
mod builtins;
mod checker;
mod diagnostics;
mod generics;
mod inference;
mod lexer;
mod modules;
mod parser;
mod runtime;
mod text;
mod types;
mod viewer;
mod world;

pub use modules::{ModuleSource, parse_file, parse_with_loader};
pub use parser::{Program, parse};
pub use runtime::{Action, Frame, Robot, Simulation, simulate, simulate_in_world};
pub use viewer::render_html;
pub use world::{Obstacle, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub location: Location,
    pub message: String,
    /// File or virtual source identifier, when parsing with a module loader.
    pub source: Option<String>,
}

impl Error {
    pub(crate) fn new(location: Location, message: impl Into<String>) -> Self {
        Self {
            location,
            message: message.into(),
            source: None,
        }
    }
}

impl Error {
    /// Render the diagnostic with a bounded source excerpt and a caret at the
    /// one-based Unicode scalar column. Tabs expand to four spaces and control
    /// characters are escaped. An invalid location leaves only the diagnostic.
    /// This method performs no file access; pass the text named by `source`.
    ///
    /// ```
    /// let source = "move(missing);";
    /// let error = robo_lang::parse(source).unwrap_err();
    /// assert_eq!(error.render(source),
    ///     "1:6: undefined variable 'missing'\n1 | move(missing);\n  |      ^");
    /// ```
    pub fn render(&self, source_text: &str) -> String {
        diagnostics::render(self, source_text)
    }

    pub(crate) fn in_source(mut self, source: Option<&str>) -> Self {
        if self.source.is_none() {
            self.source = source.map(str::to_owned);
        }
        self
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(source) = &self.source {
            write!(f, "{source}:")?;
        }
        write!(
            f,
            "{}:{}: {}",
            self.location.line, self.location.column, self.message
        )
    }
}

impl std::error::Error for Error {}
