use crate::{
    Error, Location,
    builtins::sensor_type,
    lexer::{Kind, Token, lex},
    types::Type,
};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug)]
pub struct Program {
    pub(crate) statements: Vec<Statement>,
    pub(crate) functions: BTreeMap<String, Function>,
}

#[derive(Debug)]
pub(crate) struct Function {
    pub location: Location,
    pub parameters: Vec<(String, Type)>,
    pub return_type: Type,
    pub body: Vec<Statement>,
}

#[derive(Debug)]
pub(crate) struct Statement {
    pub location: Location,
    pub kind: StatementKind,
}

#[derive(Debug)]
pub(crate) enum StatementKind {
    Let(String, Expr),
    Assign(String, Expr),
    Repeat(Expr, Vec<Statement>),
    While(Expr, Vec<Statement>),
    Break,
    Continue,
    If(Expr, Vec<Statement>, Vec<Statement>),
    Command(String, Expr),
    PrintText(String),
    Call(String, Vec<Expr>),
    Return(Option<Expr>),
}

#[derive(Debug)]
pub(crate) struct Expr {
    pub location: Location,
    pub kind: ExprKind,
    height: usize,
}

#[derive(Debug)]
pub(crate) enum ExprKind {
    Number(f64),
    Quantity(f64, Type),
    Boolean(bool),
    Variable(String),
    Call(String, Vec<Expr>),
    Negate(Box<Expr>),
    Positive(Box<Expr>),
    Not(Box<Expr>),
    Binary(Box<Expr>, Kind, Box<Expr>),
}

/// Parse syntax and validate bindings and types, including unexecuted branches.
pub fn parse(source: &str) -> Result<Program, Error> {
    let mut parser = Parser {
        tokens: lex(source)?,
        cursor: 0,
    };
    let mut statements = Vec::new();
    let mut functions = BTreeMap::new();
    while parser.peek().kind != Kind::Eof {
        if parser.peek().kind == Kind::Name("fn".into()) {
            let (name, function) = parser.function()?;
            if functions.contains_key(&name) {
                return Err(Error::new(
                    function.location,
                    format!("function '{name}' already defined"),
                ));
            }
            functions.insert(name, function);
        } else {
            statements.push(parser.statement(0)?);
        }
    }
    validate(&statements, &mut vec![HashMap::new()], &functions, None, 0)?;
    for (name, function) in &functions {
        let mut scopes = vec![function.parameters.iter().cloned().collect()];
        let returns = validate(
            &function.body,
            &mut scopes,
            &functions,
            Some(function.return_type),
            0,
        )?;
        if function.return_type != Type::Void && !returns {
            return Err(Error::new(
                function.location,
                format!("function '{name}' must return a value on every path"),
            ));
        }
    }
    Ok(Program {
        statements,
        functions,
    })
}

struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.cursor]
    }
    fn take(&mut self) -> Token {
        let token = self.peek().clone();
        if token.kind != Kind::Eof {
            self.cursor += 1;
        }
        token
    }
    fn expect(&mut self, kind: Kind, label: &str) -> Result<(), Error> {
        if self.peek().kind != kind {
            return Err(Error::new(
                self.peek().location,
                format!("expected {label}"),
            ));
        }
        self.take();
        Ok(())
    }
    fn name(&mut self) -> Result<String, Error> {
        let token = self.take();
        if let Kind::Name(name) = token.kind {
            if matches!(
                name.as_str(),
                "let"
                    | "repeat"
                    | "if"
                    | "else"
                    | "true"
                    | "false"
                    | "fn"
                    | "return"
                    | "while"
                    | "break"
                    | "continue"
            ) {
                return Err(Error::new(
                    token.location,
                    "reserved keyword cannot be an identifier",
                ));
            }
            Ok(name)
        } else {
            Err(Error::new(token.location, "expected identifier"))
        }
    }
    fn function(&mut self) -> Result<(String, Function), Error> {
        let location = self.take().location;
        let name = self.name()?;
        if is_command(&name) || sensor_type(&name).is_some() {
            return Err(Error::new(
                location,
                "function name conflicts with a built-in command or sensor",
            ));
        }
        self.expect(Kind::LeftParen, "'('")?;
        let mut parameters = Vec::new();
        if self.peek().kind != Kind::RightParen {
            loop {
                let parameter_location = self.peek().location;
                let parameter = self.name()?;
                if parameters.iter().any(|(name, _)| name == &parameter) {
                    return Err(Error::new(
                        parameter_location,
                        format!("duplicate parameter '{parameter}'"),
                    ));
                }
                self.expect(Kind::Colon, "':'")?;
                let kind = self.type_name()?;
                parameters.push((parameter, kind));
                if parameters.len() > 64 {
                    return Err(Error::new(
                        parameter_location,
                        "function exceeds 64 parameters",
                    ));
                }
                if self.peek().kind != Kind::Comma {
                    break;
                }
                self.take();
            }
        }
        self.expect(Kind::RightParen, "')'")?;
        let return_type = if self.peek().kind == Kind::Arrow {
            self.take();
            self.type_name()?
        } else {
            Type::Void
        };
        self.expect(Kind::LeftBrace, "'{'")?;
        let body = self.block(1)?;
        Ok((
            name,
            Function {
                location,
                parameters,
                return_type,
                body,
            },
        ))
    }
    fn type_name(&mut self) -> Result<Type, Error> {
        let token = self.take();
        match token.kind {
            Kind::Name(name) if name == "number" => Ok(Type::Number),
            Kind::Name(name) if name == "bool" => Ok(Type::Boolean),
            Kind::Name(name) if name == "distance" => Ok(Type::Distance),
            Kind::Name(name) if name == "duration" => Ok(Type::Duration),
            Kind::Name(name) if name == "angle" => Ok(Type::Angle),
            Kind::Name(name) if name == "speed" => Ok(Type::Speed),
            _ => Err(Error::new(
                token.location,
                "expected type 'number', 'bool', 'distance', 'duration', 'angle', or 'speed'",
            )),
        }
    }
    fn arguments(&mut self, depth: usize) -> Result<Vec<Expr>, Error> {
        self.expect(Kind::LeftParen, "'('")?;
        let mut arguments = Vec::new();
        if self.peek().kind != Kind::RightParen {
            loop {
                arguments.push(self.expr(0, depth)?);
                if arguments.len() > 64 {
                    return Err(Error::new(
                        self.peek().location,
                        "call exceeds 64 arguments",
                    ));
                }
                if self.peek().kind != Kind::Comma {
                    break;
                }
                self.take();
            }
        }
        self.expect(Kind::RightParen, "')'")?;
        Ok(arguments)
    }
    fn block(&mut self, depth: usize) -> Result<Vec<Statement>, Error> {
        if depth > 64 {
            return Err(Error::new(self.peek().location, "block nesting exceeds 64"));
        }
        let mut statements = Vec::new();
        loop {
            match self.peek().kind {
                Kind::Eof => {
                    return Err(Error::new(self.peek().location, "expected '}'"));
                }
                Kind::RightBrace => {
                    self.take();
                    break;
                }
                _ => statements.push(self.statement(depth)?),
            }
        }
        Ok(statements)
    }
    fn statement(&mut self, depth: usize) -> Result<Statement, Error> {
        if depth > 64 {
            return Err(Error::new(self.peek().location, "block nesting exceeds 64"));
        }
        let token = self.take();
        let Kind::Name(name) = token.kind else {
            return Err(Error::new(token.location, "expected statement"));
        };
        let kind = match name.as_str() {
            "let" => {
                let variable = self.name()?;
                self.expect(Kind::Equal, "'='")?;
                let expr = self.expr(0, 0)?;
                self.expect(Kind::Semicolon, "';'")?;
                StatementKind::Let(variable, expr)
            }
            "repeat" => {
                let count = self.expr(0, 0)?;
                self.expect(Kind::LeftBrace, "'{'")?;
                StatementKind::Repeat(count, self.block(depth + 1)?)
            }
            "while" => {
                let condition = self.expr(0, 0)?;
                self.expect(Kind::LeftBrace, "'{'")?;
                StatementKind::While(condition, self.block(depth + 1)?)
            }
            "break" | "continue" => {
                self.expect(Kind::Semicolon, "';'")?;
                if name == "break" {
                    StatementKind::Break
                } else {
                    StatementKind::Continue
                }
            }
            "if" => {
                let condition = self.expr(0, 0)?;
                self.expect(Kind::LeftBrace, "'{'")?;
                let then_body = self.block(depth + 1)?;
                let else_body = if self.peek().kind == Kind::Name("else".into()) {
                    self.take();
                    if self.peek().kind == Kind::Name("if".into()) {
                        vec![self.statement(depth + 1)?]
                    } else {
                        self.expect(Kind::LeftBrace, "'{' or 'if'")?;
                        self.block(depth + 1)?
                    }
                } else {
                    Vec::new()
                };
                StatementKind::If(condition, then_body, else_body)
            }
            "fn" => {
                return Err(Error::new(
                    token.location,
                    "functions may only be declared at top level",
                ));
            }
            "return" => {
                let value = if self.peek().kind == Kind::Semicolon {
                    None
                } else {
                    Some(self.expr(0, 0)?)
                };
                self.expect(Kind::Semicolon, "';'")?;
                StatementKind::Return(value)
            }
            "else" | "true" | "false" => {
                return Err(Error::new(
                    token.location,
                    "expected statement, found reserved keyword",
                ));
            }
            _ if self.peek().kind == Kind::Equal => {
                self.take();
                let expr = self.expr(0, 0)?;
                self.expect(Kind::Semicolon, "';'")?;
                StatementKind::Assign(name, expr)
            }
            _ => {
                let command = if name == "print"
                    && self
                        .tokens
                        .get(self.cursor + 1)
                        .is_some_and(|token| matches!(token.kind, Kind::Text(_)))
                {
                    self.expect(Kind::LeftParen, "'('")?;
                    let Kind::Text(text) = self.take().kind else {
                        unreachable!()
                    };
                    self.expect(Kind::RightParen, "')'")?;
                    StatementKind::PrintText(text)
                } else {
                    let mut arguments = self.arguments(0)?;
                    if is_command(&name) {
                        if arguments.len() != 1 {
                            return Err(Error::new(
                                token.location,
                                format!("command '{name}' expects 1 argument"),
                            ));
                        }
                        StatementKind::Command(name, arguments.remove(0))
                    } else {
                        StatementKind::Call(name, arguments)
                    }
                };
                self.expect(Kind::Semicolon, "';'")?;
                command
            }
        };
        Ok(Statement {
            location: token.location,
            kind,
        })
    }
    fn expr(&mut self, min_bp: u8, depth: usize) -> Result<Expr, Error> {
        if depth > 128 {
            return Err(Error::new(
                self.peek().location,
                "expression nesting exceeds 128",
            ));
        }
        let token = self.take();
        let mut left = match token.kind {
            Kind::Number(number) => Expr {
                location: token.location,
                kind: ExprKind::Number(number),
                height: 1,
            },
            Kind::Quantity(value, kind) => Expr {
                location: token.location,
                kind: ExprKind::Quantity(value, kind),
                height: 1,
            },
            Kind::Name(name) if name == "true" || name == "false" => Expr {
                location: token.location,
                kind: ExprKind::Boolean(name == "true"),
                height: 1,
            },
            Kind::Name(name) if self.peek().kind == Kind::LeftParen => {
                let arguments = self.arguments(depth + 1)?;
                let height = 1 + arguments.iter().map(|expr| expr.height).max().unwrap_or(0);
                Expr {
                    location: token.location,
                    kind: ExprKind::Call(name, arguments),
                    height,
                }
            }
            Kind::Name(name) => Expr {
                location: token.location,
                kind: ExprKind::Variable(name),
                height: 1,
            },
            Kind::Minus => {
                let inner = self.expr(13, depth + 1)?;
                let height = inner.height + 1;
                Expr {
                    location: token.location,
                    kind: ExprKind::Negate(Box::new(inner)),
                    height,
                }
            }
            Kind::Plus | Kind::Bang => {
                let inner = self.expr(13, depth + 1)?;
                let height = inner.height + 1;
                let kind = if token.kind == Kind::Plus {
                    ExprKind::Positive(Box::new(inner))
                } else {
                    ExprKind::Not(Box::new(inner))
                };
                Expr {
                    location: token.location,
                    kind,
                    height,
                }
            }
            Kind::LeftParen => {
                let inner = self.expr(0, depth + 1)?;
                self.expect(Kind::RightParen, "')'")?;
                inner
            }
            _ => {
                return Err(Error::new(
                    token.location,
                    "expected number, variable, or expression",
                ));
            }
        };
        loop {
            let (lbp, rbp) = match self.peek().kind {
                Kind::Or => (1, 2),
                Kind::And => (3, 4),
                Kind::EqualEqual | Kind::NotEqual => (5, 6),
                Kind::Less | Kind::LessEqual | Kind::Greater | Kind::GreaterEqual => (7, 8),
                Kind::Plus | Kind::Minus => (9, 10),
                Kind::Star | Kind::Slash => (11, 12),
                _ => break,
            };
            if lbp < min_bp {
                break;
            }
            let operator = self.take();
            let right = self.expr(rbp, depth + 1)?;
            let height = 1 + left.height.max(right.height);
            if height > 128 {
                return Err(Error::new(
                    operator.location,
                    "expression nesting exceeds 128",
                ));
            }
            left = Expr {
                location: operator.location,
                kind: ExprKind::Binary(Box::new(left), operator.kind, Box::new(right)),
                height,
            };
        }
        if left.height > 128 {
            return Err(Error::new(left.location, "expression nesting exceeds 128"));
        }
        Ok(left)
    }
}

