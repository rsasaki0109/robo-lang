/// Static types and the supported dimensional arithmetic shared by checking
/// and execution. Quantity values use metres, seconds, degrees, and m/s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Type {
    Number,
    Boolean,
    String,
    Void,
    Distance,
    Duration,
    Angle,
    Speed,
    Named(String),
    Applied(String, Vec<Type>),
    Parameter(String),
    Array(Box<Type>),
}

impl Type {
    pub fn name(&self) -> String {
        match self {
            Self::Named(name) => return name.clone(),
            Self::Parameter(name) => return name.clone(),
            Self::Applied(name, arguments) => {
                return format!(
                    "{name}<{}>",
                    arguments
                        .iter()
                        .map(Type::name)
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            Self::Array(inner) => return format!("[{}]", inner.name()),
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::String => "string",
            Self::Void => "no return value",
            Self::Distance => "distance",
            Self::Duration => "duration",
            Self::Angle => "angle",
            Self::Speed => "speed",
        }
        .into()
    }

    pub fn numeric(&self) -> bool {
        matches!(
            self,
            Self::Number | Self::Distance | Self::Duration | Self::Angle | Self::Speed
        )
    }

    pub fn nominal(&self) -> Option<(&str, &[Type])> {
        match self {
            Self::Named(name) => Some((name, &[])),
            Self::Applied(name, arguments) => Some((name, arguments)),
            _ => None,
        }
    }

    pub fn nodes(&self) -> usize {
        match self {
            Self::Array(inner) => 1 + inner.nodes(),
            Self::Applied(_, arguments) => 1 + arguments.iter().map(Type::nodes).sum::<usize>(),
            _ => 1,
        }
    }

    pub fn contains_parameter(&self) -> bool {
        match self {
            Self::Parameter(_) => true,
            Self::Array(inner) => inner.contains_parameter(),
            Self::Applied(_, arguments) => arguments.iter().any(Type::contains_parameter),
            _ => false,
        }
    }

    pub fn substitute(
        &self,
        bindings: &std::collections::HashMap<String, Type>,
        location: crate::Location,
    ) -> Result<Self, crate::Error> {
        fn build(
            kind: &Type,
            bindings: &std::collections::HashMap<String, Type>,
            remaining: &mut usize,
            location: crate::Location,
        ) -> Result<Type, crate::Error> {
            let cost = match kind {
                Type::Parameter(name) => bindings.get(name).map_or(1, Type::nodes),
                _ => 1,
            };
            if cost > *remaining {
                return Err(crate::Error::new(
                    location,
                    "generic type expansion exceeds 4096 nodes",
                ));
            }
            *remaining -= cost;
            Ok(match kind {
                Type::Parameter(name) => bindings.get(name).unwrap_or(kind).clone(),
                Type::Array(inner) => {
                    Type::Array(Box::new(build(inner, bindings, remaining, location)?))
                }
                Type::Applied(name, arguments) => Type::Applied(
                    name.clone(),
                    arguments
                        .iter()
                        .map(|kind| build(kind, bindings, remaining, location))
                        .collect::<Result<_, _>>()?,
                ),
                _ => kind.clone(),
            })
        }
        build(self, bindings, &mut 4096, location)
    }

    pub fn suffix(&self) -> &'static str {
        match self {
            Self::Distance => "m",
            Self::Duration => "s",
            Self::Angle => "deg",
            Self::Speed => "m/s",
            _ => "",
        }
    }

    pub fn multiply(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (Self::Number, kind) | (kind, Self::Number) if kind.numeric() => Some(kind.clone()),
            (Self::Speed, Self::Duration) | (Self::Duration, Self::Speed) => Some(Self::Distance),
            _ => None,
        }
    }

    pub fn divide(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (left, right) if left == right && left.numeric() => Some(Self::Number),
            (kind, Self::Number) if kind.numeric() => Some(kind.clone()),
            (Self::Distance, Self::Duration) => Some(Self::Speed),
            (Self::Distance, Self::Speed) => Some(Self::Duration),
            _ => None,
        }
    }
}
