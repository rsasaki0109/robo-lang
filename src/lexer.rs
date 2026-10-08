use crate::{Error, Location, text::MAX_STRING_BYTES, types::Type};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Kind {
    Number(f64),
    Quantity(f64, Type),
    Name(String),
    Text(String),
    Plus,
    Minus,
    Star,
    Slash,
    Equal,
    EqualEqual,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
    Bang,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Dot,
    Semicolon,
    Comma,
    Colon,
    DoubleColon,
    Arrow,
    FatArrow,
    Eof,
}

#[derive(Clone, Debug)]
pub(crate) struct Token {
    pub kind: Kind,
    pub location: Location,
}

pub(crate) fn lex(source: &str) -> Result<Vec<Token>, Error> {
    let mut scanner = Scanner {
        chars: source.chars().peekable(),
        location: Location { line: 1, column: 1 },
    };
    let mut tokens = Vec::new();
    while let Some(&c) = scanner.chars.peek() {
        if c.is_whitespace() {
            scanner.next();
            continue;
        }
        let location = scanner.location;
        scanner.next();
        let kind = match c {
            '/' if scanner.chars.peek() == Some(&'/') => {
                while scanner.chars.peek().is_some_and(|c| *c != '\n') {
                    scanner.next();
                }
                continue;
            }
            '+' => Kind::Plus,
            '-' => {
                if scanner.consume('>') {
                    Kind::Arrow
                } else {
                    Kind::Minus
                }
            }
            '*' => Kind::Star,
            '/' => Kind::Slash,
            '=' => {
                if scanner.consume('>') {
                    Kind::FatArrow
                } else if scanner.consume('=') {
                    Kind::EqualEqual
                } else {
                    Kind::Equal
                }
            }
            '!' => {
                if scanner.consume('=') {
                    Kind::NotEqual
                } else {
                    Kind::Bang
                }
            }
            '<' => {
                if scanner.consume('=') {
                    Kind::LessEqual
                } else {
                    Kind::Less
                }
            }
            '>' => {
                if scanner.consume('=') {
                    Kind::GreaterEqual
                } else {
                    Kind::Greater
                }
            }
            '&' if scanner.consume('&') => Kind::And,
            '|' if scanner.consume('|') => Kind::Or,
            '(' => Kind::LeftParen,
            ')' => Kind::RightParen,
            '{' => Kind::LeftBrace,
            '}' => Kind::RightBrace,
            '[' => Kind::LeftBracket,
            ']' => Kind::RightBracket,
            '.' => Kind::Dot,
            ';' => Kind::Semicolon,
            ',' => Kind::Comma,
            ':' => {
                if scanner.consume(':') {
                    Kind::DoubleColon
                } else {
                    Kind::Colon
                }
            }
            '"' => Kind::Text(scanner.string(location)?),
            c if c.is_ascii_digit() => scanner.number(c, location)?,
            c if c.is_ascii_alphabetic() || c == '_' => {
                let mut name = String::from(c);
                while scanner
                    .chars
                    .peek()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
                {
                    name.push(scanner.next().unwrap());
                }
                Kind::Name(name)
            }
            _ => return Err(Error::new(location, format!("unexpected character '{c}'"))),
        };
        tokens.push(Token { kind, location });
        if tokens.len() > 100_000 {
            return Err(Error::new(location, "program exceeds 100000 tokens"));
        }
    }
    tokens.push(Token {
        kind: Kind::Eof,
        location: scanner.location,
    });
    Ok(tokens)
}

struct Scanner<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    location: Location,
}

impl Scanner<'_> {
    fn consume(&mut self, expected: char) -> bool {
        if self.chars.peek() == Some(&expected) {
            self.next();
            true
        } else {
            false
        }
    }

    fn next(&mut self) -> Option<char> {
        let c = self.chars.next()?;
        if c == '\n' {
            self.location.line += 1;
            self.location.column = 1;
        } else {
            self.location.column += 1;
        }
        Some(c)
    }

    fn number(&mut self, first: char, location: Location) -> Result<Kind, Error> {
        let mut text = String::from(first);
        while self.chars.peek().is_some_and(char::is_ascii_digit) {
            text.push(self.next().unwrap());
        }
        if self.chars.peek() == Some(&'.') {
            text.push(self.next().unwrap());
            while self.chars.peek().is_some_and(char::is_ascii_digit) {
                text.push(self.next().unwrap());
            }
        }
        if self.chars.peek().is_some_and(|c| *c == 'e' || *c == 'E') {
            text.push(self.next().unwrap());
            if self.chars.peek().is_some_and(|c| *c == '+' || *c == '-') {
                text.push(self.next().unwrap());
            }
            while self.chars.peek().is_some_and(char::is_ascii_digit) {
                text.push(self.next().unwrap());
            }
        }
        let value: f64 = text
            .parse()
            .map_err(|_| Error::new(location, "invalid number"))?;
        if !value.is_finite() {
            return Err(Error::new(location, "number must be finite"));
        }
        let mut unit = String::new();
        while self
            .chars
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            unit.push(self.next().unwrap());
        }
        if unit.is_empty() {
            return Ok(Kind::Number(value));
        }
        // Recognize a contiguous speed suffix without consuming division by
        // an identifier such as `seconds` or `speed_factor`.
        let mut following = self.chars.clone();
        if matches!(unit.as_str(), "m" | "cm")
            && following.next() == Some('/')
            && following.next() == Some('s')
            && !following
                .peek()
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            self.next();
            self.next();
            unit.push_str("/s");
        }
        let (kind, scale) = match unit.as_str() {
            "m" => (Type::Distance, 1.0),
            "cm" => (Type::Distance, 0.01),
            "s" => (Type::Duration, 1.0),
            "ms" => (Type::Duration, 0.001),
            "deg" => (Type::Angle, 1.0),
            "m/s" => (Type::Speed, 1.0),
            "cm/s" => (Type::Speed, 0.01),
            _ => return Err(Error::new(location, format!("unknown unit '{unit}'"))),
        };
        Ok(Kind::Quantity(value * scale, kind))
    }

    fn string(&mut self, location: Location) -> Result<String, Error> {
        let mut text = String::new();
        while let Some(c) = self.next() {
            match c {
                '"' => return Ok(text),
                '\n' => return Err(Error::new(location, "newline in string; use \\n")),
                '\\' => match self.next() {
                    Some('n') => text.push('\n'),
                    Some('t') => text.push('\t'),
                    Some('r') => text.push('\r'),
                    Some('0') => text.push('\0'),
                    Some('"') => text.push('"'),
                    Some('\\') => text.push('\\'),
                    _ => return Err(Error::new(location, "invalid string escape")),
                },
                _ => text.push(c),
            }
            if text.len() > MAX_STRING_BYTES {
                return Err(Error::new(location, "string exceeds 65536 UTF-8 bytes"));
            }
        }
        Err(Error::new(location, "unterminated string"))
    }
}
