use crate::{
    Error, Location,
    builtins::sensor_type,
    lexer::Kind,
    parser::{Access, Expr, ExprKind, Program, Statement, StatementKind},
    types::Type,
};
use std::collections::{HashMap, HashSet};

pub(crate) fn check(program: &Program) -> Result<(), Error> {
    let mut depths = HashMap::new();
    for (name, definition) in &program.structures {
        definition_depth(
            &Type::Struct(name.clone()),
            program,
            &mut depths,
            &mut HashSet::new(),
            0,
            definition.location,
        )
        .map_err(|e| e.in_source(definition.source.as_deref()))?;
    }
    let mut checker = Checker {
        program,
        depths,
        scopes: vec![HashMap::new()],
    };
    for (name, function) in &program.functions {
        if program.structures.contains_key(name) {
            return Err(Error::new(
                function.location,
                format!("function '{name}' conflicts with a struct"),
            )
            .in_source(function.source.as_deref()));
        }
        for (_, kind) in &function.parameters {
            checker
                .check_type(kind, function.location)
                .map_err(|e| e.in_source(function.source.as_deref()))?;
        }
        checker
            .check_type(&function.return_type, function.location)
            .map_err(|e| e.in_source(function.source.as_deref()))?;
    }
    checker
        .validate(&program.statements, None, 0)
        .map_err(|e| e.in_source(program.source.as_deref()))?;
    for (name, function) in &program.functions {
        checker.scopes = vec![function.parameters.iter().cloned().collect()];
        let returns = checker
            .validate(&function.body, Some(&function.return_type), 0)
            .map_err(|e| e.in_source(function.source.as_deref()))?;
        if function.return_type != Type::Void && !returns {
            return Err(Error::new(
                function.location,
                format!("function '{name}' must return a value on every path"),
            )
            .in_source(function.source.as_deref()));
        }
    }
    Ok(())
}

// Memoizing nominal types prevents repeated DAG expansion; the nesting guard
// bounds recursion even for very long chains of forward type declarations.
fn definition_depth(
    kind: &Type,
    program: &Program,
    cache: &mut HashMap<String, usize>,
    visiting: &mut HashSet<String>,
    level: usize,
    location: Location,
) -> Result<usize, Error> {
    let depth = match kind {
        Type::Array(inner) => {
            if level >= 32 {
                return Err(Error::new(location, "aggregate type nesting exceeds 32"));
            }
            1 + definition_depth(inner, program, cache, visiting, level + 1, location)?
        }
        Type::Struct(name) => {
            if visiting.contains(name) {
                return Err(Error::new(
                    location,
                    format!("recursive struct type '{name}' is not supported"),
                ));
            }
            if let Some(&depth) = cache.get(name) {
                if level + depth > 32 {
                    return Err(Error::new(location, "aggregate type nesting exceeds 32"));
                }
                return Ok(depth);
            }
            if level >= 32 {
                return Err(Error::new(location, "aggregate type nesting exceeds 32"));
            }
            let definition = program
                .structures
                .get(name)
                .ok_or_else(|| Error::new(location, format!("unknown type '{name}'")))?;
            visiting.insert(name.clone());
            let mut depth = 1;
            for (_, field_type) in &definition.fields {
                depth = depth.max(
                    1 + definition_depth(
                        field_type,
                        program,
                        cache,
                        visiting,
                        level + 1,
                        definition.location,
                    )
                    .map_err(|e| e.in_source(definition.source.as_deref()))?,
                );
            }
            visiting.remove(name);
            cache.insert(name.clone(), depth);
            depth
        }
        _ => 0,
    };
    Ok(depth)
}

struct Checker<'a> {
    program: &'a Program,
    depths: HashMap<String, usize>,
    scopes: Vec<HashMap<String, Type>>,
}