type Scopes = Vec<HashMap<String, Type>>;

fn require(actual: Type, expected: Type, location: Location) -> Result<(), Error> {
    if actual == expected {
        Ok(())
    } else {
        Err(Error::new(
            location,
            format!("expected {}, got {}", expected.name(), actual.name()),
        ))
    }
}

fn validate(
    statements: &[Statement],
    scopes: &mut Scopes,
    functions: &BTreeMap<String, Function>,
    return_type: Option<Type>,
    loop_depth: usize,
) -> Result<bool, Error> {
    let mut returns = false;
    for statement in statements {
        match &statement.kind {
            StatementKind::Let(name, expr) => {
                let kind = validate_expr(expr, scopes, functions)?;
                if scopes
                    .last_mut()
                    .unwrap()
                    .insert(name.clone(), kind)
                    .is_some()
                {
                    return Err(Error::new(
                        statement.location,
                        format!("variable '{name}' already declared in this scope"),
                    ));
                }
            }
            StatementKind::Assign(name, expr) => {
                let expected = *scopes
                    .iter()
                    .rev()
                    .find_map(|scope| scope.get(name))
                    .ok_or_else(|| {
                        Error::new(statement.location, format!("undefined variable '{name}'"))
                    })?;
                require(
                    validate_expr(expr, scopes, functions)?,
                    expected,
                    expr.location,
                )?;
            }
            StatementKind::Repeat(expr, body) => {
                require(
                    validate_expr(expr, scopes, functions)?,
                    Type::Number,
                    expr.location,
                )?;
                validate_block(body, scopes, functions, return_type, loop_depth + 1)?;
            }
            StatementKind::While(expr, body) => {
                require(
                    validate_expr(expr, scopes, functions)?,
                    Type::Boolean,
                    expr.location,
                )?;
                validate_block(body, scopes, functions, return_type, loop_depth + 1)?;
            }
            StatementKind::Break | StatementKind::Continue => {
                if loop_depth == 0 {
                    return Err(Error::new(
                        statement.location,
                        "break and continue are only allowed inside a loop in the same function",
                    ));
                }
            }
            StatementKind::If(expr, then_body, else_body) => {
                require(
                    validate_expr(expr, scopes, functions)?,
                    Type::Boolean,
                    expr.location,
                )?;
                let then_returns =
                    validate_block(then_body, scopes, functions, return_type, loop_depth)?;
                let else_returns =
                    validate_block(else_body, scopes, functions, return_type, loop_depth)?;
                returns |= then_returns && else_returns;
            }
            StatementKind::Command(name, expr) => {
                let kind = validate_expr(expr, scopes, functions)?;
                if name != "print" {
                    let expected = match name.as_str() {
                        "move" => Type::Distance,
                        "wait" => Type::Duration,
                        "turn" => Type::Angle,
                        "speed" => Type::Speed,
                        _ => unreachable!(),
                    };
                    if kind != Type::Number && kind != expected {
                        return Err(Error::new(
                            expr.location,
                            format!(
                                "expected number or {}, got {}",
                                expected.name(),
                                kind.name()
                            ),
                        ));
                    }
                }
            }
            StatementKind::Call(name, arguments) => {
                validate_call(name, arguments, statement.location, scopes, functions)?;
            }
            StatementKind::Return(value) => {
                let expected = return_type.ok_or_else(|| {
                    Error::new(
                        statement.location,
                        "return is only allowed inside a function",
                    )
                })?;
                match (expected, value) {
                    (Type::Void, None) => {}
                    (Type::Void, Some(_)) => {
                        return Err(Error::new(
                            statement.location,
                            "function without a return type cannot return a value",
                        ));
                    }
                    (_, Some(expr)) => require(
                        validate_expr(expr, scopes, functions)?,
                        expected,
                        expr.location,
                    )?,
                    (_, None) => {
                        return Err(Error::new(statement.location, "expected return value"));
                    }
                }
                returns = true;
            }
            StatementKind::PrintText(_) => {}
        }
    }
    Ok(returns)
}

