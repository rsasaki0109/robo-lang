use crate::{Error, Location};

pub(crate) const MAX_STRING_BYTES: usize = 65_536;

/// Immutable UTF-8 data, shared by literals and values. Cache scalar length so
/// len() is constant time; indexed reads explicitly charge for scanning.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TextValue {
    pub text: String,
    pub characters: usize,
}

impl TextValue {
    pub fn from_character(character: char) -> Self {
        Self {
            text: character.to_string(),
            characters: 1,
        }
    }

    pub fn new(text: String, location: Location) -> Result<Self, Error> {
        if text.len() > MAX_STRING_BYTES {
            return Err(Error::new(location, "string exceeds 65536 UTF-8 bytes"));
        }
        let characters = text.chars().count();
        Ok(Self { text, characters })
    }
}
