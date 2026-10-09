use crate::{
    Error, Location, Program,
    parser::{Access, Expr, ExprKind, Statement, StatementKind},
    types::Type,
};
use std::collections::HashMap;

/// Inference variables belong to this callee. A caller's opaque parameters in
/// actual types are constants, even when their names equal the callee's names.
pub(crate) struct Inference<'a> {
    parameters: &'a [String],
    bindings: HashMap<String, Type>,
}

impl<'a> Inference<'a> {
    pub fn new(parameters: &'a [String]) -> Self {
        Self {
            parameters,
            bindings: HashMap::new(),
        }
    }

    pub fn constrain(
        &mut self,
        formal: &Type,
        actual: &Type,
        location: Location,
    ) -> Result<(), Error> {
        match (formal, actual) {
            (Type::Parameter(name), _) if self.parameters.contains(name) => {
                if let Some(known) = self.bindings.get(name) {
                    if known != actual {
                        return Err(Error::new(
                            location,
                            format!(
                                "conflicting inference for type parameter '{name}': {} and {}",
                                known.name(),
                                actual.name()
                            ),
                        ));
                    }
                } else {
                    self.bindings.insert(name.clone(), actual.clone());
                }
            }
            (Type::Array(formal), Type::Array(actual)) => {
                self.constrain(formal, actual, location)?
            }
            (Type::Applied(name, formals), Type::Applied(other, actuals))
                if name == other && formals.len() == actuals.len() =>
            {
                for (formal, actual) in formals.iter().zip(actuals) {
                    self.constrain(formal, actual, location)?;
                }
            }
            _ if formal == actual => {}
            _ => {
                return Err(Error::new(
                    location,
                    format!("expected {}, got {}", formal.name(), actual.name()),
                ));
            }
        }
        Ok(())
    }

    pub fn expected(&self, formal: &Type, location: Location) -> Result<Option<Type>, Error> {
        fn known(kind: &Type, bindings: &HashMap<String, Type>) -> bool {
            match kind {
                Type::Parameter(name) => bindings.contains_key(name),
                Type::Array(inner) => known(inner, bindings),
                Type::Applied(_, arguments) => arguments.iter().all(|kind| known(kind, bindings)),
                _ => true,
            }
        }
        if known(formal, &self.bindings) {
            Ok(Some(formal.substitute(&self.bindings, location)?))
        } else {
            Ok(None)
        }
    }

    pub fn finish(&self, location: Location) -> Result<Vec<Type>, Error> {
        self.parameters.iter().map(|name| self.bindings.get(name).cloned().ok_or_else(|| {
            Error::new(location, format!("cannot infer type argument '{name}'; provide ::<...> or a type annotation"))
        })).collect()
    }
}

/// These diagnostics mark expressions that can be retried when an enclosing
/// call/array supplies a type. Other type and name errors fail immediately.
pub(crate) fn needs_context(error: &Error) -> bool {
    error.message.starts_with("cannot infer empty array type")
        || error.message.starts_with("cannot infer type argument '")
}

type Site = (Option<String>, usize, usize);
#[derive(Default)]
pub(crate) struct Resolutions(HashMap<Site, Vec<Type>>);

impl Resolutions {
    pub fn insert(&mut self, source: Option<&str>, location: Location, types: Vec<Type>) {
        self.0.insert(
            (source.map(str::to_owned), location.line, location.column),
            types,
        );
    }

    /// Source identity and token location uniquely identify each call. Apply
    /// successful resolutions after checking to keep program definitions
    /// immutable during inference and leave the runtime unaware of inference.
    pub fn apply(mut self, program: &mut Program) {
        self.statements(&mut program.statements, program.source.as_deref());
        for function in program.functions.values_mut() {
            self.statements(&mut function.body, function.source.as_deref());
        }
        debug_assert!(self.0.is_empty(), "every inferred call must be elaborated");
    }

    fn types(&mut self, types: &mut Vec<Type>, source: Option<&str>, location: Location) {
        if let Some(inferred) =
            self.0
                .remove(&(source.map(str::to_owned), location.line, location.column))
        {
            debug_assert!(types.is_empty());
            *types = inferred;
        }
    }
    fn expr(&mut self, expr: &mut Expr, source: Option<&str>) {
        match &mut expr.kind {
            ExprKind::Variant(_, types) => self.types(types, source, expr.location),
            ExprKind::Call(_, types, arguments) => {
                self.types(types, source, expr.location);
                for argument in arguments {
                    self.expr(argument, source);
                }
            }
            ExprKind::Construct(_, types, fields) => {
                self.types(types, source, expr.location);
                for (_, value) in fields {
                    self.expr(value, source);
                }
            }
            ExprKind::If(condition, then_value, else_value) => {
                self.expr(condition, source);
                self.expr(then_value, source);
                self.expr(else_value, source);
            }
            ExprKind::Match(subject, arms) => {
                self.expr(subject, source);
                for arm in arms {
                    self.expr(&mut arm.value, source);
                }
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.expr(element, source);
                }
            }
            ExprKind::Field(base, _)
            | ExprKind::Negate(base)
            | ExprKind::Positive(base)
            | ExprKind::Not(base) => self.expr(base, source),
            ExprKind::Index(base, index) | ExprKind::Binary(base, _, index) => {
                self.expr(base, source);
                self.expr(index, source);
            }
            _ => {}
        }
    }
    fn statements(&mut self, statements: &mut [Statement], source: Option<&str>) {
        for statement in statements {
            match &mut statement.kind {
                StatementKind::Let(_, _, expr)
                | StatementKind::Command(_, expr)
                | StatementKind::Evaluate(expr) => self.expr(expr, source),
                StatementKind::Assign(place, expr) => {
                    for access in &mut place.accesses {
                        if let Access::Index(index, _) = access {
                            self.expr(index, source);
                        }
                    }
                    self.expr(expr, source);
                }
                StatementKind::Call(_, types, arguments) => {
                    self.types(types, source, statement.location);
                    for argument in arguments {
                        self.expr(argument, source);
                    }
                }
                StatementKind::Repeat(expr, body)
                | StatementKind::While(expr, body)
                | StatementKind::For(_, expr, body) => {
                    self.expr(expr, source);
                    self.statements(body, source);
                }
                StatementKind::If(expr, then_body, else_body) => {
                    self.expr(expr, source);
                    self.statements(then_body, source);
                    self.statements(else_body, source);
                }
                StatementKind::Match(expr, arms) => {
                    self.expr(expr, source);
                    for arm in arms {
                        self.statements(&mut arm.body, source);
                    }
                }
                StatementKind::Return(Some(expr)) => self.expr(expr, source),
                _ => {}
            }
        }
    }
}
