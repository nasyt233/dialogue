//! Rich text markup: `<color=red>` spans, newlines and line wrapping.

use unicode_width::UnicodeWidthChar;

use crate::color::{parse_color, TextStyle};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: TextStyle,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StyledLine {
    pub spans: Vec<Span>,
}

impl StyledLine {
    pub fn plain(text: impl Into<String>) -> Self {
        let text = text.into();
        if text.is_empty() {
            Self::default()
        } else {
            Self {
                spans: vec![Span {
                    text,
                    style: TextStyle::default(),
                }],
            }
        }
    }

    pub fn width(&self) -> usize {
        self.spans
            .iter()
            .map(|s| s.text.chars().map(char_width).sum::<usize>())
            .sum()
    }

    #[cfg(test)]
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }

    pub fn push_span(&mut self, text: impl Into<String>, style: TextStyle) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        if let Some(last) = self.spans.last_mut() {
            if last.style == style {
                last.text.push_str(&text);
                return;
            }
        }
        self.spans.push(Span { text, style });
    }
}

pub fn char_width(c: char) -> usize {
    if c == '\n' || c == '\r' {
        0
    } else {
        UnicodeWidthChar::width(c).unwrap_or(0)
    }
}

/// Decode the small set of escapes accepted in command line strings.
///
/// `\n` becomes a newline, `\\n` becomes the two literal characters `\n`,
/// `\t` becomes four spaces and `\:` becomes `:`. Unknown escapes are kept
/// verbatim. Control characters (including ESC) are removed for safety.
pub fn decode_arg(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push_str("    "),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(':') => out.push(':'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            },
            '\r' => {}
            '\t' => out.push_str("    "),
            c if c.is_control() && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

/// Parse markup into styled lines. Supported tags:
///   `<color=red>`, `<color=#ff8800>`, `<bg=blue>`, `<b>`, `<i>`, `<u>`,
///   `<dim>`, `<reverse>`, `<s>` and their closing forms `</color>`, `</b>`...
/// Any closing tag restores the previous style, which makes nesting safe.
pub fn parse_markup(input: &str, base: TextStyle) -> Vec<StyledLine> {
    let mut lines = Vec::new();
    let mut current = StyledLine::default();
    let mut style = base;
    let mut stack: Vec<TextStyle> = Vec::new();
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '\n' => {
                lines.push(std::mem::take(&mut current));
            }
            '<' => {
                // Collect until '>', but only consume it if it is a valid tag.
                let mut raw = String::new();
                let mut lookahead = chars.clone();
                let mut closed = false;
                for c in lookahead.by_ref() {
                    if c == '>' {
                        closed = true;
                        break;
                    }
                    raw.push(c);
                    if raw.len() > 80 {
                        break;
                    }
                }
                if closed {
                    if let Some(new_style) = apply_tag(&raw, style, &mut stack) {
                        chars = lookahead;
                        style = new_style;
                        continue;
                    }
                }
                current.push_span("<", style);
                // If the tag was not valid, its characters will be consumed
                // normally on the following iterations.
                if !closed {
                    continue;
                }
            }
            c => current.push_span(c.to_string(), style),
        }
    }
    lines.push(current);
    lines
}

fn apply_tag(raw: &str, style: TextStyle, stack: &mut Vec<TextStyle>) -> Option<TextStyle> {
    let tag = raw.trim();
    if tag.is_empty() {
        return None;
    }
    let lower = tag.to_ascii_lowercase();
    if lower.starts_with('/') {
        // A closing tag restores the style from before the matching opener.
        if stack.is_empty() {
            return Some(style);
        }
        return Some(stack.pop().unwrap());
    }
    let mut next = style;
    let mut recognized = false;
    let parts: Vec<&str> = lower
        .split([',', ' ', ';'])
        .filter(|s| !s.trim().is_empty())
        .collect();
    for part in parts {
        let (key, value) = match part.split_once('=') {
            Some((k, v)) => (k.trim(), Some(v.trim().to_string())),
            None => match part.split_once(':') {
                Some((k, v)) => (k.trim(), Some(v.trim().to_string())),
                None => (part, None),
            },
        };
        match (key, value.as_deref()) {
            ("color" | "fg" | "foreground", Some(v)) => {
                if let Some(c) = parse_color(v) {
                    next.fg = Some(c);
                    recognized = true;
                }
            }
            ("bg" | "background", Some(v)) => {
                if let Some(c) = parse_color(v) {
                    next.bg = Some(c);
                    recognized = true;
                }
            }
            ("color" | "fg" | "foreground", None) => {
                // allow <color red> as a convenience
                if let Some(v) = tag.split_whitespace().nth(1) {
                    if let Some(c) = parse_color(v) {
                        next.fg = Some(c);
                        recognized = true;
                    }
                }
            }
            ("b" | "bold", None) => {
                next.attrs.bold = true;
                recognized = true;
            }
            ("i" | "italic", None) => {
                next.attrs.italic = true;
                recognized = true;
            }
            ("u" | "underline", None) => {
                next.attrs.underline = true;
                recognized = true;
            }
            ("dim" | "faint", None) => {
                next.attrs.dim = true;
                recognized = true;
            }
            ("reverse" | "inverse", None) => {
                next.attrs.reverse = true;
                recognized = true;
            }
            ("s" | "strike" | "strikethrough", None) => {
                next.attrs.strikethrough = true;
                recognized = true;
            }
            _ => {}
        }
    }
    if recognized {
        stack.push(style);
        Some(next)
    } else {
        None
    }
}