fn validate_block(
    body: &[Statement],
    scopes: &mut Scopes,
    functions: &BTreeMap<String, Function>,
    return_type: Option<Type>,
    loop_depth: usize,
) -> Result<bool, Error> {
    scopes.push(HashMap::new());
    let result = validate(body, scopes, functions, return_type, loop_depth);
    scopes.pop();
    result
}

fn validate_expr(
    expr: &Expr,
    scopes: &Scopes,
    functions: &BTreeMap<String, Function>,
) -> Result<Type, Error> {
    match &expr.kind {
        ExprKind::Number(_) => Ok(Type::Number),
        ExprKind::Quantity(_, kind) => Ok(*kind),
        ExprKind::Boolean(_) => Ok(Type::Boolean),
        ExprKind::Call(name, arguments) => {
            let kind = validate_call(name, arguments, expr.location, scopes, functions)?;
            if kind == Type::Void {
                return Err(Error::new(
                    expr.location,
                    format!("function '{name}' does not return a value"),
                ));
            }
            Ok(kind)
        }
        ExprKind::Variable(name) => scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .copied()
            .ok_or_else(|| Error::new(expr.location, format!("undefined variable '{name}'"))),
        ExprKind::Negate(inner) | ExprKind::Positive(inner) => {
            let kind = validate_expr(inner, scopes, functions)?;
            require_numeric(kind, expr.location)?;
            Ok(kind)
        }
        ExprKind::Not(inner) => {
            require(
                validate_expr(inner, scopes, functions)?,
                Type::Boolean,
                expr.location,
            )?;
            Ok(Type::Boolean)
        }
        ExprKind::Binary(left, operator, right) => {
            let left_type = validate_expr(left, scopes, functions)?;
            let right_type = validate_expr(right, scopes, functions)?;
            match operator {
                Kind::EqualEqual | Kind::NotEqual => {
                    require(right_type, left_type, right.location)?;
                    Ok(Type::Boolean)
                }
                Kind::And | Kind::Or => {
                    require(left_type, Type::Boolean, left.location)?;
                    require(right_type, Type::Boolean, right.location)?;
                    Ok(Type::Boolean)
                }
                Kind::Star | Kind::Slash => {
                    require_numeric(left_type, left.location)?;
                    require_numeric(right_type, right.location)?;
                    let kind = if *operator == Kind::Star {
                        left_type.multiply(right_type)
                    } else {
                        left_type.divide(right_type)
                    };
                    kind.ok_or_else(|| {
                        Error::new(
                            expr.location,
                            format!(
                                "unsupported dimensional arithmetic between {} and {}",
                                left_type.name(),
                                right_type.name()
                            ),
                        )
                    })
                }
                _ => {
                    require_numeric(left_type, left.location)?;
                    require_numeric(right_type, right.location)?;
                    require(right_type, left_type, right.location)?;
                    if matches!(
                        operator,
                        Kind::Less | Kind::LessEqual | Kind::Greater | Kind::GreaterEqual
                    ) {
                        Ok(Type::Boolean)
                    } else {
                        Ok(left_type)
                    }
                }
            }
        }
    }
}