impl Checker<'_> {
    fn check_type(&self, kind: &Type, location: Location) -> Result<(), Error> {
        fn depth(
            kind: &Type,
            cache: &HashMap<String, usize>,
            location: Location,
            level: usize,
        ) -> Result<usize, Error> {
            let result = match kind {
                Type::Array(inner) => {
                    if level >= 32 {
                        return Err(Error::new(location, "aggregate type nesting exceeds 32"));
                    }
                    1 + depth(inner, cache, location, level + 1)?
                }
                Type::Struct(name) => *cache
                    .get(name)
                    .ok_or_else(|| Error::new(location, format!("unknown type '{name}'")))?,
                _ => 0,
            };
            if result + level > 32 {
                return Err(Error::new(location, "aggregate type nesting exceeds 32"));
            }
            Ok(result)
        }
        depth(kind, &self.depths, location, 0).map(|_| ())
    }

    fn variable(&self, name: &str, location: Location) -> Result<Type, Error> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .cloned()
            .ok_or_else(|| Error::new(location, format!("undefined variable '{name}'")))
    }

    fn field(&self, kind: &Type, name: &str, location: Location) -> Result<Type, Error> {
        let Type::Struct(struct_name) = kind else {
            return Err(Error::new(location, "field access requires a struct"));
        };
        self.program.structures[struct_name]
            .fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, kind)| kind.clone())
            .ok_or_else(|| Error::new(location, format!("unknown field '{name}' in {struct_name}")))
    }

    fn validate(
        &mut self,
        statements: &[Statement],
        return_type: Option<&Type>,
        loop_depth: usize,
    ) -> Result<bool, Error> {
        let mut returns = false;
        for statement in statements {
            match &statement.kind {
                StatementKind::Let(name, annotation, expr) => {
                    if let Some(kind) = annotation {
                        self.check_type(kind, statement.location)?;
                    }
                    let kind = self.expr(expr, annotation.as_ref())?;
                    if self
                        .scopes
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
                StatementKind::Assign(place, expr) => {
                    let mut kind = self.variable(&place.name, statement.location)?;
                    for access in &place.accesses {
                        kind = match access {
                            Access::Field(name, location) => self.field(&kind, name, *location)?,
                            Access::Index(index, location) => {
                                self.expr(index, Some(&Type::Number))?;
                                let Type::Array(inner) = kind else {
                                    return Err(Error::new(
                                        *location,
                                        "indexing requires an array",
                                    ));
                                };
                                *inner
                            }
                        };
                    }
                    self.expr(expr, Some(&kind))?;
                }
                StatementKind::Repeat(expr, body) => {
                    self.expr(expr, Some(&Type::Number))?;
                    self.block(body, return_type, loop_depth + 1)?;
                }
                StatementKind::While(expr, body) => {
                    self.expr(expr, Some(&Type::Boolean))?;
                    self.block(body, return_type, loop_depth + 1)?;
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
                    self.expr(expr, Some(&Type::Boolean))?;
                    let then_returns = self.block(then_body, return_type, loop_depth)?;
                    let else_returns = self.block(else_body, return_type, loop_depth)?;
                    returns |= then_returns && else_returns;
                }
                StatementKind::Command(name, expr) => {
                    let kind = self.expr(expr, None)?;
                    let expected = match name.as_str() {
                        "move" => Some(Type::Distance),
                        "wait" => Some(Type::Duration),
                        "turn" => Some(Type::Angle),
                        "speed" => Some(Type::Speed),
                        _ => None,
                    };
                    if let Some(expected) = expected {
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
                    self.call(name, arguments, statement.location)?;
                }
                StatementKind::Evaluate(expr) => {
                    self.expr(expr, None)?;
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
                        (_, Some(expr)) => {
                            self.expr(expr, Some(expected))?;
                        }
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

    fn block(
        &mut self,
        body: &[Statement],
        return_type: Option<&Type>,
        loop_depth: usize,
    ) -> Result<bool, Error> {
        self.scopes.push(HashMap::new());
        let result = self.validate(body, return_type, loop_depth);
        self.scopes.pop();
        result
    }

    fn expr(&mut self, expr: &Expr, expected: Option<&Type>) -> Result<Type, Error> {
        let kind = match &expr.kind {
            ExprKind::Number(_) => Type::Number,
            ExprKind::Quantity(_, kind) => kind.clone(),
            ExprKind::Boolean(_) => Type::Boolean,
            ExprKind::Variable(name) => self.variable(name, expr.location)?,
            ExprKind::Call(name, arguments) => {
                let kind = self.call(name, arguments, expr.location)?;
                if kind == Type::Void {
                    return Err(Error::new(
                        expr.location,
                        format!("function '{name}' does not return a value"),
                    ));
                }
                kind
            }
            ExprKind::Construct(name, fields) => {
                let program = self.program;
                let definition = program
                    .structures
                    .get(name)
                    .ok_or_else(|| Error::new(expr.location, format!("unknown struct '{name}'")))?;
                let mut seen = HashSet::new();
                for (field, value) in fields {
                    if !seen.insert(field) {
                        return Err(Error::new(
                            value.location,
                            format!("duplicate field '{field}'"),
                        ));
                    }
                    let expected =
                        self.field(&Type::Struct(name.clone()), field, value.location)?;
                    self.expr(value, Some(&expected))?;
                }
                for (field, _) in &definition.fields {
                    if !seen.contains(field) {
                        return Err(Error::new(
                            expr.location,
                            format!("missing field '{field}' in {name}"),
                        ));
                    }
                }
                Type::Struct(name.clone())
            }
            ExprKind::Array(elements) => {
                let inner_expected = match expected {
                    Some(Type::Array(inner)) => Some(inner.as_ref()),
                    _ => None,
                };
                let inner = if let Some(kind) = inner_expected {
                    for element in elements {
                        self.expr(element, Some(kind))?;
                    }
                    kind.clone()
                } else if let Some(first) = elements.first() {
                    let kind = self.expr(first, None)?;
                    for element in &elements[1..] {
                        self.expr(element, Some(&kind))?;
                    }
                    kind
                } else {
                    return Err(Error::new(
                        expr.location,
                        "cannot infer empty array type; provide a [T] type annotation",
                    ));
                };
                Type::Array(Box::new(inner))
            }
            ExprKind::Field(base, field) => {
                let kind = self.expr(base, None)?;
                self.field(&kind, field, expr.location)?
            }
            ExprKind::Index(base, index) => {
                let kind = self.expr(base, None)?;
                self.expr(index, Some(&Type::Number))?;
                let Type::Array(inner) = kind else {
                    return Err(Error::new(expr.location, "indexing requires an array"));
                };
                *inner
            }
            ExprKind::Negate(inner) | ExprKind::Positive(inner) => {
                let kind = self.expr(inner, None)?;
                numeric(&kind, expr.location)?;
                kind
            }
            ExprKind::Not(inner) => {
                self.expr(inner, Some(&Type::Boolean))?;
                Type::Boolean
            }
            ExprKind::Binary(left, operator, right) => {
                let left_type = self.expr(left, None)?;
                match operator {
                    Kind::EqualEqual | Kind::NotEqual => {
                        self.expr(right, Some(&left_type))?;
                        Type::Boolean
                    }
                    Kind::And | Kind::Or => {
                        require(&left_type, &Type::Boolean, left.location)?;
                        self.expr(right, Some(&Type::Boolean))?;
                        Type::Boolean
                    }
                    Kind::Star | Kind::Slash => {
                        let right_type = self.expr(right, None)?;
                        numeric(&left_type, left.location)?;
                        numeric(&right_type, right.location)?;
                        let kind = if *operator == Kind::Star {
                            left_type.multiply(&right_type)
                        } else {
                            left_type.divide(&right_type)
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
                        })?
                    }
                    _ => {
                        numeric(&left_type, left.location)?;
                        let right_type = self.expr(right, Some(&left_type))?;
                        numeric(&right_type, right.location)?;
                        if matches!(
                            operator,
                            Kind::Less | Kind::LessEqual | Kind::Greater | Kind::GreaterEqual
                        ) {
                            Type::Boolean
                        } else {
                            left_type
                        }
                    }
                }
            }
        };
        self.check_type(&kind, expr.location)?;
        if let Some(expected) = expected {
            require(&kind, expected, expr.location)?;
        }
        Ok(kind)
    }

    fn call(&mut self, name: &str, arguments: &[Expr], location: Location) -> Result<Type, Error> {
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
        if name == "len" {
            if arguments.len() != 1 {
                return Err(Error::new(location, "len expects 1 array argument"));
            }
            if matches!(&arguments[0].kind, ExprKind::Array(values) if values.is_empty()) {
                return Ok(Type::Number);
            }
            if !matches!(self.expr(&arguments[0], None)?, Type::Array(_)) {
                return Err(Error::new(arguments[0].location, "len requires an array"));
            }
            return Ok(Type::Number);
        }
        let program = self.program;
        if let Some(definition) = program.structures.get(name) {
            if !arguments.is_empty() || !definition.fields.is_empty() {
                return Err(Error::new(
                    location,
                    format!("struct '{name}' requires named fields"),
                ));
            }
            return Ok(Type::Struct(name.into()));
        }
        let function = program
            .functions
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
            self.expr(argument, Some(expected))?;
        }
        Ok(function.return_type.clone())
    }
}

fn require(actual: &Type, expected: &Type, location: Location) -> Result<(), Error> {
    if actual == expected {
        Ok(())
    } else {
        Err(Error::new(
            location,
            format!("expected {}, got {}", expected.name(), actual.name()),
        ))
    }
}

fn numeric(kind: &Type, location: Location) -> Result<(), Error> {
    if kind.numeric() {
        Ok(())
    } else {
        Err(Error::new(location, "expected number or quantity"))
    }
}
