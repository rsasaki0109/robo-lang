use crate::{
    Error, Location,
    builtins::sensor_type,
    lexer::Kind,
    parser::{Access, Expr, ExprKind, MatchArm, Program, Statement, StatementKind},
    types::Type,
};
use std::collections::{HashMap, HashSet};

pub(crate) fn check(program: &Program) -> Result<(), Error> {
    let mut depths = HashMap::new();
    for (name, enumeration) in &program.enumerations {
        if program.structures.contains_key(name) {
            return Err(Error::new(
                enumeration.location,
                format!("enum '{name}' conflicts with a struct"),
            )
            .in_source(enumeration.source.as_deref()));
        }
    }
    let definitions = program
        .structures
        .iter()
        .map(|(name, d)| (name, d.location, d.source.as_deref()))
        .chain(
            program
                .enumerations
                .iter()
                .map(|(name, d)| (name, d.location, d.source.as_deref())),
        );
    for (name, location, source) in definitions {
        definition_depth(
            &Type::Named(name.clone()),
            program,
            &mut depths,
            &mut HashSet::new(),
            0,
            location,
        )
        .map_err(|e| e.in_source(source))?;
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
        if program.enumerations.contains_key(name) {
            return Err(Error::new(
                function.location,
                format!("function '{name}' conflicts with an enum"),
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
        Type::Named(name) => {
            if visiting.contains(name) {
                return Err(Error::new(
                    location,
                    format!(
                        "recursive {} type '{name}' is not supported",
                        if program.enumerations.contains_key(name) {
                            "enum"
                        } else {
                            "struct"
                        }
                    ),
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
            let record = program.structures.get(name);
            let enumeration = program.enumerations.get(name);
            let (definition_location, source) = if let Some(d) = record {
                (d.location, d.source.as_deref())
            } else if let Some(d) = enumeration {
                (d.location, d.source.as_deref())
            } else {
                return Err(Error::new(location, format!("unknown type '{name}'")));
            };
            visiting.insert(name.clone());
            let mut depth = 1;
            let fields = record
                .into_iter()
                .flat_map(|d| d.fields.iter().map(|(_, kind)| kind))
                .chain(
                    enumeration
                        .into_iter()
                        .flat_map(|d| d.variants.values().flatten()),
                );
            for field_type in fields {
                depth = depth.max(
                    1 + definition_depth(
                        field_type,
                        program,
                        cache,
                        visiting,
                        level + 1,
                        definition_location,
                    )
                    .map_err(|e| e.in_source(source))?,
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
                Type::Named(name) => *cache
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
        let Type::Named(struct_name) = kind else {
            return Err(Error::new(location, "field access requires a struct"));
        };
        self.program
            .structures
            .get(struct_name)
            .ok_or_else(|| {
                Error::new(
                    location,
                    "field access requires a struct; use match to read an enum payload",
                )
            })?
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
                StatementKind::For(name, expr, body) => {
                    let kind = match self.expr(expr, None)? {
                        Type::Array(inner) => *inner,
                        Type::String => Type::String,
                        _ => {
                            return Err(Error::new(
                                expr.location,
                                "for requires an array or string",
                            ));
                        }
                    };
                    self.scopes
                        .push([(name.clone(), kind)].into_iter().collect());
                    let result = self.validate(body, return_type, loop_depth + 1);
                    self.scopes.pop();
                    result?;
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
                StatementKind::Match(expr, arms) => {
                    returns |= self.check_match(expr, arms, return_type, loop_depth)?;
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
            }
        }
        Ok(returns)
    }

    fn check_match(
        &mut self,
        expr: &Expr,
        arms: &[MatchArm],
        return_type: Option<&Type>,
        loop_depth: usize,
    ) -> Result<bool, Error> {
        let kind = self.expr(expr, None)?;
        let Type::Named(name) = &kind else {
            return Err(Error::new(expr.location, "match requires an enum value"));
        };
        let program = self.program;
        let definition = program
            .enumerations
            .get(name)
            .ok_or_else(|| Error::new(expr.location, "match requires an enum value"))?;
        let mut seen = HashSet::new();
        let mut wildcard = false;
        let mut all_return = !arms.is_empty();
        for arm in arms {
            if wildcard || seen.len() == definition.variants.len() {
                return Err(Error::new(arm.location, "unreachable match arm"));
            }
            let mut bindings = HashMap::new();
            if let Some(path) = &arm.variant {
                let (enum_name, payload) = enum_variant(program, path, arm.location)?;
                require(&Type::Named(enum_name.into()), &kind, arm.location)?;
                if !seen.insert(path.rsplit_once("::").unwrap().1.to_owned()) {
                    return Err(Error::new(
                        arm.location,
                        format!("duplicate match arm '{path}'"),
                    ));
                }
                if arm.bindings.len() != payload.len() {
                    return Err(Error::new(
                        arm.location,
                        format!(
                            "pattern '{path}' expects {} bindings, got {}",
                            payload.len(),
                            arm.bindings.len()
                        ),
                    ));
                }
                for (binding, kind) in arm.bindings.iter().zip(payload) {
                    if binding != "_" && bindings.insert(binding.clone(), kind.clone()).is_some() {
                        return Err(Error::new(
                            arm.location,
                            format!("duplicate pattern binding '{binding}'"),
                        ));
                    }
                }
            } else {
                wildcard = true;
            }
            self.scopes.push(bindings);
            let result = self.validate(&arm.body, return_type, loop_depth);
            self.scopes.pop();
            all_return &= result?;
        }
        if !wildcard && seen.len() != definition.variants.len() {
            let missing = definition
                .variants
                .keys()
                .filter(|variant| !seen.contains(*variant))
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            return Err(Error::new(
                expr.location,
                format!("non-exhaustive match; missing variants: {missing}"),
            ));
        }
        Ok(all_return)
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
            ExprKind::Text(_) => Type::String,
            ExprKind::Variable(name) => self.variable(name, expr.location)?,
            ExprKind::Variant(path) => {
                let (name, payload) = enum_variant(self.program, path, expr.location)?;
                if !payload.is_empty() {
                    return Err(Error::new(
                        expr.location,
                        format!("variant '{path}' expects {} arguments", payload.len()),
                    ));
                }
                Type::Named(name.into())
            }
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
                    let expected = self.field(&Type::Named(name.clone()), field, value.location)?;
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
                Type::Named(name.clone())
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
                match kind {
                    Type::Array(inner) => *inner,
                    Type::String => Type::String,
                    _ => {
                        return Err(Error::new(
                            expr.location,
                            "indexing requires an array or string",
                        ));
                    }
                }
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
                    Kind::Plus
                    | Kind::Less
                    | Kind::LessEqual
                    | Kind::Greater
                    | Kind::GreaterEqual
                        if left_type == Type::String =>
                    {
                        self.expr(right, Some(&Type::String))?;
                        if *operator == Kind::Plus {
                            Type::String
                        } else {
                            Type::Boolean
                        }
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
                return Err(Error::new(
                    location,
                    "len expects 1 array or string argument",
                ));
            }
            if matches!(&arguments[0].kind, ExprKind::Array(values) if values.is_empty()) {
                return Ok(Type::Number);
            }
            if !matches!(
                self.expr(&arguments[0], None)?,
                Type::Array(_) | Type::String
            ) {
                return Err(Error::new(
                    arguments[0].location,
                    "len requires an array or string",
                ));
            }
            return Ok(Type::Number);
        }
        if name == "str" {
            if arguments.len() != 1 {
                return Err(Error::new(location, "str expects 1 argument"));
            }
            let kind = self.expr(&arguments[0], None)?;
            if !kind.numeric() && !matches!(kind, Type::Boolean | Type::String) {
                return Err(Error::new(
                    arguments[0].location,
                    "str requires a number, quantity, boolean, or string",
                ));
            }
            return Ok(Type::String);
        }
        if matches!(name, "push" | "pop") {
            let count = if name == "push" { 2 } else { 1 };
            if arguments.len() != count {
                return Err(Error::new(
                    location,
                    format!("{name} expects {count} arguments"),
                ));
            }
            let Type::Array(inner) = self.expr(&arguments[0], None)? else {
                return Err(Error::new(
                    arguments[0].location,
                    format!("{name} requires an array"),
                ));
            };
            if arguments[0].target_path().is_none() {
                return Err(Error::new(
                    arguments[0].location,
                    format!("{name} requires a writable array variable, field, or element"),
                ));
            }
            return if name == "push" {
                self.expr(&arguments[1], Some(&inner))?;
                Ok(Type::Void)
            } else {
                Ok(*inner)
            };
        }
        let program = self.program;
        if let Some((enum_name, _)) = name.rsplit_once("::") {
            if program.enumerations.contains_key(enum_name) {
                let (enum_name, payload) = enum_variant(program, name, location)?;
                if arguments.len() != payload.len() {
                    return Err(Error::new(
                        location,
                        format!(
                            "variant '{name}' expects {} arguments, got {}",
                            payload.len(),
                            arguments.len()
                        ),
                    ));
                }
                for (argument, expected) in arguments.iter().zip(payload) {
                    self.expr(argument, Some(expected))?;
                }
                return Ok(Type::Named(enum_name.into()));
            }
        }
        if program.enumerations.contains_key(name) {
            return Err(Error::new(
                location,
                format!("enum '{name}' requires a qualified variant"),
            ));
        }
        if let Some(definition) = program.structures.get(name) {
            if !arguments.is_empty() || !definition.fields.is_empty() {
                return Err(Error::new(
                    location,
                    format!("struct '{name}' requires named fields"),
                ));
            }
            return Ok(Type::Named(name.into()));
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

fn enum_variant<'a>(
    program: &'a Program,
    path: &str,
    location: Location,
) -> Result<(&'a str, &'a [Type]), Error> {
    let (name, variant) = path
        .rsplit_once("::")
        .ok_or_else(|| Error::new(location, "expected Enum::Variant pattern"))?;
    let (name, definition) = program
        .enumerations
        .get_key_value(name)
        .ok_or_else(|| Error::new(location, format!("unknown enum '{name}'")))?;
    let payload = definition
        .variants
        .get(variant)
        .ok_or_else(|| Error::new(location, format!("unknown variant '{variant}' in {name}")))?;
    Ok((name, payload))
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
