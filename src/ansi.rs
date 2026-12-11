//! A small ANSI terminal emulator.
//!
//! Piped input such as `neofetch | dialogue msgbox ...` is parsed into a grid
//! of styled cells, keeping the original colours, spacing and cursor tricks
//! instead of dumping raw escape sequences into the dialog.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::color::{Color, TextStyle};

const MAX_COLS: usize = 400;
const MAX_ROWS: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnsiCell {
    pub symbol: String,
    pub style: TextStyle,
    pub cont: bool,
}

impl AnsiCell {
    fn blank() -> Self {
        Self {
            symbol: " ".to_string(),
            style: TextStyle::default(),
            cont: false,
        }
    }

    fn is_default(&self) -> bool {
        self.symbol == " " && self.style == TextStyle::default() && !self.cont
    }
}

#[derive(Clone, Debug, Default)]
pub struct AnsiScreen {
    pub width: usize,
    pub height: usize,
    /// Rows of exactly `width` cells.
    pub rows: Vec<Vec<AnsiCell>>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Cursor {
    x: usize,
    y: usize,
}

pub fn parse(input: &[u8]) -> AnsiScreen {
    Parser::new().run(input)
}

struct Parser {
    cells: Vec<Vec<AnsiCell>>,
    x: usize,
    y: usize,
    saved: Cursor,
    style: TextStyle,
    /// Highest reached cursor / written positions, used for bounding.
    max_x: usize,
    max_y: usize,
}

impl Parser {
    fn new() -> Self {
        Self {
            cells: vec![vec![AnsiCell::blank()]],
            x: 0,
            y: 0,
            saved: Cursor::default(),
            style: TextStyle::default(),
            max_x: 0,
            max_y: 0,
        }
    }

    fn run(mut self, input: &[u8]) -> AnsiScreen {
        let text = String::from_utf8_lossy(input);
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            match c {
                '\x1b' => {
                    i = self.escape(&chars, i);
                }
                '\n' => {
                    self.newline();
                    i += 1;
                }
                '\r' => {
                    self.x = 0;
                    i += 1;
                }
                '\t' => {
                    let next = (self.x / 8 + 1) * 8;
                    self.x = next.min(MAX_COLS - 1);
                    i += 1;
                }
                '\x08' => {
                    self.x = self.x.saturating_sub(1);
                    i += 1;
                }
                '\x0b' | '\x0c' => {
                    self.newline();
                    i += 1;
                }
                c if c.is_control() => {
                    i += 1;
                }
                _ => {
                    self.write_char(c);
                    i += 1;
                }
            }
        }
        self.finish()
    }

    fn newline(&mut self) {
        self.x = 0;
        self.y = (self.y + 1).min(MAX_ROWS - 1);
    }

    fn ensure(&mut self, x: usize, y: usize) {
        let y = y.min(MAX_ROWS - 1);
        while self.cells.len() <= y {
            self.cells.push(vec![AnsiCell::blank()]);
        }
        let row = &mut self.cells[y];
        while row.len() <= x {
            row.push(AnsiCell::blank());
        }
    }

    fn write_char(&mut self, ch: char) {
        let width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if width == 0 {
            if self.x > 0 && self.y < self.cells.len() {
                if let Some(cell) = self.cells[self.y].get_mut(self.x - 1) {
                    if !cell.cont {
                        cell.symbol.push(ch);
                    }
                }
            }
            return;
        }
        if self.x >= MAX_COLS || self.y >= MAX_ROWS {
            return;
        }
        if width >= 2 && self.x + 1 >= MAX_COLS {
            return;
        }
        self.ensure(self.x, self.y);
        self.cells[self.y][self.x] = AnsiCell {
            symbol: ch.to_string(),
            style: self.style,
            cont: false,
        };
        if width >= 2 {
            self.ensure(self.x + 1, self.y);
            self.cells[self.y][self.x + 1] = AnsiCell {
                symbol: String::new(),
                style: self.style,
                cont: true,
            };
        }
        self.x += width;
        self.max_x = self.max_x.max(self.x);
        self.max_y = self.max_y.max(self.y + 1);
    }

