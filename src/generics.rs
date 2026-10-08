use crate::{Error, Location, Program, types::Type};
use std::collections::{HashMap, HashSet};

pub(crate) fn bindings(
    parameters: &[String],
    arguments: &[Type],
    location: Location,
) -> Result<HashMap<String, Type>, Error> {
    if parameters.len() != arguments.len() {
        return Err(Error::new(
            location,
            format!(
                "expected {} type arguments, got {}",
                parameters.len(),
                arguments.len()
            ),
        ));
    }
    Ok(parameters
        .iter()
        .cloned()
        .zip(arguments.iter().cloned())
        .collect())
}

pub(crate) fn nominal(name: &str, arguments: &[Type]) -> Type {
    if arguments.is_empty() {
        Type::Named(name.into())
    } else {
        Type::Applied(name.into(), arguments.to_vec())
    }
}

pub(crate) struct TypeValidator<'a> {
    program: &'a Program,
    cache: HashMap<Type, usize>,
    applications: usize,
}

impl<'a> TypeValidator<'a> {
    pub fn new(program: &'a Program) -> Self {
        Self {
            program,
            cache: HashMap::new(),
            applications: 0,
        }
    }

    pub fn validate(
        &mut self,
        kind: &Type,
        parameters: &[String],
        location: Location,
    ) -> Result<(), Error> {
        fn parameters_known(
            kind: &Type,
            parameters: &[String],
            location: Location,
        ) -> Result<(), Error> {
            match kind {
                Type::Parameter(name) if !parameters.contains(name) => {
                    return Err(Error::new(
                        location,
                        format!("unknown type parameter '{name}'"),
                    ));
                }
                Type::Array(inner) => parameters_known(inner, parameters, location)?,
                Type::Applied(_, arguments) => {
                    for kind in arguments {
                        parameters_known(kind, parameters, location)?;
                    }
                }
                _ => {}
            }
            Ok(())
        }
        if kind.nodes() > 4096 {
            return Err(Error::new(
                location,
                "generic type expansion exceeds 4096 nodes",
            ));
        }
        parameters_known(kind, parameters, location)?;
        self.depth(kind, 0, location).map(|_| ())
    }

    fn depth(&mut self, kind: &Type, level: usize, location: Location) -> Result<usize, Error> {
        if let Some(&depth) = self.cache.get(kind) {
            if level + depth > 32 {
                return Err(Error::new(location, "aggregate type nesting exceeds 32"));
            }
            return Ok(depth);
        }
        let depth = match kind {
            Type::Array(inner) => {
                if level >= 32 {
                    return Err(Error::new(location, "aggregate type nesting exceeds 32"));
                }
                1 + self.depth(inner, level + 1, location)?
            }
            Type::Named(name) | Type::Applied(name, _) => {
                if level >= 32 {
                    return Err(Error::new(location, "aggregate type nesting exceeds 32"));
                }
                let program = self.program;
                let (parameters, fields, definition_location, source): (_, Vec<_>, _, _) =
                    if let Some(record) = program.structures.get(name) {
                        (
                            &record.type_parameters,
                            record.fields.iter().map(|(_, kind)| kind).collect(),
                            record.location,
                            record.source.as_deref(),
                        )
                    } else if let Some(enumeration) = program.enumerations.get(name) {
                        (
                            &enumeration.type_parameters,
                            enumeration.variants.values().flatten().collect(),
                            enumeration.location,
                            enumeration.source.as_deref(),
                        )
                    } else {
                        return Err(Error::new(location, format!("unknown type '{name}'")));
                    };
                let (_, arguments) = kind.nominal().unwrap();
                let mapping = bindings(parameters, arguments, location)?;
                if matches!(kind, Type::Applied(_, _)) && !kind.contains_parameter() {
                    if self.applications >= 512 {
                        return Err(Error::new(
                            location,
                            "generic type instantiation count exceeds 512",
                        ));
                    }
                    self.applications += 1;
                }
                let mut depth = 1;
                for argument in arguments {
                    depth = depth.max(1 + self.depth(argument, level + 1, location)?);
                }
                for field in fields {
                    let field = field
                        .substitute(&mapping, definition_location)
                        .map_err(|e| e.in_source(source))?;
                    depth = depth.max(
                        1 + self
                            .depth(&field, level + 1, definition_location)
                            .map_err(|e| e.in_source(source))?,
                    );
                }
                depth
            }
            _ => 0,
        };
        if level + depth > 32 {
            return Err(Error::new(location, "aggregate type nesting exceeds 32"));
        }
        self.cache.insert(kind.clone(), depth);
        Ok(depth)
    }
}

/// Reject cycles in template definitions independently of concrete arguments.
/// Finite uses such as Option<Option<number>> remain valid.
pub(crate) fn check_cycles(program: &Program) -> Result<(), Error> {
    fn visit(
        name: &str,
        program: &Program,
        done: &mut HashSet<String>,
        visiting: &mut HashSet<String>,
        level: usize,
        location: Location,
    ) -> Result<(), Error> {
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
        if done.contains(name) {
            return Ok(());
        }
        if level >= 32 {
            return Err(Error::new(location, "aggregate type nesting exceeds 32"));
        }
        let (fields, location, source): (Vec<_>, _, _) =
            if let Some(record) = program.structures.get(name) {
                (
                    record.fields.iter().map(|(_, kind)| kind).collect(),
                    record.location,
                    record.source.as_deref(),
                )
            } else if let Some(enumeration) = program.enumerations.get(name) {
                (
                    enumeration.variants.values().flatten().collect(),
                    enumeration.location,
                    enumeration.source.as_deref(),
                )
            } else {
                return Err(Error::new(location, format!("unknown type '{name}'")));
            };
        fn references(kind: &Type, names: &mut Vec<String>) {
            match kind {
                Type::Named(name) => names.push(name.clone()),
                Type::Applied(name, arguments) => {
                    names.push(name.clone());
                    for argument in arguments {
                        references(argument, names);
                    }
                }
                Type::Array(inner) => references(inner, names),
                _ => {}
            }
        }
        visiting.insert(name.into());
        for field in fields {
            let mut names = Vec::new();
            references(field, &mut names);
            for name in names {
                visit(&name, program, done, visiting, level + 1, location)
                    .map_err(|e| e.in_source(source))?;
            }
        }
        visiting.remove(name);
        done.insert(name.into());
        Ok(())
    }
    let mut done = HashSet::new();
    for (name, definition) in &program.structures {
        visit(
            name,
            program,
            &mut done,
            &mut HashSet::new(),
            0,
            definition.location,
        )
        .map_err(|e| e.in_source(definition.source.as_deref()))?;
    }
    for (name, definition) in &program.enumerations {
        visit(
            name,
            program,
            &mut done,
            &mut HashSet::new(),
            0,
            definition.location,
        )
        .map_err(|e| e.in_source(definition.source.as_deref()))?;
    }
    Ok(())
}
