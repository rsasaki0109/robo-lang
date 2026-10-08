use crate::{
    Error, Location, Program,
    builtins::sensor_type,
    lexer::Kind,
    parser::{Expr, ExprKind, Function, Statement, StatementKind},
    types::Type,
    world::{World, direction},
};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Robot {
    /// Metres; initial heading points toward positive x.
    pub x: f64,
    pub y: f64,
    /// Counterclockwise degrees, normalized to [0, 360).
    pub heading: f64,
    /// Metres per simulated second.
    pub speed: f64,
    /// Simulated seconds.
    pub elapsed: f64,
}

impl Default for Robot {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            heading: 0.0,
            speed: 1.0,
            elapsed: 0.0,
        }
    }
}

#[derive(Debug)]
pub struct Simulation {
    pub robot: Robot,
    pub output: Vec<String>,
    pub steps: usize,
    /// Initial state followed by one frame per successful robot command.
    /// Recording frames does not consume the language's execution budget.
    pub frames: Vec<Frame>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Start,
    Move(f64),
    Turn(f64),
    Speed(f64),
    Wait(f64),
}

/// State after an action, with its source location and execution step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub robot: Robot,
    pub action: Action,
    pub location: Option<Location>,
    pub step: usize,
}

/// Execute a validated program with a statement/loop-iteration budget.
/// Waiting advances simulated time without sleeping or accessing hardware.
pub fn simulate(program: &Program, max_steps: usize) -> Result<Simulation, Error> {
    simulate_in_world(program, max_steps, &World::default())
}

/// Execute with a configured world. The robot starts at the origin and cannot
/// enter or touch an obstacle; front sensing is a bounded, noiseless ray.
pub fn simulate_in_world(
    program: &Program,
    max_steps: usize,
    world: &World,
) -> Result<Simulation, Error> {
    if world.contains(0.0, 0.0) {
        return Err(Error::new(
            Location { line: 1, column: 1 },
            "robot starts inside or on an obstacle",
        ));
    }
    let mut runner = Runner {
        result: Simulation {
            robot: Robot::default(),
            output: Vec::new(),
            steps: 0,
            frames: vec![Frame {
                robot: Robot::default(),
                action: Action::Start,
                location: None,
                step: 0,
            }],
        },
        scopes: vec![HashMap::new()],
        max_steps,
        functions: &program.functions,
        call_depth: 0,
        execution_depth: 0,
        world,
    };
    runner.run(&program.statements)?;
    Ok(runner.result)
}

struct Runner<'a> {
    result: Simulation,
    scopes: Vec<HashMap<String, Value>>,
    max_steps: usize,
    functions: &'a BTreeMap<String, Function>,
    call_depth: usize,
    execution_depth: usize,
    world: &'a World,
}

