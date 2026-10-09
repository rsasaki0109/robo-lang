use crate::{
    Error, Location, Program,
    builtins::sensor_type,
    generics::{self, TypeValidator},
    lexer::Kind,
    parser::{
        Access, Enumeration, Expr, ExprKind, Function, MatchArm, MatchExprArm, Place, Statement,
        StatementKind, Structure,
    },
    text::{MAX_STRING_BYTES, TextValue},
    types::Type,
    world::{World, direction},
};
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

const MAX_VALUE_CELLS: usize = 100_000;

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
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub robot: Robot,
    pub action: Action,
    pub location: Option<Location>,
    pub source: Option<String>,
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
                source: None,
                step: 0,
            }],
        },
        scopes: vec![HashMap::new()],
        max_steps,
        functions: &program.functions,
        structures: &program.structures,
        enumerations: &program.enumerations,
        type_bindings: HashMap::new(),
        type_validator: TypeValidator::new(program),
        call_depth: 0,
        execution_depth: 0,
        world,
        source: program.source.as_deref(),
    };
    runner.run(&program.statements)?;
    Ok(runner.result)
}

fn variant_matches(pattern: Option<&str>, path: &str) -> bool {
    // Static checking ensures nominal identity, including concrete type
    // arguments. Pattern spelling and runtime tags then share the variant.
    pattern.is_none_or(|pattern| {
        pattern.rsplit_once("::").unwrap().1 == path.rsplit_once("::").unwrap().1
    })
}

struct Runner<'a> {
    result: Simulation,
    scopes: Vec<HashMap<String, Value>>,
    max_steps: usize,
    functions: &'a BTreeMap<String, Function>,
    structures: &'a BTreeMap<String, Structure>,
    enumerations: &'a BTreeMap<String, Enumeration>,
    type_bindings: HashMap<String, Type>,
    type_validator: TypeValidator<'a>,
    call_depth: usize,
    execution_depth: usize,
    world: &'a World,
    source: Option<&'a str>,
}