    /// Consume an escape sequence starting at `start` (which is ESC).
    fn escape(&mut self, chars: &[char], start: usize) -> usize {
        let mut i = start + 1;
        let Some(&next) = chars.get(i) else {
            return i;
        };
        match next {
            '[' => {
                i += 1;
                let begin = i;
                while i < chars.len() {
                    let c = chars[i];
                    // Parameter and intermediate bytes.
                    if ('\x30'..='\x3f').contains(&c) || ('\x20'..='\x2f').contains(&c) {
                        i += 1;
                    } else {
                        break;
                    }
                }
                let param: String = chars[begin..i].iter().collect();
                if let Some(&final_char) = chars.get(i) {
                    i += 1;
                    self.csi(&param, final_char);
                }
                i
            }
            ']' => {
                // OSC: consume until BEL or ST.
                i += 1;
                while i < chars.len() {
                    if chars[i] == '\x07' {
                        i += 1;
                        break;
                    }
                    if chars[i] == '\x1b' && chars.get(i + 1) == Some(&'\\') {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                i
            }
            '7' => {
                self.saved = Cursor {
                    x: self.x,
                    y: self.y,
                };
                i + 1
            }
            '8' => {
                self.x = self.saved.x.min(MAX_COLS - 1);
                self.y = self.saved.y.min(MAX_ROWS - 1);
                i + 1
            }
            'c' => {
                self.cells = vec![vec![AnsiCell::blank()]];
                self.x = 0;
                self.y = 0;
                self.style = TextStyle::default();
                i + 1
            }
            '(' | ')' | '#' | '%' => {
                // Two-byte sequences such as ESC ( B (charset selection).
                i + 2
            }
            _ => i + 1,
        }
    }

    fn csi(&mut self, params: &str, final_char: char) {
        let private = params.starts_with('?') || params.starts_with('>');
        let clean = params.trim_start_matches(['?', '>', '<', '=', '!']);
        let nums: Vec<usize> = clean
            .split(';')
            .map(|p| p.split(':').next().unwrap_or(""))
            .map(|p| p.parse::<usize>().unwrap_or(0))
            .collect();
        let n = |idx: usize, default: usize| -> usize {
            nums.get(idx)
                .copied()
                .filter(|v| *v != 0)
                .unwrap_or(default)
        };
        match final_char {
            'A' => self.y = self.y.saturating_sub(n(0, 1)),
            'B' => self.y = self.y.saturating_add(n(0, 1)).min(MAX_ROWS - 1),
            'C' => self.x = self.x.saturating_add(n(0, 1)).min(MAX_COLS - 1),
            'D' => self.x = self.x.saturating_sub(n(0, 1)),
            'E' => {
                self.x = 0;
                self.y = self.y.saturating_add(n(0, 1)).min(MAX_ROWS - 1);
            }
            'F' => {
                self.x = 0;
                self.y = self.y.saturating_sub(n(0, 1));
            }
            'G' => self.x = n(0, 1).saturating_sub(1).min(MAX_COLS - 1),
            'd' => self.y = n(0, 1).saturating_sub(1).min(MAX_ROWS - 1),
            'H' | 'f' => {
                self.y = n(0, 1).saturating_sub(1).min(MAX_ROWS - 1);
                self.x = n(1, 1).saturating_sub(1).min(MAX_COLS - 1);
            }
            'J' => {
                let mode = nums.first().copied().unwrap_or(0);
                self.ensure(self.x, self.y);
                match mode {
                    0 => {
                        for x in self.x..self.cells[self.y].len() {
                            self.cells[self.y][x] = AnsiCell::blank();
                        }
                        for row in self.cells.iter_mut().skip(self.y + 1) {
                            for cell in row.iter_mut() {
                                *cell = AnsiCell::blank();
                            }
                        }
                    }
                    1 => {
                        for yy in 0..self.y {
                            for cell in self.cells[yy].iter_mut() {
                                *cell = AnsiCell::blank();
                            }
                        }
                        for x in 0..=self.x.min(self.cells[self.y].len().saturating_sub(1)) {
                            self.cells[self.y][x] = AnsiCell::blank();
                        }
                    }
                    2 | 3 => {
                        for row in self.cells.iter_mut() {
                            for cell in row.iter_mut() {
                                *cell = AnsiCell::blank();
                            }
                        }
                    }
                    _ => {}
                }
            }
            'K' => {
                let mode = nums.first().copied().unwrap_or(0);
                self.ensure(self.x, self.y);
                let len = self.cells[self.y].len();
                match mode {
                    0 => {
                        for x in self.x..len {
                            self.cells[self.y][x] = AnsiCell::blank();
                        }
                    }
                    1 => {
                        for x in 0..=self.x.min(len.saturating_sub(1)) {
                            self.cells[self.y][x] = AnsiCell::blank();
                        }
                    }
                    2 => {
                        for cell in self.cells[self.y].iter_mut() {
                            *cell = AnsiCell::blank();
                        }
                    }
                    _ => {}
                }
            }
            'X' => {
                let count = n(0, 1);
                self.ensure(self.x + count, self.y);
                for x in self.x..(self.x + count).min(self.cells[self.y].len()) {
                    self.cells[self.y][x] = AnsiCell::blank();
                }
            }
            'P' => {
                let count = n(0, 1);
                self.ensure(self.x + count, self.y);
                if self.x < self.cells[self.y].len() {
                    let row = &mut self.cells[self.y];
                    row.drain(self.x..(self.x + count).min(row.len()));
                }
            }
            '@' => {
                let count = n(0, 1);
                self.ensure(self.x, self.y);
                for _ in 0..count {
                    if self.cells[self.y].len() < MAX_COLS {
                        self.cells[self.y].insert(self.x, AnsiCell::blank());
                    }
                }
            }
            'm' => self.sgr(clean),
            's' => {
                self.saved = Cursor {
                    x: self.x,
                    y: self.y,
                }
            }
            'u' => {
                self.x = self.saved.x.min(MAX_COLS - 1);
                self.y = self.saved.y.min(MAX_ROWS - 1);
            }
            'h' | 'l' => {
                // Modes such as cursor visibility / alternate buffer. We render
                // a static frame, so they intentionally have no effect.
                let _ = private;
            }
            'r' | 'n' | 'q' | 't' => {}
            _ => {}
        }
    }

    fn sgr(&mut self, raw: &str) {
        let mut params: Vec<usize> = if raw.is_empty() {
            vec![0]
        } else {
            raw.split(';')
                .map(|p| p.split(':').next().unwrap_or(""))
                .map(|p| p.parse::<usize>().unwrap_or(0))
                .collect()
        };
        if params.is_empty() {
            params.push(0);
        }
        let mut i = 0;
        while i < params.len() {
            let p = params[i];
            match p {
                0 => self.style = TextStyle::default(),
                1 => self.style.attrs.bold = true,
                2 => self.style.attrs.dim = true,
                3 => self.style.attrs.italic = true,
                4 => self.style.attrs.underline = true,
                7 => self.style.attrs.reverse = true,
                9 => self.style.attrs.strikethrough = true,
                21 | 22 => {
                    self.style.attrs.bold = false;
                    self.style.attrs.dim = false;
                }
                23 => self.style.attrs.italic = false,
                24 => self.style.attrs.underline = false,
                25 => {}
                27 => self.style.attrs.reverse = false,
                29 => self.style.attrs.strikethrough = false,
                30..=37 => self.style.fg = Some(Color::Indexed((p - 30) as u8)),
                38 => {
                    if let Some((color, consumed)) = extended_color(&params[i + 1..]) {
                        self.style.fg = Some(color);
                        i += consumed;
                    }
                }
                39 => self.style.fg = None,
                40..=47 => self.style.bg = Some(Color::Indexed((p - 40) as u8)),
                48 => {
                    if let Some((color, consumed)) = extended_color(&params[i + 1..]) {
                        self.style.bg = Some(color);
                        i += consumed;
                    }
                }
                49 => self.style.bg = None,
                90..=97 => self.style.fg = Some(Color::Indexed((p - 90 + 8) as u8)),
                100..=107 => self.style.bg = Some(Color::Indexed((p - 100 + 8) as u8)),
                _ => {}
            }
            i += 1;
        }
    }

    fn finish(self) -> AnsiScreen {
        // Establish a bounding box from cells that carry visible content or
        // styling. Background-coloured spaces count as content.
        let mut min_x = usize::MAX;
        let mut min_y = usize::MAX;
        let mut max_x = 0;
        let mut max_y = 0;
        for (y, row) in self.cells.iter().enumerate() {
            for (x, cell) in row.iter().enumerate() {
                if !cell.is_default() {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    if !cell.cont {
                        max_x = max_x.max(x + UnicodeWidthStr::width(cell.symbol.as_str()).max(1));
                    }
                    max_y = max_y.max(y + 1);
                }
            }
        }
        if min_x == usize::MAX || max_x == 0 || max_y == 0 {
            return AnsiScreen::default();
        }
        // Include a wide glyph's continuation cell in the width.

        let width = max_x.saturating_sub(min_x).min(MAX_COLS);
        let height = max_y.saturating_sub(min_y).min(MAX_ROWS);
        if width == 0 || height == 0 {
            return AnsiScreen::default();
        }
        let mut rows = Vec::with_capacity(height);
        for y in min_y..(min_y + height) {
            let src = &self.cells[y];
            let mut row = Vec::with_capacity(width);
            for x in min_x..(min_x + width) {
                row.push(src.get(x).cloned().unwrap_or_else(AnsiCell::blank));
            }
            // Drop a dangling continuation at the left edge.
            if row.first().map(|c| c.cont).unwrap_or(false) {
                row[0] = AnsiCell::blank();
            }
            rows.push(row);
        }
        AnsiScreen {
            width,
            height,
            rows,
        }
    }
}

fn extended_color(params: &[usize]) -> Option<(Color, usize)> {
    match params.first().copied()? {
        5 => {
            let idx = *params.get(1)?;
            if idx <= 255 {
                Some((Color::Indexed(idx as u8), 2))
            } else {
                None
            }
        }
        2 => {
            let r = *params.get(1)?;
            let g = *params.get(2)?;
            let b = *params.get(3)?;
            Some((
                Color::Rgb(r.min(255) as u8, g.min(255) as u8, b.min(255) as u8),
                4,
            ))
        }
        _ => None,
    }
}

/// Approximate the visible text of a screen, primarily useful in tests.
pub fn plain_text(screen: &AnsiScreen) -> String {
    screen
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .filter(|c| !c.cont)
                .map(|c| c.symbol.as_str())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<String>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;

    #[test]
    fn parses_colors_and_cursor() {
        let screen = parse(b"\x1b[31mred\x1b[0m plain\n\x1b[1;32mbold green\x1b[0m");
        assert_eq!(screen.width, 10);
        assert_eq!(screen.height, 2);
        assert_eq!(plain_text(&screen), "red plain\nbold green");
        assert_eq!(screen.rows[0][0].style.fg, Some(Color::Indexed(1)));
        assert!(screen.rows[1][0].style.attrs.bold);
    }

    #[test]
    fn parses_truecolor_and_256() {
        let screen = parse(b"\x1b[38;2;1;2;3mX\x1b[48;5;196mY");
        assert_eq!(screen.rows[0][0].style.fg, Some(Color::Rgb(1, 2, 3)));
        assert_eq!(screen.rows[0][1].style.bg, Some(Color::Indexed(196)));
    }

    #[test]
    fn handles_carriage_returns_and_wide_chars() {
        let screen = parse("你好\r\n世界".as_bytes());
        assert_eq!(plain_text(&screen), "你好\n世界");
        assert_eq!(screen.width, 4);
        let screen = parse(b"abc\rXY");
        assert_eq!(plain_text(&screen), "XYc");
    }

    #[test]
    fn trims_blank_rows_and_columns() {
        let screen = parse(b"\n\n   hello   \n\n");
        assert_eq!(screen.height, 1);
        assert_eq!(plain_text(&screen), "hello");
    }

    #[test]
    fn ignores_private_modes() {
        let screen = parse(b"\x1b[?25l\x1b[?1049hhello\x1b[?25h");
        assert_eq!(plain_text(&screen), "hello");
    }

    #[test]
    fn preserves_background_spaces() {
        let screen = parse(b"\x1b[41m   \x1b[0m");
        assert_eq!(screen.width, 3);
        assert_eq!(screen.rows[0][1].style.bg, Some(Color::Indexed(1)));
    }
}
