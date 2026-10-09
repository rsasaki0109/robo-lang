use crate::{
    Error, Location,
    builtins::{is_builtin, is_command},
    checker,
    lexer::{Kind, Token, lex},
    text::TextValue,
    types::Type,
};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Debug)]
pub struct Program {
    pub(crate) source: Option<String>,
    pub(crate) statements: Vec<Statement>,
    pub(crate) functions: BTreeMap<String, Function>,
    pub(crate) structures: BTreeMap<String, Structure>,
    pub(crate) enumerations: BTreeMap<String, Enumeration>,
}

#[derive(Debug)]
pub(crate) struct Structure {
    pub source: Option<String>,
    pub location: Location,
    pub type_parameters: Vec<String>,
    pub fields: Vec<(String, Type)>,
}

#[derive(Debug)]
pub(crate) struct Enumeration {
    pub source: Option<String>,
    pub location: Location,
    pub type_parameters: Vec<String>,
    pub variants: BTreeMap<String, Vec<Type>>,
}

#[derive(Debug)]
pub(crate) struct MatchArm {
    pub location: Location,
    /// None denotes a wildcard arm; otherwise a fully qualified variant path.
    pub variant: Option<String>,
    pub bindings: Vec<String>,
    pub body: Vec<Statement>,
}

#[derive(Debug)]
pub(crate) struct MatchExprArm {
    pub location: Location,
    pub variant: Option<String>,
    pub bindings: Vec<String>,
    pub value: Expr,
}

#[derive(Debug)]
pub(crate) struct Place {
    pub name: String,
    pub accesses: Vec<Access>,
}

#[derive(Debug)]
pub(crate) enum Access {
    Field(String, Location),
    Index(Expr, Location),
}

#[derive(Debug)]
pub(crate) struct Function {
    pub source: Option<String>,
    pub location: Location,
    pub type_parameters: Vec<String>,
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
    Let(String, Option<Type>, Expr),
    Assign(Place, Expr),
    Repeat(Expr, Vec<Statement>),
    While(Expr, Vec<Statement>),
    For(String, Expr, Vec<Statement>),
    Break,
    Continue,
    If(Expr, Vec<Statement>, Vec<Statement>),
    Match(Expr, Vec<MatchArm>),
    Command(String, Expr),
    Call(String, Vec<Type>, Vec<Expr>),
    Evaluate(Expr),
    Return(Option<Expr>),
}

#[derive(Debug)]
pub(crate) struct Expr {
    pub location: Location,
    pub kind: ExprKind,
    height: usize,
}

impl Expr {
    /// A writable variable and its field/index expressions, ordered from root.
    pub fn target_path(&self) -> Option<(&str, Vec<&Expr>)> {
        let mut base = self;
        let mut accesses = Vec::new();
        loop {
            match &base.kind {
                ExprKind::Variable(name) => {
                    accesses.reverse();
                    return Some((name, accesses));
                }
                ExprKind::Field(inner, _) | ExprKind::Index(inner, _) => {
                    accesses.push(base);
                    base = inner;
                }
                _ => return None,
            }
        }
    }
}