/// Wrap styled lines to a maximum cell width. Breaks preferentially at spaces,
/// but falls back to breaking between any two characters (important for CJK).
pub fn wrap_lines(lines: &[StyledLine], width: usize) -> Vec<StyledLine> {
    let width = width.max(1);
    let mut out = Vec::new();
    for line in lines {
        wrap_one(line, width, &mut out);
    }
    out
}

fn wrap_one(line: &StyledLine, width: usize, out: &mut Vec<StyledLine>) {
    let glyphs: Vec<(char, TextStyle)> = line
        .spans
        .iter()
        .flat_map(|span| span.text.chars().map(move |c| (c, span.style)))
        .filter(|(c, _)| !c.is_control())
        .collect();
    if glyphs.is_empty() {
        out.push(StyledLine::default());
        return;
    }
    let mut current: Vec<(char, TextStyle)> = Vec::new();
    let mut current_w = 0usize;
    let mut last_space: Option<usize> = None;

    for (c, style) in glyphs {
        let w = char_width(c);
        if current_w + w > width && !current.is_empty() {
            let break_at = last_space.unwrap_or(current.len());
            let mut head: Vec<(char, TextStyle)> = current.drain(..break_at).collect();
            // Drop the space we broke on.
            if let Some((ch, _)) = current.first() {
                if *ch == ' ' {
                    current.remove(0);
                }
            }
            while matches!(head.last(), Some((' ', _))) {
                head.pop();
            }
            out.push(chars_to_line(&head));
            current_w = current.iter().map(|(c, _)| char_width(*c)).sum();
            last_space = current.iter().rposition(|(c, _)| *c == ' ');
        }
        if c == ' ' {
            last_space = Some(current.len());
        }
        current.push((c, style));
        current_w += w;
    }
    while matches!(current.last(), Some((' ', _))) {
        current.pop();
    }
    out.push(chars_to_line(&current));
}

fn chars_to_line(chars: &[(char, TextStyle)]) -> StyledLine {
    let mut line = StyledLine::default();
    for (c, style) in chars {
        line.push_span(c.to_string(), *style);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;

    #[test]
    fn decodes_escapes() {
        assert_eq!(decode_arg("a\\nb"), "a\nb");
        assert_eq!(decode_arg("a\\\\nb"), "a\\nb");
        assert_eq!(decode_arg("时间\\:"), "时间:");
        assert_eq!(decode_arg("x\\ty"), "x    y");
    }

    #[test]
    fn parses_color_markup() {
        let lines = parse_markup("hello <color=red>red</color> world", TextStyle::default());
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text(), "hello red world");
        assert_eq!(lines[0].spans[1].style.fg, Some(Color::Indexed(9)));
    }

    #[test]
    fn parses_hex_and_bold() {
        let lines = parse_markup("<b><color=#ff0000>ok</color></b>", TextStyle::default());
        assert_eq!(lines[0].spans[0].style.fg, Some(Color::Rgb(255, 0, 0)));
        assert!(lines[0].spans[0].style.attrs.bold);
    }

    #[test]
    fn wraps_cjk_and_words() {
        let lines = vec![StyledLine::plain("你好世界你好世界")];
        let wrapped = wrap_lines(&lines, 4);
        assert_eq!(
            wrapped.iter().map(|l| l.text()).collect::<Vec<_>>(),
            vec!["你好", "世界", "你好", "世界"]
        );
        let lines = vec![StyledLine::plain("hello world foo")];
        let wrapped = wrap_lines(&lines, 8);
        assert_eq!(
            wrapped.iter().map(|l| l.text()).collect::<Vec<_>>(),
            vec!["hello", "world", "foo"]
        );
    }

    #[test]
    fn unclosed_markup_applies_to_rest() {
        let lines = parse_markup("a<color=green>b", TextStyle::default());
        assert_eq!(lines[0].spans.len(), 2);
    }
}
