use crate::types::Type;

pub(crate) fn sensor_type(name: &str) -> Option<Type> {
    match name {
        "distance_ahead" | "position_x" | "position_y" => Some(Type::Distance),
        "heading" => Some(Type::Angle),
        "elapsed" => Some(Type::Duration),
        _ => None,
    }
}
