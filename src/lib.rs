//! Robo language: parse, validate, and simulate robot programs.
//!
//! ```
//! let program = robo_lang::parse("move(2m); turn(90deg); move(100cm);")?;
//! let result = robo_lang::simulate(&program, 1000)?;
//! assert!((result.robot.x - 2.0).abs() < 1e-9);
//! assert!((result.robot.y - 1.0).abs() < 1e-9);
//! # Ok::<(), robo_lang::Error>(())
//! ```
mod lexer;
mod parser;
mod runtime;
mod types;

pub use parser::{Program, parse};
pub use runtime::{Robot, Simulation, simulate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub location: Location,
    pub message: String,
}

impl Error {
    pub(crate) fn new(location: Location, message: impl Into<String>) -> Self {
        Self {
            location,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.location.line, self.location.column, self.message
        )
    }
}

impl std::error::Error for Error {}