#[derive(Debug)]
pub(crate) enum ExprKind {
    Number(f64),
    Quantity(f64, Type),
    Boolean(bool),
    Text(Rc<TextValue>),
    Variable(String),
    Variant(String, Vec<Type>),
    Call(String, Vec<Type>, Vec<Expr>),
    Construct(String, Vec<Type>, Vec<(String, Expr)>),
    Array(Vec<Expr>),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Negate(Box<Expr>),
    Positive(Box<Expr>),
    Not(Box<Expr>),
    Binary(Box<Expr>, Kind, Box<Expr>),
    Match(Box<Expr>, Vec<MatchExprArm>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
}

/// Parse syntax and validate bindings and types, including unexecuted branches.
pub fn parse(source: &str) -> Result<Program, Error> {
    let mut parsed = parse_module(source)?;
    if let Some(import) = parsed.imports.first() {
        return Err(Error::new(
            import.location,
            "imports require parse_file or parse_with_loader",
        ));
    }
    checker::check(&mut parsed.program)?;
    Ok(parsed.program)
}

pub(crate) struct Import {
    pub location: Location,
    pub path: String,
    pub alias: String,
}

pub(crate) struct ParsedModule {
    pub program: Program,
    pub imports: Vec<Import>,
    pub tokens: usize,
}

pub(crate) fn parse_module(source: &str) -> Result<ParsedModule, Error> {
    let mut parser = Parser {
        tokens: lex(source)?,
        cursor: 0,
        active_parameters: Vec::new(),
    };
    let tokens = parser.tokens.len() - 1;
    let mut imports = Vec::new();
    let mut statements = Vec::new();
    let mut functions = BTreeMap::new();
    let mut structures = BTreeMap::new();
    let mut enumerations = BTreeMap::new();
    while parser.peek().kind != Kind::Eof {
        if parser.peek().kind == Kind::Name("import".into()) {
            let location = parser.take().location;
            let Kind::Text(path) = parser.take().kind else {
                return Err(Error::new(location, "expected quoted import path"));
            };
            if path.is_empty() || path.contains('\0') {
                return Err(Error::new(
                    location,
                    "import path must be nonempty and contain no NUL",
                ));
            }
            parser.expect(Kind::Name("as".into()), "'as'")?;
            let alias = parser.name()?;
            parser.expect(Kind::Semicolon, "';'")?;
            imports.push(Import {
                location,
                path,
                alias,
            });
        } else if parser.peek().kind == Kind::Name("fn".into()) {
            let (name, function) = parser.function()?;
            if functions.contains_key(&name) {
                return Err(Error::new(
                    function.location,
                    format!("function '{name}' already defined"),
                ));
            }
            functions.insert(name, function);
        } else if parser.peek().kind == Kind::Name("struct".into()) {
            let (name, structure) = parser.structure()?;
            if structures.contains_key(&name) {
                return Err(Error::new(
                    structure.location,
                    format!("struct '{name}' already defined"),
                ));
            }
            structures.insert(name, structure);
        } else if parser.peek().kind == Kind::Name("enum".into()) {
            let (name, enumeration) = parser.enumeration()?;
            if enumerations.contains_key(&name) {
                return Err(Error::new(
                    enumeration.location,
                    format!("enum '{name}' already defined"),
                ));
            }
            enumerations.insert(name, enumeration);
        } else {
            statements.push(parser.statement(0)?);
        }
    }
    let program = Program {
        source: None,
        statements,
        functions,
        structures,
        enumerations,
    };
    Ok(ParsedModule {
        program,
        imports,
        tokens,
    })
}

struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
    active_parameters: Vec<String>,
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
                    | "for"
                    | "in"
                    | "break"
                    | "continue"
                    | "struct"
                    | "import"
                    | "as"
                    | "enum"
                    | "match"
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
    fn qualified_tail(&mut self, mut name: String) -> Result<String, Error> {
        while self.peek().kind == Kind::DoubleColon {
            self.take();
            name.push_str("::");
            name.push_str(&self.name()?);
        }
        Ok(name)
    }
    fn generic_parameters(&mut self) -> Result<Vec<String>, Error> {
        if self.peek().kind != Kind::Less {
            return Ok(Vec::new());
        }
        let location = self.take().location;
        let mut names = Vec::new();
        loop {
            let name = self.name()?;
            if is_builtin(&name)
                || matches!(
                    name.as_str(),
                    "number" | "bool" | "string" | "distance" | "duration" | "angle"
                )
            {
                return Err(Error::new(
                    location,
                    "type parameter conflicts with a built-in name",
                ));
            }
            if names.contains(&name) {
                return Err(Error::new(
                    location,
                    format!("duplicate type parameter '{name}'"),
                ));
            }
            names.push(name);
            if names.len() > 16 {
                return Err(Error::new(
                    location,
                    "definition exceeds 16 type parameters",
                ));
            }
            if self.peek().kind != Kind::Comma {
                break;
            }
            self.take();
            if self.peek().kind == Kind::Greater {
                break;
            }
        }
        self.expect(Kind::Greater, "'>'")?;
        Ok(names)
    }
    fn type_arguments(&mut self, depth: usize) -> Result<Vec<Type>, Error> {
        let location = self.peek().location;
        self.expect(Kind::Less, "'<'")?;
        let mut arguments = Vec::new();
        loop {
            arguments.push(self.type_name(depth)?);
            if arguments.len() > 16 {
                return Err(Error::new(
                    location,
                    "application exceeds 16 type arguments",
                ));
            }
            if self.peek().kind != Kind::Comma {
                break;
            }
            self.take();
            if self.peek().kind == Kind::Greater {
                break;
            }
        }
        self.expect(Kind::Greater, "'>'")?;
        Ok(arguments)
    }
    fn value_path(&mut self, mut name: String) -> Result<(String, Vec<Type>), Error> {
        let mut types = Vec::new();
        while self.peek().kind == Kind::DoubleColon {
            self.take();
            if self.peek().kind == Kind::Less {
                if !types.is_empty() {
                    return Err(Error::new(
                        self.peek().location,
                        "type arguments may only be specified once",
                    ));
                }
                types = self.type_arguments(0)?;
            } else {
                name.push_str("::");
                name.push_str(&self.name()?);
            }
        }
        Ok((name, types))
    }
    fn function(&mut self) -> Result<(String, Function), Error> {
        let location = self.take().location;
        let name = self.name()?;
        if is_builtin(&name) {
            return Err(Error::new(
                location,
                "function name conflicts with a built-in command or sensor",
            ));
        }
        let type_parameters = self.generic_parameters()?;
        self.active_parameters = type_parameters.clone();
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
                let kind = self.type_name(0)?;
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
            self.type_name(0)?
        } else {
            Type::Void
        };
        self.expect(Kind::LeftBrace, "'{'")?;
        let body = self.block(1)?;
        self.active_parameters.clear();
        Ok((
            name,
            Function {
                source: None,
                location,
                type_parameters,
                parameters,
                return_type,
                body,
            },
        ))
    }
    fn structure(&mut self) -> Result<(String, Structure), Error> {
        let location = self.take().location;
        let name = self.name()?;
        if is_builtin(&name)
            || matches!(
                name.as_str(),
                "number" | "bool" | "string" | "distance" | "duration" | "angle" | "speed"
            )
        {
            return Err(Error::new(
                location,
                "struct name conflicts with a built-in name",
            ));
        }
        let type_parameters = self.generic_parameters()?;
        self.active_parameters = type_parameters.clone();
        self.expect(Kind::LeftBrace, "'{'")?;
        let mut fields = Vec::new();
        while self.peek().kind != Kind::RightBrace {
            let field_location = self.peek().location;
            let field = self.name()?;
            if fields.iter().any(|(name, _)| name == &field) {
                return Err(Error::new(
                    field_location,
                    format!("duplicate field '{field}'"),
                ));
            }
            self.expect(Kind::Colon, "':'")?;
            fields.push((field, self.type_name(0)?));
            if fields.len() > 64 {
                return Err(Error::new(field_location, "struct exceeds 64 fields"));
            }
            if self.peek().kind != Kind::Comma {
                break;
            }
            self.take();
        }
        self.expect(Kind::RightBrace, "'}'")?;
        self.active_parameters.clear();
        Ok((
            name,
            Structure {
                source: None,
                location,
                type_parameters,
                fields,
            },
        ))
    }
    fn enumeration(&mut self) -> Result<(String, Enumeration), Error> {
        let location = self.take().location;
        let name = self.name()?;
        if is_builtin(&name)
            || matches!(
                name.as_str(),
                "number" | "bool" | "string" | "distance" | "duration" | "angle"
            )
        {
            return Err(Error::new(
                location,
                "enum name conflicts with a built-in name",
            ));
        }
        let type_parameters = self.generic_parameters()?;
        self.active_parameters = type_parameters.clone();
        self.expect(Kind::LeftBrace, "'{'")?;
        let mut variants = BTreeMap::new();
        while self.peek().kind != Kind::RightBrace {
            let variant_location = self.peek().location;
            let variant = self.name()?;
            let mut payload = Vec::new();
            if self.peek().kind == Kind::LeftParen {
                self.take();
                while self.peek().kind != Kind::RightParen {
                    payload.push(self.type_name(0)?);
                    if payload.len() > 64 {
                        return Err(Error::new(
                            variant_location,
                            "variant exceeds 64 payload values",
                        ));
                    }
                    if self.peek().kind != Kind::Comma {
                        break;
                    }
                    self.take();
                }
                self.expect(Kind::RightParen, "')'")?;
            }
            if variants.insert(variant.clone(), payload).is_some() {
                return Err(Error::new(
                    variant_location,
                    format!("duplicate variant '{variant}'"),
                ));
            }
            if variants.len() > 64 {
                return Err(Error::new(variant_location, "enum exceeds 64 variants"));
            }
            if self.peek().kind != Kind::Comma {
                break;
            }
            self.take();
        }
        self.expect(Kind::RightBrace, "'}'")?;
        if variants.is_empty() {
            return Err(Error::new(location, "enum requires at least one variant"));
        }
        self.active_parameters.clear();
        Ok((
            name,
            Enumeration {
                source: None,
                location,
                type_parameters,
                variants,
            },
        ))
    }
    fn match_pattern(&mut self) -> Result<(Location, Option<String>, Vec<String>), Error> {
        let location = self.peek().location;
        let first = self.name()?;
        let variant = if first == "_" {
            None
        } else {
            Some(self.qualified_tail(first)?)
        };
        let mut bindings = Vec::new();
        if variant.is_some() && self.peek().kind == Kind::LeftParen {
            self.take();
            while self.peek().kind != Kind::RightParen {
                bindings.push(self.name()?);
                if bindings.len() > 64 {
                    return Err(Error::new(location, "pattern exceeds 64 bindings"));
                }
                if self.peek().kind != Kind::Comma {
                    break;
                }
                self.take();
            }
            self.expect(Kind::RightParen, "')'")?;
        }
        self.expect(Kind::FatArrow, "'=>'")?;
        Ok((location, variant, bindings))
    }
    fn if_expression(&mut self, location: Location, depth: usize) -> Result<Expr, Error> {
        let condition = Box::new(self.expr(0, depth + 1)?);
        let then_value = self.if_value(depth)?;
        self.expect(Kind::Name("else".into()), "'else' in if expression")?;
        let else_value = if self.peek().kind == Kind::Name("if".into()) {
            let nested = self.take();
            Box::new(self.if_expression(nested.location, depth + 1)?)
        } else {
            self.if_value(depth)?
        };
        let height = 1 + condition
            .height
            .max(then_value.height)
            .max(else_value.height);
        Ok(Expr {
            location,
            kind: ExprKind::If(condition, then_value, else_value),
            height,
        })
    }
    fn if_value(&mut self, depth: usize) -> Result<Box<Expr>, Error> {
        self.expect(Kind::LeftBrace, "'{' before if expression value")?;
        let value = Box::new(self.expr(0, depth + 1)?);
        self.expect(
            Kind::RightBrace,
            "'}' after if expression value (no semicolon)",
        )?;
        Ok(value)
    }
    fn match_expression(&mut self, location: Location, depth: usize) -> Result<Expr, Error> {
        let subject = self.expr(0, depth + 1)?;
        self.expect(Kind::LeftBrace, "'{'")?;
        let mut arms = Vec::new();
        let mut height = subject.height;
        while self.peek().kind != Kind::RightBrace {
            let (location, variant, bindings) = self.match_pattern()?;
            let value = self.expr(0, depth + 1)?;
            height = height.max(value.height);
            arms.push(MatchExprArm {
                location,
                variant,
                bindings,
                value,
            });
            if arms.len() > 65 {
                return Err(Error::new(location, "match exceeds 65 arms"));
            }
            if self.peek().kind != Kind::RightBrace {
                self.expect(Kind::Comma, "',' between match expression arms")?;
            }
        }
        self.take();
        Ok(Expr {
            location,
            kind: ExprKind::Match(Box::new(subject), arms),
            height: height + 1,
        })
    }
    fn match_arms(&mut self, depth: usize) -> Result<Vec<MatchArm>, Error> {
        let mut arms = Vec::new();
        while self.peek().kind != Kind::RightBrace {
            let (location, variant, bindings) = self.match_pattern()?;
            self.expect(Kind::LeftBrace, "'{'")?;
            let body = self.block(depth + 1)?;
            arms.push(MatchArm {
                location,
                variant,
                bindings,
                body,
            });
            if arms.len() > 65 {
                return Err(Error::new(location, "match exceeds 65 arms"));
            }
            if self.peek().kind == Kind::Comma {
                self.take();
            }
        }
        self.take();
        Ok(arms)
    }
    fn type_name(&mut self, depth: usize) -> Result<Type, Error> {
        if depth > 32 {
            return Err(Error::new(
                self.peek().location,
                "aggregate type nesting exceeds 32",
            ));
        }
        if self.peek().kind == Kind::LeftBracket {
            self.take();
            let inner = self.type_name(depth + 1)?;
            self.expect(Kind::RightBracket, "']'")?;
            return Ok(Type::Array(Box::new(inner)));
        }
        let location = self.peek().location;
        let name = self
            .name()
            .map_err(|_| Error::new(location, "expected type"))?;
        let name = self.qualified_tail(name)?;
        if self.peek().kind == Kind::Less {
            let arguments = self.type_arguments(depth + 1)?;
            if self.active_parameters.contains(&name)
                || matches!(
                    name.as_str(),
                    "number" | "bool" | "string" | "distance" | "duration" | "angle" | "speed"
                )
            {
                return Err(Error::new(
                    location,
                    "this type does not accept type arguments",
                ));
            }
            return Ok(Type::Applied(name, arguments));
        }
        if self.active_parameters.contains(&name) {
            return Ok(Type::Parameter(name));
        }
        Ok(match name.as_str() {
            "number" => Type::Number,
            "bool" => Type::Boolean,
            "string" => Type::String,
            "distance" => Type::Distance,
            "duration" => Type::Duration,
            "angle" => Type::Angle,
            "speed" => Type::Speed,
            _ => Type::Named(name),
        })
    }
    fn call_expr(
        &mut self,
        name: String,
        types: Vec<Type>,
        location: Location,
        depth: usize,
    ) -> Result<Expr, Error> {
        let named = matches!(
            self.tokens.get(self.cursor + 1).map(|token| &token.kind),
            Some(Kind::Name(_))
        ) && self
            .tokens
            .get(self.cursor + 2)
            .is_some_and(|token| token.kind == Kind::Colon);
        if named {
            return self.construct_expr(name, types, location, depth);
        }
        let arguments = self.arguments(depth + 1)?;
        let height = 1 + arguments.iter().map(|expr| expr.height).max().unwrap_or(0);
        Ok(Expr {
            location,
            kind: ExprKind::Call(name, types, arguments),
            height,
        })
    }
    // Constructors retain field-name temporaries while descending into their
    // values. Keep those off the frame for nested positional calls.
    fn construct_expr(
        &mut self,
        name: String,
        types: Vec<Type>,
        location: Location,
        depth: usize,
    ) -> Result<Expr, Error> {
        self.expect(Kind::LeftParen, "'('")?;
        let mut fields = Vec::new();
        loop {
            let field = self.name()?;
            self.expect(Kind::Colon, "':'")?;
            fields.push((field, self.expr(0, depth + 1)?));
            if fields.len() > 64 {
                return Err(Error::new(location, "constructor exceeds 64 fields"));
            }
            if self.peek().kind != Kind::Comma {
                break;
            }
            self.take();
            if self.peek().kind == Kind::RightParen {
                break;
            }
        }
        self.expect(Kind::RightParen, "')'")?;
        let height = 1 + fields
            .iter()
            .map(|(_, expr)| expr.height)
            .max()
            .unwrap_or(0);
        Ok(Expr {
            location,
            kind: ExprKind::Construct(name, types, fields),
            height,
        })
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
                let annotation = if self.peek().kind == Kind::Colon {
                    self.take();
                    Some(self.type_name(0)?)
                } else {
                    None
                };
                self.expect(Kind::Equal, "'='")?;
                let expr = self.expr(0, 0)?;
                self.expect(Kind::Semicolon, "';'")?;
                StatementKind::Let(variable, annotation, expr)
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
            "for" => {
                let variable = self.name()?;
                self.expect(Kind::Name("in".into()), "'in'")?;
                let values = self.expr(0, 0)?;
                self.expect(Kind::LeftBrace, "'{'")?;
                StatementKind::For(variable, values, self.block(depth + 1)?)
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
            "match" => {
                let value = self.expr(0, 0)?;
                self.expect(Kind::LeftBrace, "'{'")?;
                StatementKind::Match(value, self.match_arms(depth)?)
            }
            "fn" | "struct" | "import" | "enum" => {
                return Err(Error::new(
                    token.location,
                    "functions, structs, enums, and imports may only be declared at top level",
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
            "else" | "true" | "false" | "in" => {
                return Err(Error::new(
                    token.location,
                    "expected statement, found reserved keyword",
                ));
            }
            _ if matches!(
                self.peek().kind,
                Kind::Equal | Kind::Dot | Kind::LeftBracket
            ) =>
            {
                let mut accesses = Vec::new();
                while matches!(self.peek().kind, Kind::Dot | Kind::LeftBracket) {
                    let token = self.take();
                    accesses.push(if token.kind == Kind::Dot {
                        Access::Field(self.name()?, token.location)
                    } else {
                        let index = self.expr(0, 1)?;
                        self.expect(Kind::RightBracket, "']'")?;
                        Access::Index(index, token.location)
                    });
                    if accesses.len() > 128 {
                        return Err(Error::new(token.location, "assignment nesting exceeds 128"));
                    }
                }
                self.expect(Kind::Equal, "'='")?;
                let expr = self.expr(0, 0)?;
                self.expect(Kind::Semicolon, "';'")?;
                StatementKind::Assign(Place { name, accesses }, expr)
            }
            _ => {
                let (name, types) = self.value_path(name)?;
                let command = if !is_command(&name) {
                    let expr = self.call_expr(name, types, token.location, 0)?;
                    match expr.kind {
                        ExprKind::Call(name, types, arguments) => {
                            StatementKind::Call(name, types, arguments)
                        }
                        _ => StatementKind::Evaluate(expr),
                    }
                } else {
                    if !types.is_empty() {
                        return Err(Error::new(
                            token.location,
                            "built-ins do not accept type arguments",
                        ));
                    }
                    let mut arguments = self.arguments(0)?;
                    if arguments.len() != 1 {
                        return Err(Error::new(
                            token.location,
                            format!("command '{name}' expects 1 argument"),
                        ));
                    }
                    StatementKind::Command(name, arguments.remove(0))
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
            Kind::Text(text) => Expr {
                location: token.location,
                kind: ExprKind::Text(Rc::new(TextValue::new(text, token.location)?)),
                height: 1,
            },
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
            Kind::Name(name) if name == "match" => self.match_expression(token.location, depth)?,
            Kind::Name(name) if name == "if" => self.if_expression(token.location, depth)?,
            Kind::Name(name) if matches!(self.peek().kind, Kind::LeftParen | Kind::DoubleColon) => {
                let (name, types) = self.value_path(name)?;
                if self.peek().kind == Kind::LeftParen {
                    self.call_expr(name, types, token.location, depth)?
                } else {
                    Expr {
                        location: token.location,
                        kind: ExprKind::Variant(name, types),
                        height: 1,
                    }
                }
            }
            Kind::LeftBracket => {
                let mut elements = Vec::new();
                while self.peek().kind != Kind::RightBracket {
                    elements.push(self.expr(0, depth + 1)?);
                    if elements.len() > 10_000 {
                        return Err(Error::new(token.location, "array exceeds 10000 elements"));
                    }
                    if self.peek().kind != Kind::Comma {
                        break;
                    }
                    self.take();
                }
                self.expect(Kind::RightBracket, "']'")?;
                let height = 1 + elements.iter().map(|expr| expr.height).max().unwrap_or(0);
                Expr {
                    location: token.location,
                    kind: ExprKind::Array(elements),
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
            if matches!(self.peek().kind, Kind::Dot | Kind::LeftBracket) {
                let operator = self.take();
                let (kind, height) = if operator.kind == Kind::Dot {
                    let field = self.name()?;
                    let height = left.height + 1;
                    (ExprKind::Field(Box::new(left), field), height)
                } else {
                    let index = self.expr(0, depth + 1)?;
                    self.expect(Kind::RightBracket, "']'")?;
                    let height = 1 + left.height.max(index.height);
                    (ExprKind::Index(Box::new(left), Box::new(index)), height)
                };
                if height > 128 {
                    return Err(Error::new(
                        operator.location,
                        "expression nesting exceeds 128",
                    ));
                }
                left = Expr {
                    kind,
                    height,
                    location: operator.location,
                };
                continue;
            }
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