fn is_command(name: &str) -> bool {
    matches!(name, "move" | "turn" | "wait" | "speed" | "print")
}

fn validate_call(
    name: &str,
    arguments: &[Expr],
    location: Location,
    scopes: &Scopes,
    functions: &BTreeMap<String, Function>,
) -> Result<Type, Error> {
    if let Some(kind) = sensor_type(name) {
        if !arguments.is_empty() {
            return Err(Error::new(
                location,
                format!(
                    "sensor '{name}' expects 0 arguments, got {}",
                    arguments.len()
                ),
            ));
        }
        return Ok(kind);
    }
    let function = functions
        .get(name)
        .ok_or_else(|| Error::new(location, format!("unknown function '{name}'")))?;
    if arguments.len() != function.parameters.len() {
        return Err(Error::new(
            location,
            format!(
                "function '{name}' expects {} arguments, got {}",
                function.parameters.len(),
                arguments.len()
            ),
        ));
    }
    for (argument, (_, expected)) in arguments.iter().zip(&function.parameters) {
        require(
            validate_expr(argument, scopes, functions)?,
            *expected,
            argument.location,
        )?;
    }
    Ok(function.return_type)
}

fn require_numeric(kind: Type, location: Location) -> Result<(), Error> {
    if kind.numeric() {
        Ok(())
    } else {
        Err(Error::new(location, "expected number or quantity"))
    }
}