impl Runner<'_> {
    fn tick(&mut self, location: Location) -> Result<(), Error> {
        if self.result.steps >= self.max_steps {
            return Err(Error::new(location, "execution step limit exceeded"));
        }
        self.result.steps += 1;
        Ok(())
    }
    fn enter(&mut self, location: Location) -> Result<(), Error> {
        if self.execution_depth >= 256 {
            return Err(Error::new(location, "execution nesting exceeds 256"));
        }
        self.execution_depth += 1;
        Ok(())
    }
    fn eval(&mut self, expr: &Expr) -> Result<Value, Error> {
        self.enter(expr.location)?;
        let result = self.eval_inner(expr);
        self.execution_depth -= 1;
        result
    }
    fn eval_inner(&mut self, expr: &Expr) -> Result<Value, Error> {
        let value = match &expr.kind {
            ExprKind::Number(value) => Value::Number(*value, Type::Number),
            ExprKind::Quantity(value, kind) => Value::Number(*value, *kind),
            ExprKind::Boolean(value) => Value::Boolean(*value),
            ExprKind::Call(name, arguments) => self
                .call(name, arguments, expr.location)?
                .ok_or_else(|| Error::new(expr.location, "function does not return a value"))?,
            ExprKind::Variable(name) => *self
                .scopes
                .iter()
                .rev()
                .find_map(|scope| scope.get(name))
                .ok_or_else(|| Error::new(expr.location, format!("undefined variable '{name}'")))?,
            ExprKind::Negate(inner) => {
                let (value, kind) = self.eval(inner)?.quantity(expr.location)?;
                Value::Number(-value, kind)
            }
            ExprKind::Positive(inner) => self.eval(inner)?,
            ExprKind::Not(inner) => Value::Boolean(!self.boolean(inner)?),
            ExprKind::Binary(left, Kind::And, right) => {
                Value::Boolean(self.boolean(left)? && self.boolean(right)?)
            }
            ExprKind::Binary(left, Kind::Or, right) => {
                Value::Boolean(self.boolean(left)? || self.boolean(right)?)
            }
            ExprKind::Binary(left, operator, right) => {
                let left_value = self.eval(left)?;
                let right_value = self.eval(right)?;
                match operator {
                    Kind::EqualEqual => Value::Boolean(left_value == right_value),
                    Kind::NotEqual => Value::Boolean(left_value != right_value),
                    _ => {
                        let (left, left_kind) = left_value.quantity(expr.location)?;
                        let (right, right_kind) = right_value.quantity(expr.location)?;
                        match operator {
                            Kind::Plus => Value::Number(left + right, left_kind),
                            Kind::Minus => Value::Number(left - right, left_kind),
                            Kind::Star => Value::Number(
                                left * right,
                                left_kind.multiply(right_kind).ok_or_else(|| {
                                    Error::new(
                                        expr.location,
                                        "unsupported dimensional multiplication",
                                    )
                                })?,
                            ),
                            Kind::Slash if right == 0.0 => {
                                return Err(Error::new(expr.location, "division by zero"));
                            }
                            Kind::Slash => Value::Number(
                                left / right,
                                left_kind.divide(right_kind).ok_or_else(|| {
                                    Error::new(expr.location, "unsupported dimensional division")
                                })?,
                            ),
                            Kind::Less => Value::Boolean(left < right),
                            Kind::LessEqual => Value::Boolean(left <= right),
                            Kind::Greater => Value::Boolean(left > right),
                            Kind::GreaterEqual => Value::Boolean(left >= right),
                            _ => unreachable!(),
                        }
                    }
                }
            }
        };
        if let Value::Number(number, _) = value {
            if !number.is_finite() {
                return Err(Error::new(
                    expr.location,
                    "arithmetic result must be finite",
                ));
            }
        }
        Ok(value)
    }
    fn number(&mut self, expr: &Expr) -> Result<f64, Error> {
        self.eval(expr)?.number(expr.location)
    }
    fn boolean(&mut self, expr: &Expr) -> Result<bool, Error> {
        match self.eval(expr)? {
            Value::Boolean(value) => Ok(value),
            _ => Err(Error::new(expr.location, "expected boolean")),
        }
    }
    fn scoped(&mut self, body: &[Statement]) -> Result<Flow, Error> {
        self.scopes.push(HashMap::new());
        let result = self.run(body);
        self.scopes.pop();
        result
    }
    fn call(
        &mut self,
        name: &str,
        arguments: &[Expr],
        location: Location,
    ) -> Result<Option<Value>, Error> {
        self.tick(location)?;
        if let Some(kind) = sensor_type(name) {
            let robot = self.result.robot;
            let value = match name {
                "position_x" => robot.x,
                "position_y" => robot.y,
                "heading" => robot.heading,
                "elapsed" => robot.elapsed,
                "distance_ahead" => self.world.distance_ahead(robot.x, robot.y, robot.heading),
                _ => unreachable!(),
            };
            return Ok(Some(Value::Number(value, kind)));
        }
        if self.call_depth >= 64 {
            return Err(Error::new(location, "function call depth exceeds 64"));
        }
        let functions = self.functions;
        let function = functions
            .get(name)
            .ok_or_else(|| Error::new(location, format!("unknown function '{name}'")))?;
        self.call_depth += 1;
        let result = (|| {
            let values = arguments
                .iter()
                .map(|argument| self.eval(argument))
                .collect::<Result<Vec<_>, _>>()?;
            let parameters = function
                .parameters
                .iter()
                .map(|(name, _)| name.clone())
                .zip(values)
                .collect();
            let caller_scopes = std::mem::replace(&mut self.scopes, vec![parameters]);
            let result = self.run(&function.body);
            self.scopes = caller_scopes;
            match result? {
                Flow::Next => Ok(None),
                Flow::Return(value) => Ok(value),
                Flow::Break | Flow::Continue => {
                    Err(Error::new(location, "loop control escaped a function"))
                }
            }
        })();
        self.call_depth -= 1;
        result
    }
    fn run(&mut self, statements: &[Statement]) -> Result<Flow, Error> {
        let location = statements
            .first()
            .map_or(Location { line: 1, column: 1 }, |statement| {
                statement.location
            });
        self.enter(location)?;
        let result = self.run_inner(statements);
        self.execution_depth -= 1;
        result
    }
    fn run_inner(&mut self, statements: &[Statement]) -> Result<Flow, Error> {
        for statement in statements {
            self.tick(statement.location)?;
            match &statement.kind {
                StatementKind::Let(name, expr) => {
                    let value = self.eval(expr)?;
                    self.scopes.last_mut().unwrap().insert(name.clone(), value);
                }
                StatementKind::Assign(name, expr) => {
                    let value = self.eval(expr)?;
                    let scope = self
                        .scopes
                        .iter_mut()
                        .rev()
                        .find(|scope| scope.contains_key(name))
                        .ok_or_else(|| {
                            Error::new(statement.location, format!("undefined variable '{name}'"))
                        })?;
                    scope.insert(name.clone(), value);
                }
                StatementKind::Repeat(expr, body) => {
                    let count = self.number(expr)?;
                    if !(0.0..=1_000_000.0).contains(&count) || count.fract() != 0.0 {
                        return Err(Error::new(
                            expr.location,
                            "repeat count must be an integer from 0 to 1000000",
                        ));
                    }
                    for _ in 0..count as usize {
                        self.tick(statement.location)?;
                        match self.scoped(body)? {
                            flow @ Flow::Return(_) => return Ok(flow),
                            Flow::Break => break,
                            Flow::Continue | Flow::Next => {}
                        }
                    }
                }
                StatementKind::While(expr, body) => loop {
                    self.tick(statement.location)?;
                    if !self.boolean(expr)? {
                        break;
                    }
                    match self.scoped(body)? {
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue | Flow::Next => {}
                    }
                },
                StatementKind::Break => return Ok(Flow::Break),
                StatementKind::Continue => return Ok(Flow::Continue),
                StatementKind::If(expr, then_body, else_body) => {
                    let body = if self.boolean(expr)? {
                        then_body
                    } else {
                        else_body
                    };
                    let flow = self.scoped(body)?;
                    if !matches!(flow, Flow::Next) {
                        return Ok(flow);
                    }
                }
                StatementKind::Command(name, expr) if name == "print" => {
                    let value = self.eval(expr)?;
                    self.result.output.push(match value {
                        Value::Number(number, kind) => format!("{number}{}", kind.suffix()),
                        Value::Boolean(boolean) => boolean.to_string(),
                    });
                }
                StatementKind::Command(name, expr) => {
                    let value = self.number(expr)?;
                    self.command(name, value, statement.location)?;
                }
                StatementKind::PrintText(text) => self.result.output.push(text.clone()),
                StatementKind::Call(name, arguments) => {
                    self.call(name, arguments, statement.location)?;
                }
                StatementKind::Return(expr) => {
                    return Ok(Flow::Return(
                        expr.as_ref().map(|expr| self.eval(expr)).transpose()?,
                    ));
                }
            }
        }
        Ok(Flow::Next)
    }
    fn command(&mut self, name: &str, value: f64, location: Location) -> Result<(), Error> {
        let robot = &mut self.result.robot;
        match name {
            "move" => {
                let (dx, dy) = direction(robot.heading);
                let new_x = robot.x + value * dx;
                let new_y = robot.y + value * dy;
                let new_time = robot.elapsed + value.abs() / robot.speed;
                if ![new_x, new_y, new_time].iter().all(|v| v.is_finite()) {
                    return Err(Error::new(location, "robot state exceeds numeric range"));
                }
                if self.world.collides(robot.x, robot.y, robot.heading, value) {
                    return Err(Error::new(location, "movement intersects an obstacle"));
                }
                robot.x = new_x;
                robot.y = new_y;
                robot.elapsed = new_time;
            }
            "turn" => robot.heading = (robot.heading + value.rem_euclid(360.0)).rem_euclid(360.0),
            "speed" if value <= 0.0 => return Err(Error::new(location, "speed must be positive")),
            "speed" => robot.speed = value,
            "wait" if value < 0.0 => {
                return Err(Error::new(location, "wait duration must be nonnegative"));
            }
            "wait" => robot.elapsed += value,
            _ => unreachable!(),
        }
        if ![robot.x, robot.y, robot.heading, robot.speed, robot.elapsed]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err(Error::new(location, "robot state exceeds numeric range"));
        }
        self.result.output.push(format!(
            "{name}({value}) -> x={:.3} y={:.3} heading={:.3} time={:.3}",
            clean(robot.x),
            clean(robot.y),
            clean(robot.heading),
            clean(robot.elapsed)
        ));
        self.result.frames.push(Frame {
            robot: *robot,
            action: match name {
                "move" => Action::Move(value),
                "turn" => Action::Turn(value),
                "speed" => Action::Speed(value),
                "wait" => Action::Wait(value),
                _ => unreachable!(),
            },
            location: Some(location),
            step: self.result.steps,
        });
        Ok(())
    }
}

pub(crate) fn clean(value: f64) -> f64 {
    if value.abs() < 0.0005 { 0.0 } else { value }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
    Number(f64, Type),
    Boolean(bool),
}

impl Value {
    fn quantity(self, location: Location) -> Result<(f64, Type), Error> {
        match self {
            Self::Number(value, kind) => Ok((value, kind)),
            Self::Boolean(_) => Err(Error::new(location, "expected number or quantity")),
        }
    }
    fn number(self, location: Location) -> Result<f64, Error> {
        match self {
            Self::Number(value, _) => Ok(value),
            Self::Boolean(_) => Err(Error::new(location, "expected number")),
        }
    }
}

#[derive(Debug)]
enum Flow {
    Next,
    Break,
    Continue,
    Return(Option<Value>),
}
