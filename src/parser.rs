use crate::{
    Error, Location,
    lexer::{Kind, Token, lex},
};
use std::collections::HashMap;

#[derive(Debug)]
pub struct Program {
    pub(crate) statements: Vec<Statement>,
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
    If(Expr, Vec<Statement>, Vec<Statement>),
    Command(String, Expr),
    PrintText(String),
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
    Boolean(bool),
    Variable(String),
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
    let statements = parser.block(false, 0)?;
    validate(&statements, &mut vec![HashMap::new()])?;
    Ok(Program { statements })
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
                "let" | "repeat" | "if" | "else" | "true" | "false"
            ) {
                return Err(Error::new(
                    token.location,
                    "reserved keyword cannot be a variable name",
                ));
            }
            Ok(name)
        } else {
            Err(Error::new(token.location, "expected variable name"))
        }
    }
    fn block(&mut self, nested: bool, depth: usize) -> Result<Vec<Statement>, Error> {
        if depth > 64 {
            return Err(Error::new(self.peek().location, "block nesting exceeds 64"));
        }
        let mut statements = Vec::new();
        loop {
            match self.peek().kind {
                Kind::Eof if nested => {
                    return Err(Error::new(self.peek().location, "expected '}'"));
                }
                Kind::Eof => break,
                Kind::RightBrace if nested => {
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
                StatementKind::Repeat(count, self.block(true, depth + 1)?)
            }
            "if" => {
                let condition = self.expr(0, 0)?;
                self.expect(Kind::LeftBrace, "'{'")?;
                let then_body = self.block(true, depth + 1)?;
                let else_body = if self.peek().kind == Kind::Name("else".into()) {
                    self.take();
                    if self.peek().kind == Kind::Name("if".into()) {
                        vec![self.statement(depth + 1)?]
                    } else {
                        self.expect(Kind::LeftBrace, "'{' or 'if'")?;
                        self.block(true, depth + 1)?
                    }
                } else {
                    Vec::new()
                };
                StatementKind::If(condition, then_body, else_body)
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
                if !matches!(name.as_str(), "move" | "turn" | "wait" | "speed" | "print") {
                    return Err(Error::new(
                        token.location,
                        format!("unknown command '{name}'"),
                    ));
                }
                self.expect(Kind::LeftParen, "'('")?;
                let command = if name == "print" && matches!(self.peek().kind, Kind::Text(_)) {
                    let Kind::Text(text) = self.take().kind else {
                        unreachable!()
                    };
                    StatementKind::PrintText(text)
                } else {
                    StatementKind::Command(name, self.expr(0, 0)?)
                };
                self.expect(Kind::RightParen, "')'")?;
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
            Kind::Name(name) if name == "true" || name == "false" => Expr {
                location: token.location,
                kind: ExprKind::Boolean(name == "true"),
                height: 1,
            },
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Type {
    Number,
    Boolean,
}

type Scopes = Vec<HashMap<String, Type>>;

fn require(actual: Type, expected: Type, location: Location) -> Result<(), Error> {
    if actual == expected {
        Ok(())
    } else {
        let expected = match expected {
            Type::Number => "number",
            Type::Boolean => "boolean",
        };
        Err(Error::new(location, format!("expected {expected}")))
    }
}

fn validate(statements: &[Statement], scopes: &mut Scopes) -> Result<(), Error> {
    for statement in statements {
        match &statement.kind {
            StatementKind::Let(name, expr) => {
                let kind = validate_expr(expr, scopes)?;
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
                require(validate_expr(expr, scopes)?, expected, expr.location)?;
            }
            StatementKind::Repeat(expr, body) => {
                require(validate_expr(expr, scopes)?, Type::Number, expr.location)?;
                validate_block(body, scopes)?;
            }
            StatementKind::If(expr, then_body, else_body) => {
                require(validate_expr(expr, scopes)?, Type::Boolean, expr.location)?;
                validate_block(then_body, scopes)?;
                validate_block(else_body, scopes)?;
            }
            StatementKind::Command(name, expr) => {
                let kind = validate_expr(expr, scopes)?;
                if name != "print" {
                    require(kind, Type::Number, expr.location)?;
                }
            }
            StatementKind::PrintText(_) => {}
        }
    }
    Ok(())
}

fn validate_block(body: &[Statement], scopes: &mut Scopes) -> Result<(), Error> {
    scopes.push(HashMap::new());
    let result = validate(body, scopes);
    scopes.pop();
    result
}

fn validate_expr(expr: &Expr, scopes: &Scopes) -> Result<Type, Error> {
    match &expr.kind {
        ExprKind::Number(_) => Ok(Type::Number),
        ExprKind::Boolean(_) => Ok(Type::Boolean),
        ExprKind::Variable(name) => scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .copied()
            .ok_or_else(|| Error::new(expr.location, format!("undefined variable '{name}'"))),
        ExprKind::Negate(inner) | ExprKind::Positive(inner) => {
            require(validate_expr(inner, scopes)?, Type::Number, expr.location)?;
            Ok(Type::Number)
        }
        ExprKind::Not(inner) => {
            require(validate_expr(inner, scopes)?, Type::Boolean, expr.location)?;
            Ok(Type::Boolean)
        }
        ExprKind::Binary(left, operator, right) => {
            let left_type = validate_expr(left, scopes)?;
            let right_type = validate_expr(right, scopes)?;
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
                _ => {
                    require(left_type, Type::Number, left.location)?;
                    require(right_type, Type::Number, right.location)?;
                    if matches!(
                        operator,
                        Kind::Less | Kind::LessEqual | Kind::Greater | Kind::GreaterEqual
                    ) {
                        Ok(Type::Boolean)
                    } else {
                        Ok(Type::Number)
                    }
                }
            }
        }
    }
}