impl Runner<'_> {
    fn tick(&mut self, location: Location) -> Result<(), Error> {
        self.spend(location, 1)
    }
    fn spend(&mut self, location: Location, amount: usize) -> Result<(), Error> {
        if amount > self.max_steps - self.result.steps {
            return Err(Error::new(location, "execution step limit exceeded"));
        }
        self.result.steps += amount;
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
        // Calls use a small frame instead of retaining all aggregate/arithmetic
        // temporaries throughout a recursive function invocation.
        let result = match &expr.kind {
            ExprKind::Call(name, types, arguments) => self
                .call(name, types, arguments, expr.location)
                .and_then(|value| {
                    value.ok_or_else(|| {
                        Error::new(expr.location, "function does not return a value")
                    })
                }),
            ExprKind::Match(subject, arms) => self.eval_match(subject, arms, expr.location),
            ExprKind::If(condition, then_value, else_value) => {
                self.eval_if(condition, then_value, else_value, expr.location)
            }
            ExprKind::Binary(left, operator, right)
                if !matches!(operator, Kind::And | Kind::Or) =>
            {
                self.eval_binary(left, operator, right, expr.location)
            }
            _ => self.eval_inner(expr),
        }
        .map_err(|e| e.in_source(self.source));
        self.execution_depth -= 1;
        let value = result?;
        if let Value::Number(number, _) = &value {
            if !number.is_finite() {
                return Err(
                    Error::new(expr.location, "arithmetic result must be finite")
                        .in_source(self.source),
                );
            }
        }
        Ok(value)
    }
    fn eval_inner(&mut self, expr: &Expr) -> Result<Value, Error> {
        let value = match &expr.kind {
            ExprKind::Number(value) => Value::Number(*value, Type::Number),
            ExprKind::Quantity(value, kind) => Value::Number(*value, kind.clone()),
            ExprKind::Boolean(value) => Value::Boolean(*value),
            ExprKind::Text(value) => Value::Text(Rc::clone(value)),
            ExprKind::Call(_, _, _) | ExprKind::Match(_, _) | ExprKind::If(_, _, _) => {
                unreachable!("calls, matches, and conditionals are dispatched by eval")
            }
            ExprKind::Variant(path, types) => {
                self.tick(expr.location)?;
                self.make_enum(path, types, &[], expr.location)?
            }
            ExprKind::Variable(name) => self
                .scopes
                .iter()
                .rev()
                .find_map(|scope| scope.get(name))
                .cloned()
                .ok_or_else(|| Error::new(expr.location, format!("undefined variable '{name}'")))?,
            ExprKind::Array(elements) => self.eval_array(elements, expr.location)?,
            ExprKind::Construct(name, types, fields) => {
                self.eval_record(name, types, fields, expr.location)?
            }
            ExprKind::Field(base, name) => {
                let Value::Struct(record) = self.eval(base)? else {
                    unreachable!()
                };
                record.fields[name].clone()
            }
            ExprKind::Index(base, index) => self.eval_index(base, index)?,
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
            ExprKind::Binary(_, _, _) => unreachable!("arithmetic is dispatched by eval"),
        };
        Ok(value)
    }
    fn eval_index(&mut self, base: &Expr, index: &Expr) -> Result<Value, Error> {
        let base = self.eval(base)?;
        let offset = self.number(index)?;
        match base {
            Value::Array(array) => {
                let offset = checked_index(offset, array.values.len(), index.location)?;
                Ok(array.values[offset].clone())
            }
            Value::Text(value) => {
                let offset =
                    checked_index_kind(offset, value.characters, index.location, "string")?;
                self.spend(index.location, offset + 1)?;
                let character = value.text.chars().nth(offset).unwrap();
                Ok(Value::Text(Rc::new(TextValue::from_character(character))))
            }
            _ => unreachable!("indexing was type checked"),
        }
    }
    fn eval_array(&mut self, elements: &[Expr], location: Location) -> Result<Value, Error> {
        self.tick(location)?;
        self.spend(location, elements.len())?;
        let values = elements
            .iter()
            .map(|element| self.eval(element))
            .collect::<Result<Vec<_>, _>>()?;
        let cells = cells(values.iter(), location)?;
        Ok(Value::Array(Rc::new(ArrayValue { values, cells })))
    }
    fn eval_record(
        &mut self,
        name: &str,
        types: &[Type],
        fields: &[(String, Expr)],
        location: Location,
    ) -> Result<Value, Error> {
        self.tick(location)?;
        let name = self.nominal_name(name, types, location)?;
        self.spend(location, fields.len())?;
        let mut values = BTreeMap::new();
        for (field, value) in fields {
            values.insert(field.clone(), self.eval(value)?);
        }
        let cells = cells(values.values(), location)?;
        Ok(Value::Struct(Rc::new(StructValue {
            name,
            fields: values,
            cells,
        })))
    }
    // Keep arithmetic temporaries out of every expression's native stack
    // frame, so the documented recursion bound also works in debug builds.
    fn eval_binary(
        &mut self,
        left: &Expr,
        operator: &Kind,
        right: &Expr,
        location: Location,
    ) -> Result<Value, Error> {
        let left_value = self.eval(left)?;
        let right_value = self.eval(right)?;
        if let (Value::Text(left), Value::Text(right)) = (&left_value, &right_value) {
            return self.text_binary(left, operator, right, location);
        }
        Ok(match operator {
            Kind::EqualEqual | Kind::NotEqual => {
                self.spend(location, left_value.cells().max(right_value.cells()) - 1)?;
                let equal = left_value == right_value;
                Value::Boolean(if *operator == Kind::EqualEqual {
                    equal
                } else {
                    !equal
                })
            }
            _ => {
                let (left, left_kind) = left_value.quantity(location)?;
                let (right, right_kind) = right_value.quantity(location)?;
                match operator {
                    Kind::Plus => Value::Number(left + right, left_kind),
                    Kind::Minus => Value::Number(left - right, left_kind),
                    Kind::Star => Value::Number(
                        left * right,
                        left_kind.multiply(&right_kind).ok_or_else(|| {
                            Error::new(location, "unsupported dimensional multiplication")
                        })?,
                    ),
                    Kind::Slash if right == 0.0 => {
                        return Err(Error::new(location, "division by zero"));
                    }
                    Kind::Slash => Value::Number(
                        left / right,
                        left_kind.divide(&right_kind).ok_or_else(|| {
                            Error::new(location, "unsupported dimensional division")
                        })?,
                    ),
                    Kind::Less => Value::Boolean(left < right),
                    Kind::LessEqual => Value::Boolean(left <= right),
                    Kind::Greater => Value::Boolean(left > right),
                    Kind::GreaterEqual => Value::Boolean(left >= right),
                    _ => unreachable!(),
                }
            }
        })
    }
    fn text_binary(
        &mut self,
        left: &TextValue,
        operator: &Kind,
        right: &TextValue,
        location: Location,
    ) -> Result<Value, Error> {
        if *operator == Kind::Plus {
            let length = left.text.len() + right.text.len();
            if length > MAX_STRING_BYTES {
                return Err(Error::new(location, "string exceeds 65536 UTF-8 bytes"));
            }
            self.spend(location, 1 + length.div_ceil(64))?;
            let mut text = String::with_capacity(length);
            text.push_str(&left.text);
            text.push_str(&right.text);
            return Ok(Value::Text(Rc::new(TextValue::new(text, location)?)));
        }
        self.spend(location, left.text.len().max(right.text.len()))?;
        Ok(Value::Boolean(match operator {
            Kind::EqualEqual => left.text == right.text,
            Kind::NotEqual => left.text != right.text,
            Kind::Less => left.text < right.text,
            Kind::LessEqual => left.text <= right.text,
            Kind::Greater => left.text > right.text,
            Kind::GreaterEqual => left.text >= right.text,
            _ => unreachable!("string operator was type checked"),
        }))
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
    fn resolve_types(&mut self, types: &[Type], location: Location) -> Result<Vec<Type>, Error> {
        types
            .iter()
            .map(|kind| {
                let kind = kind.substitute(&self.type_bindings, location)?;
                self.type_validator.validate(&kind, &[], location)?;
                self.spend(location, kind.nodes())?;
                Ok(kind)
            })
            .collect()
    }
    fn nominal_name(
        &mut self,
        name: &str,
        types: &[Type],
        location: Location,
    ) -> Result<String, Error> {
        let arguments = self.resolve_types(types, location)?;
        let kind = generics::nominal(name, &arguments);
        self.type_validator.validate(&kind, &[], location)?;
        Ok(kind.name())
    }
    fn function_types(
        &mut self,
        function: &Function,
        types: &[Type],
        location: Location,
    ) -> Result<HashMap<String, Type>, Error> {
        let arguments = self.resolve_types(types, location)?;
        let mapping = generics::bindings(&function.type_parameters, &arguments, location)?;
        for kind in function
            .parameters
            .iter()
            .map(|(_, kind)| kind)
            .chain(std::iter::once(&function.return_type))
        {
            let kind = kind.substitute(&mapping, location)?;
            self.type_validator.validate(&kind, &[], location)?;
        }
        Ok(mapping)
    }
    fn call(
        &mut self,
        name: &str,
        types: &[Type],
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
        if name == "len" {
            let length = match self.eval(&arguments[0])? {
                Value::Array(array) => array.values.len(),
                Value::Text(value) => value.characters,
                _ => unreachable!("len argument was type checked"),
            };
            return Ok(Some(Value::Number(length as f64, Type::Number)));
        }
        if name == "str" {
            let value = self.eval(&arguments[0])?;
            if matches!(value, Value::Text(_)) {
                return Ok(Some(value));
            }
            let text = value.display();
            self.spend(location, text.len().div_ceil(64))?;
            return Ok(Some(Value::Text(Rc::new(TextValue::new(text, location)?))));
        }
        if matches!(name, "push" | "pop") {
            return self.change_array(name, arguments, location);
        }
        if let Some((enum_name, _)) = name.rsplit_once("::") {
            if self.enumerations.contains_key(enum_name) {
                return self.make_enum(name, types, arguments, location).map(Some);
            }
        }
        if self.structures.contains_key(name) {
            let name = self.nominal_name(name, types, location)?;
            return Ok(Some(Value::Struct(Rc::new(StructValue {
                name,
                fields: BTreeMap::new(),
                cells: 1,
            }))));
        }
        if self.call_depth >= 64 {
            return Err(Error::new(location, "function call depth exceeds 64"));
        }
        let functions = self.functions;
        let function = functions
            .get(name)
            .ok_or_else(|| Error::new(location, format!("unknown function '{name}'")))?;
        let mapping = self.function_types(function, types, location)?;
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
            let caller_types = std::mem::replace(&mut self.type_bindings, mapping);
            let caller_source = self.source;
            self.source = function.source.as_deref();
            let result = self.run(&function.body);
            self.source = caller_source;
            self.scopes = caller_scopes;
            self.type_bindings = caller_types;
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
        self.enter(location).map_err(|e| e.in_source(self.source))?;
        let result = self
            .run_inner(statements)
            .map_err(|e| e.in_source(self.source));
        self.execution_depth -= 1;
        result
    }
    fn run_inner(&mut self, statements: &[Statement]) -> Result<Flow, Error> {
        for statement in statements {
            self.tick(statement.location)?;
            match &statement.kind {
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
                StatementKind::For(name, expr, body) => {
                    let flow = self.run_for(name, expr, body, statement.location)?;
                    if !matches!(flow, Flow::Next) {
                        return Ok(flow);
                    }
                }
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
                StatementKind::Match(expr, arms) => {
                    let flow = self.run_match(expr, arms)?;
                    if !matches!(flow, Flow::Next) {
                        return Ok(flow);
                    }
                }
                _ => {
                    let flow = self.run_leaf(statement)?;
                    if !matches!(flow, Flow::Next) {
                        return Ok(flow);
                    }
                }
            }
        }
        Ok(Flow::Next)
    }
    fn run_for(
        &mut self,
        name: &str,
        expr: &Expr,
        body: &[Statement],
        location: Location,
    ) -> Result<Flow, Error> {
        // Retain the initial value so writes to the source use copy-on-write.
        // Iterate text once, rather than repeatedly scanning from its start.
        match self.eval(expr)? {
            Value::Array(array) => {
                self.run_for_values(name, array.values.iter().cloned(), body, location)
            }
            Value::Text(text) => self.run_for_values(
                name,
                text.text
                    .chars()
                    .map(|character| Value::Text(Rc::new(TextValue::from_character(character)))),
                body,
                location,
            ),
            _ => unreachable!("for source was type checked"),
        }
    }

    fn run_for_values(
        &mut self,
        name: &str,
        values: impl Iterator<Item = Value>,
        body: &[Statement],
        location: Location,
    ) -> Result<Flow, Error> {
        for value in values {
            self.tick(location)?;
            self.scopes
                .push([(name.to_owned(), value)].into_iter().collect());
            let result = self.run(body);
            self.scopes.pop();
            match result? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Break => break,
                Flow::Continue | Flow::Next => {}
            }
        }
        Ok(Flow::Next)
    }

    fn make_enum(
        &mut self,
        path: &str,
        types: &[Type],
        arguments: &[Expr],
        location: Location,
    ) -> Result<Value, Error> {
        let (name, variant) = path.rsplit_once("::").unwrap();
        let path = format!("{}::{variant}", self.nominal_name(name, types, location)?);
        self.spend(location, arguments.len())?;
        let payload = arguments
            .iter()
            .map(|argument| self.eval(argument))
            .collect::<Result<Vec<_>, _>>()?;
        let cells = cells(payload.iter(), location)?;
        Ok(Value::Enum(Rc::new(EnumValue {
            path,
            payload,
            cells,
        })))
    }
    fn eval_if(
        &mut self,
        condition: &Expr,
        then_value: &Expr,
        else_value: &Expr,
        location: Location,
    ) -> Result<Value, Error> {
        self.tick(location)?;
        let selected = if self.boolean(condition)? {
            then_value
        } else {
            else_value
        };
        self.eval(selected)
    }
    fn eval_match(
        &mut self,
        subject: &Expr,
        arms: &[MatchExprArm],
        location: Location,
    ) -> Result<Value, Error> {
        self.tick(location)?;
        let Value::Enum(value) = self.eval(subject)? else {
            unreachable!("match was type checked");
        };
        for arm in arms {
            self.tick(arm.location)?;
            if variant_matches(arm.variant.as_deref(), &value.path) {
                self.spend(arm.location, arm.bindings.len())?;
                let bindings = arm
                    .bindings
                    .iter()
                    .zip(&value.payload)
                    .filter(|(name, _)| name.as_str() != "_")
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect();
                self.scopes.push(bindings);
                let result = self.eval(&arm.value);
                self.scopes.pop();
                return result;
            }
        }
        unreachable!("match was checked for exhaustiveness")
    }
    fn run_match(&mut self, expr: &Expr, arms: &[MatchArm]) -> Result<Flow, Error> {
        let Value::Enum(value) = self.eval(expr)? else {
            unreachable!("match was type checked");
        };
        for arm in arms {
            self.tick(arm.location)?;
            if variant_matches(arm.variant.as_deref(), &value.path) {
                self.spend(arm.location, arm.bindings.len())?;
                let bindings = arm
                    .bindings
                    .iter()
                    .zip(&value.payload)
                    .filter(|(name, _)| name.as_str() != "_")
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect();
                self.scopes.push(bindings);
                let result = self.run(&arm.body);
                self.scopes.pop();
                return result;
            }
        }
        unreachable!("match was checked for exhaustiveness")
    }
    // Simple statements keep their value temporaries out of nested control
    // blocks' stack frames. The execution-depth guard can then fail cleanly.
    fn run_leaf(&mut self, statement: &Statement) -> Result<Flow, Error> {
        match &statement.kind {
            StatementKind::Let(name, _, expr) => {
                let value = self.eval(expr)?;
                self.scopes.last_mut().unwrap().insert(name.clone(), value);
            }
            StatementKind::Assign(place, expr) => self.assign(place, expr, statement.location)?,
            StatementKind::Command(name, expr) if name == "print" => {
                let value = self.eval(expr)?;
                let cost = match &value {
                    Value::Text(text) => text.text.len().div_ceil(64).saturating_sub(1),
                    _ => value.cells() - 1,
                };
                self.spend(expr.location, cost)?;
                self.result.output.push(match value {
                    Value::Text(text) => text.text.clone(),
                    _ => value.display(),
                });
            }
            StatementKind::Command(name, expr) => {
                let value = self.number(expr)?;
                self.command(name, value, statement.location)?;
            }
            StatementKind::Evaluate(expr) => {
                self.eval(expr)?;
            }
            StatementKind::Call(name, types, arguments) => {
                self.call(name, types, arguments, statement.location)?;
            }
            StatementKind::Return(expr) => {
                return Ok(Flow::Return(
                    expr.as_ref().map(|expr| self.eval(expr)).transpose()?,
                ));
            }
            _ => unreachable!("control flow is handled by run_inner"),
        }
        Ok(Flow::Next)
    }
    fn read_variable(&self, name: &str, location: Location) -> Result<Value, Error> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .cloned()
            .ok_or_else(|| Error::new(location, format!("undefined variable '{name}'")))
    }

    fn change_array(
        &mut self,
        name: &str,
        arguments: &[Expr],
        location: Location,
    ) -> Result<Option<Value>, Error> {
        let (root_name, accesses) = arguments[0].target_path().unwrap();
        let mut target = self.read_variable(root_name, arguments[0].location)?;
        let mut path = Vec::new();
        // Resolve and validate indices exactly once, before the added value.
        for access in accesses {
            self.tick(access.location)?;
            match (&access.kind, target) {
                (ExprKind::Field(_, name), Value::Struct(record)) => {
                    target = record.fields[name].clone();
                    path.push(ResolvedAccess::Field(name.clone(), access.location));
                }
                (ExprKind::Index(_, index), Value::Array(array)) => {
                    let offset =
                        checked_index(self.number(index)?, array.values.len(), index.location)?;
                    target = array.values[offset].clone();
                    path.push(ResolvedAccess::Index(offset, index.location));
                }
                _ => unreachable!("array target was type checked"),
            }
        }
        drop(target);
        let added = if name == "push" {
            Some(self.eval(&arguments[1])?)
        } else {
            None
        };
        // Argument evaluation can pop/push this same variable. Reload its
        // current value and recheck the cached path before committing a change.
        let (mut root, target) = self.current_target(root_name, &path, arguments[0].location)?;
        let Value::Array(mut array) = target else {
            unreachable!("array target was type checked")
        };
        if let Some(value) = &added {
            if array.values.len() >= 10_000 {
                return Err(Error::new(location, "array exceeds 10000 elements"));
            }
            if array.cells.saturating_add(value.cells()) > MAX_VALUE_CELLS {
                return Err(Error::new(location, "aggregate value exceeds 100000 cells"));
            }
        } else if array.values.is_empty() {
            return Err(Error::new(location, "cannot pop an empty array"));
        }
        self.spend(location, array.values.len())?;
        let value = Rc::make_mut(&mut array);
        let removed = if let Some(added) = added {
            value.cells += added.cells();
            value.values.push(added);
            None
        } else {
            let removed = value.values.pop().unwrap();
            value.cells -= removed.cells();
            Some(removed)
        };
        self.update(&mut root, &path, Value::Array(array))?;
        let scope = self
            .scopes
            .iter_mut()
            .rev()
            .find(|scope| scope.contains_key(root_name))
            .unwrap();
        scope.insert(root_name.to_owned(), root);
        Ok(removed)
    }

    fn assign(&mut self, place: &Place, expr: &Expr, location: Location) -> Result<(), Error> {
        let mut target = self.read_variable(&place.name, location)?;
        let mut path = Vec::new();
        for access in &place.accesses {
            match access {
                Access::Field(name, location) => {
                    self.tick(*location)?;
                    let Value::Struct(record) = target else {
                        unreachable!()
                    };
                    target = record.fields[name].clone();
                    path.push(ResolvedAccess::Field(name.clone(), *location));
                }
                Access::Index(index, location) => {
                    self.tick(*location)?;
                    let Value::Array(array) = target else {
                        unreachable!()
                    };
                    let offset =
                        checked_index(self.number(index)?, array.values.len(), index.location)?;
                    target = array.values[offset].clone();
                    path.push(ResolvedAccess::Index(offset, *location));
                }
            }
        }
        drop(target);
        let value = self.eval(expr)?;
        let (mut root, _) = self.current_target(&place.name, &path, location)?;
        self.update(&mut root, &path, value)?;
        let scope = self
            .scopes
            .iter_mut()
            .rev()
            .find(|scope| scope.contains_key(&place.name))
            .unwrap();
        scope.insert(place.name.clone(), root);
        Ok(())
    }
    fn current_target(
        &self,
        name: &str,
        path: &[ResolvedAccess],
        location: Location,
    ) -> Result<(Value, Value), Error> {
        let root = self.read_variable(name, location)?;
        let mut target = root.clone();
        for access in path {
            target = match (access, target) {
                (ResolvedAccess::Field(name, _), Value::Struct(record)) => {
                    record.fields[name].clone()
                }
                (ResolvedAccess::Index(offset, location), Value::Array(array)) => {
                    let offset = checked_index(*offset as f64, array.values.len(), *location)?;
                    array.values[offset].clone()
                }
                _ => unreachable!("target was type checked"),
            };
        }
        Ok((root, target))
    }
    fn update(
        &mut self,
        target: &mut Value,
        path: &[ResolvedAccess],
        value: Value,
    ) -> Result<(), Error> {
        let Some((access, rest)) = path.split_first() else {
            *target = value;
            return Ok(());
        };
        match (access, target) {
            (ResolvedAccess::Field(name, location), Value::Struct(record)) => {
                self.spend(*location, record.fields.len())?;
                let record = Rc::make_mut(record);
                self.update(record.fields.get_mut(name).unwrap(), rest, value)?;
                record.cells = cells(record.fields.values(), *location)?;
            }
            (ResolvedAccess::Index(index, location), Value::Array(array)) => {
                self.spend(*location, array.values.len())?;
                let array = Rc::make_mut(array);
                self.update(&mut array.values[*index], rest, value)?;
                array.cells = cells(array.values.iter(), *location)?;
            }
            _ => unreachable!(),
        }
        Ok(())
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
            source: self.source.map(str::to_owned),
            step: self.result.steps,
        });
        Ok(())
    }
}

