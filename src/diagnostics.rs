use crate::Error;

pub(crate) fn render(error: &Error, source: &str) -> String {
    let header: String = error.to_string().chars().map(visible).collect();
    let Some(line_index) = error.location.line.checked_sub(1) else {
        return header;
    };
    let Some(column) = error.location.column.checked_sub(1) else {
        return header;
    };
    let Some(line) = source.split('\n').nth(line_index) else {
        return header;
    };
    let line = line.strip_suffix('\r').unwrap_or(line);
    let length = line.chars().count();
    if column > length {
        return header;
    }
    // A source can contain a very long physical line. Show at most 120 scalar
    // values around the error, with room for a caret at end of input.
    let start = column.saturating_sub(40);
    let end = length.min(start.saturating_add(120));
    let mut excerpt = String::new();
    let mut caret = 0;
    if start > 0 {
        excerpt.push_str("...");
        caret = 3;
    }
    for (index, c) in line.chars().enumerate().skip(start).take(end - start) {
        let text = visible(c);
        if index < column {
            caret += text.chars().count();
        }
        excerpt.push_str(&text);
    }
    if end < length {
        excerpt.push_str("...");
    }
    let line_number = error.location.line;
    let gutter = " ".repeat(line_number.to_string().len());
    format!(
        "{header}\n{line_number} | {excerpt}\n{gutter} | {}^",
        " ".repeat(caret)
    )
}

fn visible(c: char) -> String {
    if c == '\t' {
        "    ".into()
    } else if c.is_control() {
        c.escape_default().to_string()
    } else {
        c.to_string()
    }
}
