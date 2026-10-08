/// Static types and the supported dimensional arithmetic shared by checking
/// and execution. Quantity values use metres, seconds, degrees, and m/s.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    Array(Box<Type>),
}

impl Type {
    pub fn name(&self) -> String {
        match self {
            Self::Named(name) => return name.clone(),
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