pub(crate) fn clean(value: f64) -> f64 {
    if value.abs() < 0.0005 { 0.0 } else { value }
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Number(f64, Type),
    Boolean(bool),
    Text(Rc<TextValue>),
    Array(Rc<ArrayValue>),
    Struct(Rc<StructValue>),
    Enum(Rc<EnumValue>),
}

#[derive(Clone, Debug, PartialEq)]
struct ArrayValue {
    values: Vec<Value>,
    cells: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct StructValue {
    name: String,
    fields: BTreeMap<String, Value>,
    cells: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct EnumValue {
    path: String,
    payload: Vec<Value>,
    cells: usize,
}

impl Value {
    fn cells(&self) -> usize {
        match self {
            Self::Text(value) => 1 + value.text.len(),
            Self::Array(array) => array.cells,
            Self::Struct(record) => record.cells,
            Self::Enum(value) => value.cells,
            _ => 1,
        }
    }
    fn display(&self) -> String {
        match self {
            Self::Number(value, kind) => format!("{value}{}", kind.suffix()),
            Self::Boolean(value) => value.to_string(),
            Self::Text(value) => format!("{:?}", value.text),
            Self::Array(array) => format!(
                "[{}]",
                array
                    .values
                    .iter()
                    .map(Value::display)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Enum(value) => {
                if value.payload.is_empty() {
                    value.path.clone()
                } else {
                    format!(
                        "{}({})",
                        value.path,
                        value
                            .payload
                            .iter()
                            .map(Value::display)
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            }
            Self::Struct(record) => format!(
                "{}({})",
                record.name,
                record
                    .fields
                    .iter()
                    .map(|(name, value)| format!("{name}: {}", value.display()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
    fn quantity(self, location: Location) -> Result<(f64, Type), Error> {
        match self {
            Self::Number(value, kind) => Ok((value, kind)),
            _ => Err(Error::new(location, "expected number or quantity")),
        }
    }
    fn number(self, location: Location) -> Result<f64, Error> {
        match self {
            Self::Number(value, _) => Ok(value),
            _ => Err(Error::new(location, "expected number")),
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

fn cells<'a>(values: impl Iterator<Item = &'a Value>, location: Location) -> Result<usize, Error> {
    let mut size: usize = 1;
    for value in values {
        size = size.saturating_add(value.cells());
        if size > MAX_VALUE_CELLS {
            return Err(Error::new(location, "aggregate value exceeds 100000 cells"));
        }
    }
    Ok(size)
}

fn checked_index(value: f64, length: usize, location: Location) -> Result<usize, Error> {
    checked_index_kind(value, length, location, "array")
}

fn checked_index_kind(
    value: f64,
    length: usize,
    location: Location,
    kind: &str,
) -> Result<usize, Error> {
    if length == 0 {
        return Err(Error::new(
            location,
            format!("cannot index an empty {kind}"),
        ));
    }
    if value < 0.0 || value.fract() != 0.0 || value >= length as f64 {
        return Err(Error::new(
            location,
            format!(
                "{kind} index must be an integer from 0 to {} (length {length})",
                length.saturating_sub(1)
            ),
        ));
    }
    Ok(value as usize)
}

enum ResolvedAccess {
    Field(String, Location),
    Index(usize, Location),
}
