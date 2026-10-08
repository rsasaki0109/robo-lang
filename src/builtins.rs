use crate::types::Type;

pub(crate) fn sensor_type(name: &str) -> Option<Type> {
    match name {
        "distance_ahead" | "position_x" | "position_y" => Some(Type::Distance),
        "heading" => Some(Type::Angle),
        "elapsed" => Some(Type::Duration),
        _ => None,
    }
}

pub(crate) fn is_command(name: &str) -> bool {
    matches!(name, "move" | "turn" | "wait" | "speed" | "print")
}

pub(crate) fn is_builtin(name: &str) -> bool {
    is_command(name)
        || sensor_type(name).is_some()
        || matches!(name, "len" | "str" | "push" | "pop")
}
