//! A tiny double-buffered cell canvas and terminal renderer.
//!
//! The dialog is composed on an in-memory grid and only changed cells are sent
//! to the terminal. That keeps redraws flicker-free even while the mouse moves.

use std::io::{self, Write};

use crossterm::{cursor::MoveTo, queue, style::Print};
use unicode_width::UnicodeWidthStr;

use crate::color::{Attrs, Color};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl Rect {
    pub const fn new(x: u16, y: u16, w: u16, h: u16) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> u16 {
        self.x.saturating_add(self.w)
    }

    pub fn bottom(&self) -> u16 {
        self.y.saturating_add(self.h)
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    pub fn contains(&self, x: u16, y: u16) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub fn intersect(&self, other: Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let r = self.right().min(other.right());
        let b = self.bottom().min(other.bottom());
        Rect::new(x, y, r.saturating_sub(x), b.saturating_sub(y))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub attrs: Attrs,
}

impl Style {
    pub const fn new(fg: Color, bg: Color) -> Self {
        Self {
            fg,
            bg,
            attrs: Attrs {
                bold: false,
                dim: false,
                italic: false,
                underline: false,
                reverse: false,
                strikethrough: false,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub symbol: String,
    pub style: Style,
    /// Continuation cell for a double-width symbol. It must not be printed.
    pub cont: bool,
}

impl Cell {
    pub fn blank(style: Style) -> Self {
        Self {
            symbol: " ".to_string(),
            style,
            cont: false,
        }
    }
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            symbol: " ".to_string(),
            style: Style::default(),
            cont: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Canvas {
    pub width: u16,
    pub height: u16,
    cells: Vec<Cell>,
}

impl Canvas {
    pub fn new(width: u16, height: u16, base: Style) -> Self {
        let mut canvas = Self {
            width,
            height,
            cells: vec![Cell::blank(base); width as usize * height as usize],
        };
        canvas.fill(base);
        canvas
    }

    pub fn fill(&mut self, style: Style) {
        for cell in &mut self.cells {
            *cell = Cell::blank(style);
        }
    }

    pub fn fill_rect(&mut self, rect: Rect, style: Style) {
        let rect = rect.intersect(Rect::new(0, 0, self.width, self.height));
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                self.set_cell(x, y, Cell::blank(style));
            }
        }
    }

    pub fn cell(&self, x: u16, y: u16) -> Option<&Cell> {
        if x >= self.width || y >= self.height {
            None
        } else {
            self.cells
                .get(y as usize * self.width as usize + x as usize)
        }
    }

    fn set_cell(&mut self, x: u16, y: u16, cell: Cell) {
        if x < self.width && y < self.height {
            let idx = y as usize * self.width as usize + x as usize;
            self.cells[idx] = cell;
        }
    }

    /// Clear a cell, also removing the other half of a wide character when needed.
    pub fn clear_at(&mut self, x: u16, y: u16, style: Style) {
        if x >= self.width || y >= self.height {
            return;
        }
        let existing = self.cell(x, y).cloned().unwrap_or_default();
        if existing.cont && x > 0 {
            // The previous cell is the owner of this wide glyph.
            if let Some(prev) = self.cell(x - 1, y) {
                if UnicodeWidthStr::width(prev.symbol.as_str()) == 2 {
                    self.set_cell(x - 1, y, Cell::blank(style));
                }
            }
        }
        if UnicodeWidthStr::width(existing.symbol.as_str()) == 2 && x + 1 < self.width {
            self.set_cell(x + 1, y, Cell::blank(style));
        }
        self.set_cell(x, y, Cell::blank(style));
    }

    /// Draw a single grapheme. Returns the number of columns consumed.
    pub fn put(&mut self, x: u16, y: u16, symbol: &str, style: Style) -> u16 {
        if y >= self.height || x >= self.width || symbol.is_empty() {
            return 0;
        }
        let width = UnicodeWidthStr::width(symbol) as u16;
        if width == 0 {
            // Combining mark: attach it to the previous cell when possible.
            if x > 0 {
                if let Some(prev) = self.cell(x - 1, y).cloned() {
                    let mut prev = prev;
                    prev.symbol.push_str(symbol);
                    self.set_cell(x - 1, y, prev);
                }
            }
            return 0;
        }
        if width >= 2 && x + 1 >= self.width {
            // Not enough room for a double-width glyph: leave it out rather
            // than corrupting the frame.
            return 0;
        }
        self.clear_at(x, y, style);
        if width >= 2 {
            self.clear_at(x + 1, y, style);
            self.set_cell(
                x + 1,
                y,
                Cell {
                    symbol: String::new(),
                    style,
                    cont: true,
                },
            );
        }
        self.set_cell(
            x,
            y,
            Cell {
                symbol: symbol.to_string(),
                style,
                cont: false,
            },
        );
        width
    }

    pub fn print(&mut self, x: u16, y: u16, text: &str, style: Style) -> u16 {
        let mut cx = x;
        for ch in text.chars() {
            let buf = ch.to_string();
            let w = self.put(cx, y, &buf, style);
            cx = cx.saturating_add(w);
            if cx >= self.width {
                break;
            }
        }
        cx.saturating_sub(x)
    }

    pub fn print_clipped(&mut self, x: u16, y: u16, text: &str, style: Style, clip: Rect) -> u16 {
        let mut cx = x;
        for ch in text.chars() {
            let buf = ch.to_string();
            let w = UnicodeWidthStr::width(buf.as_str()) as u16;
            if w == 0 {
                continue;
            }
            if cx < clip.x || cx + w > clip.right() || y < clip.y || y >= clip.bottom() {
                cx = cx.saturating_add(w);
                continue;
            }
            let w = self.put(cx, y, &buf, style);
            cx = cx.saturating_add(w);
            if cx >= clip.right() {
                break;
            }
        }
        cx.saturating_sub(x)
    }

    /// A subtle rounded border. Corners use `╭╮╰╯`.
    pub fn rounded_box(&mut self, rect: Rect, border: Style) {
        if rect.w < 2 || rect.h < 2 {
            return;
        }
        let x = rect.x;
        let y = rect.y;
        let r = rect.right().saturating_sub(1);
        let b = rect.bottom().saturating_sub(1);
        self.put(x, y, "╭", border);
        self.put(r, y, "╮", border);
        self.put(x, b, "╰", border);
        self.put(r, b, "╯", border);
        for xx in (x + 1)..r {
            self.put(xx, y, "─", border);
            self.put(xx, b, "─", border);
        }
        for yy in (y + 1)..b {
            self.put(x, yy, "│", border);
            self.put(r, yy, "│", border);
        }
    }
}

/// Render only the cells that changed since the previous frame.
pub struct Renderer<W: Write> {
    out: W,
    prev: Option<Canvas>,
}

impl<W: Write> Renderer<W> {
    pub fn new(out: W) -> Self {
        Self { out, prev: None }
    }

    pub fn render(&mut self, canvas: &Canvas) -> io::Result<()> {
        let full = match &self.prev {
            Some(prev) => prev.width != canvas.width || prev.height != canvas.height,
            None => true,
        };
        if full {
            queue!(
                self.out,
                crossterm::terminal::Clear(crossterm::terminal::ClearType::All)
            )?;
        }
        if !full {
            let prev = self.prev.take().unwrap();
            let mut last_style: Option<Style> = None;
            for y in 0..canvas.height {
                let mut x = 0;
                while x < canvas.width {
                    let cur = canvas.cell(x, y).unwrap();
                    let old = prev.cell(x, y).unwrap();
                    if cur != old {
                        queue!(self.out, MoveTo(x, y))?;
                        while x < canvas.width {
                            let cur = canvas.cell(x, y).unwrap();
                            let old = prev.cell(x, y).unwrap();
                            if cur == old {
                                break;
                            }
                            if !cur.cont {
                                if last_style != Some(cur.style) {
                                    self.set_style(&cur.style)?;
                                    last_style = Some(cur.style);
                                }
                                queue!(self.out, crossterm::style::Print(&cur.symbol))?;
                            }
                            x += 1;
                        }
                    } else {
                        x += 1;
                    }
                }
            }
        } else {
            let mut last_style: Option<Style> = None;
            for y in 0..canvas.height {
                queue!(self.out, MoveTo(0, y))?;
                let mut x = 0;
                while x < canvas.width {
                    let cur = canvas.cell(x, y).unwrap();
                    if cur.cont {
                        x += 1;
                        continue;
                    }
                    if last_style != Some(cur.style) {
                        self.set_style(&cur.style)?;
                        last_style = Some(cur.style);
                    }
                    queue!(self.out, crossterm::style::Print(&cur.symbol))?;
                    x += 1;
                }
            }
        }
        self.out.flush()?;
        self.prev = Some(canvas.clone());
        Ok(())
    }

    /// Emit a complete SGR sequence ourselves. This intentionally bypasses
    /// crossterm's NO_COLOR handling: a dialog without its palette would be
    /// unreadable, and preserving piped ANSI colours is a core feature.
    fn set_style(&mut self, style: &Style) -> io::Result<()> {
        let mut params: Vec<String> = Vec::with_capacity(8);
        match style.fg {
            Color::Default => params.push("39".to_string()),
            Color::Indexed(i) => params.push(format!("38;5;{i}")),
            Color::Rgb(r, g, b) => params.push(format!("38;2;{r};{g};{b}")),
        }
        match style.bg {
            Color::Default => params.push("49".to_string()),
            Color::Indexed(i) => params.push(format!("48;5;{i}")),
            Color::Rgb(r, g, b) => params.push(format!("48;2;{r};{g};{b}")),
        }
        let a = &style.attrs;
        if a.bold {
            params.push("1".to_string());
        }
        if a.dim {
            params.push("2".to_string());
        }
        if a.italic {
            params.push("3".to_string());
        }
        if a.underline {
            params.push("4".to_string());
        }
        if a.reverse {
            params.push("7".to_string());
        }
        if a.strikethrough {
            params.push("9".to_string());
        }
        queue!(self.out, Print(format!("\x1b[0;{}m", params.join(";"))))?;
        Ok(())
    }
}

/// Truncate to a display width, appending an ellipsis when shortened.
pub fn ellipsize(text: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(text) <= max {
        return text.to_string();
    }
    if max == 1 {
        return "…".to_string();
    }
    let mut out = String::new();
    let mut w = 0;
    for ch in text.chars() {
        let cw = UnicodeWidthStr::width(ch.to_string().as_str());
        if w + cw > max - 1 {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_chars_are_placed_and_cleared() {
        let mut c = Canvas::new(10, 3, Style::default());
        c.put(1, 1, "你", Style::default());
        assert!(c.cell(2, 1).unwrap().cont);
        c.put(1, 1, "x", Style::default());
        assert_eq!(c.cell(1, 1).unwrap().symbol, "x");
        assert_eq!(c.cell(2, 1).unwrap().symbol, " ");
    }

    #[test]
    fn ellipsize_works() {
        assert_eq!(ellipsize("hello", 10), "hello");
        assert_eq!(ellipsize("hello", 4), "hel…");
        assert_eq!(ellipsize("你好世界", 5), "你好…");
    }
}
