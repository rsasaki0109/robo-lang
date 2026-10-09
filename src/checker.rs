use crate::{
    Error, Location,
    builtins::{is_builtin, sensor_type},
    generics::{self, TypeValidator},
    inference::{self, Inference, Resolutions},
    lexer::Kind,
    parser::{Access, Expr, ExprKind, MatchArm, MatchExprArm, Program, Statement, StatementKind},
    types::Type,
};
use std::collections::{HashMap, HashSet};

pub(crate) fn check(program: &mut Program) -> Result<(), Error> {
    for (name, enumeration) in &program.enumerations {
        if program.structures.contains_key(name) {
            return Err(Error::new(
                enumeration.location,
                format!("enum '{name}' conflicts with a struct"),
            )
            .in_source(enumeration.source.as_deref()));
        }
    }
    generics::check_cycles(program)?;
    let mut checker = Checker {
        program,
        validator: TypeValidator::new(program),
        type_parameters: Vec::new(),
        scopes: vec![HashMap::new()],
        source: program.source.as_deref(),
        resolutions: Resolutions::default(),
        expression_checks: 0,
    };
    for (name, definition) in &program.structures {
        checker.type_parameters = definition.type_parameters.clone();
        let arguments = definition
            .type_parameters
            .iter()
            .cloned()
            .map(Type::Parameter)
            .collect::<Vec<_>>();
        checker
            .check_type(&generics::nominal(name, &arguments), definition.location)
            .map_err(|e| e.in_source(definition.source.as_deref()))?;
    }
    for (name, definition) in &program.enumerations {
        checker.type_parameters = definition.type_parameters.clone();
        let arguments = definition
            .type_parameters
            .iter()
            .cloned()
            .map(Type::Parameter)
            .collect::<Vec<_>>();
        checker
            .check_type(&generics::nominal(name, &arguments), definition.location)
            .map_err(|e| e.in_source(definition.source.as_deref()))?;
    }
    for (name, function) in &program.functions {
        checker.type_parameters = function.type_parameters.clone();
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
    checker.type_parameters.clear();
    checker
        .validate(&program.statements, None, 0)
        .map_err(|e| e.in_source(program.source.as_deref()))?;
    for (name, function) in &program.functions {
        checker.type_parameters = function.type_parameters.clone();
        checker.source = function.source.as_deref();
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
    let resolutions = std::mem::take(&mut checker.resolutions);
    drop(checker);
    resolutions.apply(program);
    Ok(())
}

struct Checker<'a> {
    program: &'a Program,
    validator: TypeValidator<'a>,
    type_parameters: Vec<String>,
    scopes: Vec<HashMap<String, Type>>,
    source: Option<&'a str>,
    resolutions: Resolutions,
    expression_checks: usize,
}

impl Checker<'_> {
    fn check_type(&mut self, kind: &Type, location: Location) -> Result<(), Error> {
        self.validator
            .validate(kind, &self.type_parameters, location)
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
        let Some((struct_name, arguments)) = kind.nominal() else {
            return Err(Error::new(location, "field access requires a struct"));
        };
        let definition = self.program.structures.get(struct_name).ok_or_else(|| {
            Error::new(
                location,
                "field access requires a struct; use match to read an enum payload",
            )
        })?;
        let mapping = generics::bindings(&definition.type_parameters, arguments, location)?;
        definition
            .fields
            .iter()
            .find(|(field, _)| field == name)
            .ok_or_else(|| {
                Error::new(location, format!("unknown field '{name}' in {struct_name}"))
            })?
            .1
            .substitute(&mapping, location)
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
                StatementKind::Call(name, types, arguments) => {
                    self.call(name, types, arguments, None, statement.location)?;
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
        let scopes = self.match_patterns(
            &kind,
            expr.location,
            arms.iter().map(|arm| {
                (
                    arm.location,
                    arm.variant.as_deref(),
                    arm.bindings.as_slice(),
                )
            }),
        )?;
        let mut all_return = !arms.is_empty();
        for (arm, bindings) in arms.iter().zip(scopes) {
            self.scopes.push(bindings);
            let result = self.validate(&arm.body, return_type, loop_depth);
            self.scopes.pop();
            all_return &= result?;
        }
        Ok(all_return)
    }

    fn match_patterns<'a>(
        &self,
        kind: &Type,
        subject_location: Location,
        arms: impl Iterator<Item = (Location, Option<&'a str>, &'a [String])>,
    ) -> Result<Vec<HashMap<String, Type>>, Error> {
        let Some((name, types)) = kind.nominal() else {
            return Err(Error::new(subject_location, "match requires an enum value"));
        };
        let program = self.program;
        let definition = program
            .enumerations
            .get(name)
            .ok_or_else(|| Error::new(subject_location, "match requires an enum value"))?;
        let mut seen = HashSet::new();
        let mut wildcard = false;
        let mut scopes = Vec::new();
        for (location, variant, names) in arms {
            if wildcard || seen.len() == definition.variants.len() {
                return Err(Error::new(location, "unreachable match arm"));
            }
            let mut bindings = HashMap::new();
            if let Some(path) = variant {
                let (enum_type, payload) = enum_variant(program, path, types, location)?;
                require(&enum_type, kind, location)?;
                if !seen.insert(path.rsplit_once("::").unwrap().1.to_owned()) {
                    return Err(Error::new(
                        location,
                        format!("duplicate match arm '{path}'"),
                    ));
                }
                if names.len() != payload.len() {
                    return Err(Error::new(
                        location,
                        format!(
                            "pattern '{path}' expects {} bindings, got {}",
                            payload.len(),
                            names.len()
                        ),
                    ));
                }
                for (binding, kind) in names.iter().zip(payload) {
                    if binding != "_" && bindings.insert(binding.clone(), kind.clone()).is_some() {
                        return Err(Error::new(
                            location,
                            format!("duplicate pattern binding '{binding}'"),
                        ));
                    }
                }
            } else {
                wildcard = true;
            }
            scopes.push(bindings);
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
                subject_location,
                format!("non-exhaustive match; missing variants: {missing}"),
            ));
        }
        Ok(scopes)
    }

    fn match_expression(
        &mut self,
        subject: &Expr,
        arms: &[MatchExprArm],
        expected: Option<&Type>,
    ) -> Result<Type, Error> {
        let kind = self.expr(subject, None)?;
        let scopes = self.match_patterns(
            &kind,
            subject.location,
            arms.iter().map(|arm| {
                (
                    arm.location,
                    arm.variant.as_deref(),
                    arm.bindings.as_slice(),
                )
            }),
        )?;
        if let Some(expected) = expected {
            for (arm, bindings) in arms.iter().zip(&scopes) {
                self.arm_value(&arm.value, bindings, Some(expected))?;
            }
            return Ok(expected.clone());
        }
        let mut inferred = None;
        let mut deferred = None;
        for (index, (arm, bindings)) in arms.iter().zip(&scopes).enumerate() {
            match self.arm_value(&arm.value, bindings, None) {
                Ok(kind) => {
                    inferred = Some((index, kind));
                    break;
                }
                Err(error) if inference::needs_context(&error) => {
                    deferred.get_or_insert(error);
                }
                Err(error) => return Err(error),
            }
        }
        let (first, kind) = inferred.ok_or_else(|| deferred.unwrap())?;
        for (index, (arm, bindings)) in arms.iter().zip(&scopes).enumerate() {
            if index != first {
                self.arm_value(&arm.value, bindings, Some(&kind))?;
            }
        }
        Ok(kind)
    }

    fn if_expression(
        &mut self,
        condition: &Expr,
        then_value: &Expr,
        else_value: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, Error> {
        self.expr(condition, Some(&Type::Boolean))?;
        if let Some(expected) = expected {
            self.expr(then_value, Some(expected))?;
            self.expr(else_value, Some(expected))?;
            return Ok(expected.clone());
        }
        match self.expr(then_value, None) {
            Ok(kind) => {
                self.expr(else_value, Some(&kind))?;
                Ok(kind)
            }
            Err(error) if inference::needs_context(&error) => {
                let kind = self.expr(else_value, None)?;
                self.expr(then_value, Some(&kind))?;
                Ok(kind)
            }
            Err(error) => Err(error),
        }
    }

    fn arm_value(
        &mut self,
        expr: &Expr,
        bindings: &HashMap<String, Type>,
        expected: Option<&Type>,
    ) -> Result<Type, Error> {
        self.scopes.push(bindings.clone());
        let result = self.expr(expr, expected);
        self.scopes.pop();
        result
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
        self.expression_checks += 1;
        if self.expression_checks > 1_000_000 {
            return Err(Error::new(
                expr.location,
                "type inference work exceeds 1000000 expression checks",
            ));
        }
        // Generic calls recursively check their arguments. Keep constructor,
        // array, and operator temporaries out of that recursive stack frame.
        let kind = match &expr.kind {
            ExprKind::Call(name, types, arguments) => {
                self.call(name, types, arguments, expected, expr.location)?
            }
            ExprKind::Match(subject, arms) => self.match_expression(subject, arms, expected)?,
            ExprKind::If(condition, then_value, else_value) => {
                self.if_expression(condition, then_value, else_value, expected)?
            }
            _ => self.expr_inner(expr, expected)?,
        };
        self.expression_type(expr, kind, expected)
    }

    // Validation happens after recursive checking has returned. Keep its
    // diagnostics and type-validation temporaries off the recursive frame.
    fn expression_type(
        &mut self,
        expr: &Expr,
        kind: Type,
        expected: Option<&Type>,
    ) -> Result<Type, Error> {
        if let ExprKind::Call(name, _, _) = &expr.kind {
            if kind == Type::Void {
                return Err(Error::new(
                    expr.location,
                    format!("function '{name}' does not return a value"),
                ));
            }
        }
        self.check_type(&kind, expr.location)?;
        if let Some(expected) = expected {
            require(&kind, expected, expr.location)?;
        }
        Ok(kind)
    }

    fn expr_inner(&mut self, expr: &Expr, expected: Option<&Type>) -> Result<Type, Error> {
        let kind = match &expr.kind {
            ExprKind::Number(_) => Type::Number,
            ExprKind::Quantity(_, kind) => kind.clone(),
            ExprKind::Boolean(_) => Type::Boolean,
            ExprKind::Text(_) => Type::String,
            ExprKind::Variable(name) => self.variable(name, expr.location)?,
            ExprKind::Variant(path, types) => {
                let program = self.program;
                let (enum_name, variant) = path
                    .rsplit_once("::")
                    .ok_or_else(|| Error::new(expr.location, "expected Enum::Variant pattern"))?;
                let definition = program.enumerations.get(enum_name).ok_or_else(|| {
                    Error::new(expr.location, format!("unknown enum '{enum_name}'"))
                })?;
                let payload = definition.variants.get(variant).ok_or_else(|| {
                    Error::new(
                        expr.location,
                        format!("unknown variant '{variant}' in {enum_name}"),
                    )
                })?;
                if !payload.is_empty() {
                    return Err(Error::new(
                        expr.location,
                        format!("variant '{path}' expects {} arguments", payload.len()),
                    ));
                }
                let result = template(enum_name, &definition.type_parameters);
                let types = self.infer(
                    &definition.type_parameters,
                    types,
                    &result,
                    &[],
                    expected,
                    expr.location,
                )?;
                let (kind, _) = enum_variant(program, path, &types, expr.location)?;
                kind
            }
            ExprKind::Call(_, _, _) | ExprKind::Match(_, _) | ExprKind::If(_, _, _) => {
                unreachable!("calls, matches, and conditionals are dispatched by expr")
            }
            ExprKind::Construct(name, types, fields) => {
                let program = self.program;
                let definition = program
                    .structures
                    .get(name)
                    .ok_or_else(|| Error::new(expr.location, format!("unknown struct '{name}'")))?;
                let mut seen = HashSet::new();
                let mut inputs = Vec::new();
                for (field, value) in fields {
                    if !seen.insert(field) {
                        return Err(Error::new(
                            value.location,
                            format!("duplicate field '{field}'"),
                        ));
                    }
                    let (_, formal) = definition
                        .fields
                        .iter()
                        .find(|(name, _)| name == field)
                        .ok_or_else(|| {
                            Error::new(value.location, format!("unknown field '{field}' in {name}"))
                        })?;
                    inputs.push((formal, value));
                }
                for (field, _) in &definition.fields {
                    if !seen.contains(field) {
                        return Err(Error::new(
                            expr.location,
                            format!("missing field '{field}' in {name}"),
                        ));
                    }
                }
                let inferred = types.is_empty() && !definition.type_parameters.is_empty();
                let result = template(name, &definition.type_parameters);
                let types = self.infer(
                    &definition.type_parameters,
                    types,
                    &result,
                    &inputs,
                    expected,
                    expr.location,
                )?;
                let kind = generics::nominal(name, &types);
                self.check_type(&kind, expr.location)?;
                if !inferred {
                    for (field, value) in fields {
                        let expected = self.field(&kind, field, value.location)?;
                        self.expr(value, Some(&expected))?;
                    }
                }
                kind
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
                } else if !elements.is_empty() {
                    let mut inferred = None;
                    let mut deferred = None;
                    for (index, element) in elements.iter().enumerate() {
                        match self.expr(element, None) {
                            Ok(kind) => {
                                inferred = Some((index, kind));
                                break;
                            }
                            Err(error) if inference::needs_context(&error) => {
                                deferred.get_or_insert(error);
                            }
                            Err(error) => return Err(error),
                        }
                    }
                    let (first, kind) = inferred.ok_or_else(|| deferred.unwrap())?;
                    for (index, element) in elements.iter().enumerate() {
                        if index != first {
                            self.expr(element, Some(&kind))?;
                        }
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
            ExprKind::Binary(left, Kind::EqualEqual | Kind::NotEqual, right) => {
                match self.expr(left, None) {
                    Ok(kind) => {
                        self.expr(right, Some(&kind))?;
                    }
                    Err(error) if inference::needs_context(&error) => {
                        let kind = self.expr(right, None)?;
                        self.expr(left, Some(&kind))?;
                    }
                    Err(error) => return Err(error),
                }
                Type::Boolean
            }
            ExprKind::Binary(left, operator, right) => {
                let expected_left =
                    matches!(operator, Kind::And | Kind::Or).then_some(Type::Boolean);
                let left_type = self.expr(left, expected_left.as_ref())?;
                match operator {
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
        Ok(kind)
    }

    fn infer(
        &mut self,
        parameters: &[String],
        supplied: &[Type],
        result: &Type,
        inputs: &[(&Type, &Expr)],
        expected: Option<&Type>,
        location: Location,
    ) -> Result<Vec<Type>, Error> {
        if parameters.is_empty() || !supplied.is_empty() {
            generics::bindings(parameters, supplied, location)?;
            return Ok(supplied.to_vec());
        }
        let mut inference = Inference::new(parameters);
        if let Some(expected) = expected {
            inference.constrain(result, expected, location)?;
        }
        // Retry an ambiguous input only when it gains a new expected type.
        // Rechecking an unchanged failed subtree can otherwise grow the work
        // exponentially for short chains of ambiguous nested calls.
        let mut pending = (0..inputs.len())
            .map(|index| (index, None))
            .collect::<Vec<_>>();
        while !pending.is_empty() {
            let mut attempted = false;
            let mut deferred = Vec::new();
            for (index, previous) in pending {
                let (formal, expr) = inputs[index];
                let expected = inference.expected(formal, expr.location)?;
                if let Some((old_expected, error)) = previous {
                    if old_expected == expected {
                        deferred.push((index, Some((old_expected, error))));
                        continue;
                    }
                }
                attempted = true;
                match self.expr(expr, expected.as_ref()) {
                    Ok(actual) => inference.constrain(formal, &actual, expr.location)?,
                    Err(error) if inference::needs_context(&error) => {
                        deferred.push((index, Some((expected, error))))
                    }
                    Err(error) => return Err(error),
                }
            }
            if !attempted {
                inference.finish(location)?;
                return Err(deferred.remove(0).1.unwrap().1);
            }
            pending = deferred;
        }
        let types = inference.finish(location)?;
        for kind in &types {
            self.check_type(kind, location)?;
        }
        self.resolutions
            .insert(self.source, location, types.clone());
        Ok(types)
    }
    fn call(
        &mut self,
        name: &str,
        types: &[Type],
        arguments: &[Expr],
        expected: Option<&Type>,
        location: Location,
    ) -> Result<Type, Error> {
        if !types.is_empty() && is_builtin(name) {
            return Err(Error::new(
                location,
                "built-ins do not accept type arguments",
            ));
        }
        for kind in types {
            self.check_type(kind, location)?;
        }
        if is_builtin(name) {
            return self.builtin_call(name, arguments, location);
        }
        self.user_call(name, types, arguments, expected, location)
    }

    // Separate dispatch frames keep the full supported expression depth usable
    // in debug builds while inferred function calls check nested arguments.
    fn builtin_call(
        &mut self,
        name: &str,
        arguments: &[Expr],
        location: Location,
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
        unreachable!("only built-ins are dispatched here")
    }

    fn user_call(
        &mut self,
        name: &str,
        types: &[Type],
        arguments: &[Expr],
        expected: Option<&Type>,
        location: Location,
    ) -> Result<Type, Error> {
        let program = self.program;
        if let Some((enum_name, _)) = name.rsplit_once("::") {
            if program.enumerations.contains_key(enum_name) {
                let definition = &program.enumerations[enum_name];
                let variant = name.rsplit_once("::").unwrap().1;
                let payload = definition.variants.get(variant).ok_or_else(|| {
                    Error::new(
                        location,
                        format!("unknown variant '{variant}' in {enum_name}"),
                    )
                })?;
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
                let inferred = types.is_empty() && !definition.type_parameters.is_empty();
                let result = template(enum_name, &definition.type_parameters);
                let inputs = payload.iter().zip(arguments).collect::<Vec<_>>();
                let types = self.infer(
                    &definition.type_parameters,
                    types,
                    &result,
                    &inputs,
                    expected,
                    location,
                )?;
                let (kind, payload) = enum_variant(program, name, &types, location)?;
                self.check_type(&kind, location)?;
                if !inferred {
                    for (argument, expected) in arguments.iter().zip(payload) {
                        self.expr(argument, Some(&expected))?;
                    }
                }
                return Ok(kind);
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
            let result = template(name, &definition.type_parameters);
            let types = self.infer(
                &definition.type_parameters,
                types,
                &result,
                &[],
                expected,
                location,
            )?;
            let kind = generics::nominal(name, &types);
            self.check_type(&kind, location)?;
            return Ok(kind);
        }
        self.function_call(name, types, arguments, expected, location)
    }

    fn function_call(
        &mut self,
        name: &str,
        types: &[Type],
        arguments: &[Expr],
        expected: Option<&Type>,
        location: Location,
    ) -> Result<Type, Error> {
        let program = self.program;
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
        let inferred = types.is_empty() && !function.type_parameters.is_empty();
        let inputs = function
            .parameters
            .iter()
            .map(|(_, kind)| kind)
            .zip(arguments)
            .collect::<Vec<_>>();
        let types = self.infer(
            &function.type_parameters,
            types,
            &function.return_type,
            &inputs,
            expected,
            location,
        )?;
        let mapping = generics::bindings(&function.type_parameters, &types, location)?;
        if !inferred {
            for (argument, (_, expected)) in arguments.iter().zip(&function.parameters) {
                let expected = expected.substitute(&mapping, location)?;
                self.expr(argument, Some(&expected))?;
            }
        }
        let kind = function.return_type.substitute(&mapping, location)?;
        self.check_type(&kind, location)?;
        Ok(kind)
    }
}

fn template(name: &str, parameters: &[String]) -> Type {
    let arguments = parameters
        .iter()
        .cloned()
        .map(Type::Parameter)
        .collect::<Vec<_>>();
    generics::nominal(name, &arguments)
}

fn enum_variant(
    program: &Program,
    path: &str,
    types: &[Type],
    location: Location,
) -> Result<(Type, Vec<Type>), Error> {
    let (name, variant) = path
        .rsplit_once("::")
        .ok_or_else(|| Error::new(location, "expected Enum::Variant pattern"))?;
    let definition = program
        .enumerations
        .get(name)
        .ok_or_else(|| Error::new(location, format!("unknown enum '{name}'")))?;
    let mapping = generics::bindings(&definition.type_parameters, types, location)?;
    let payload = definition
        .variants
        .get(variant)
        .ok_or_else(|| Error::new(location, format!("unknown variant '{variant}' in {name}")))?;
    let payload = payload
        .iter()
        .map(|kind| kind.substitute(&mapping, location))
        .collect::<Result<_, _>>()?;
    Ok((generics::nominal(name, types), payload))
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
