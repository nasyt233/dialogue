//! The dialog UI: layout, drawing, input handling and all box types.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use unicode_width::UnicodeWidthStr;

use crate::ansi::{self, AnsiScreen};
use crate::canvas::{ellipsize, Canvas, Rect, Renderer, Style};
use crate::cli::{Config, Kind, MenuItem};
use crate::color::{Attrs, TextStyle, Theme};
use crate::date::{self, Date};
use crate::markup::{self, StyledLine};
use crate::stream::StreamMsg;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Value(String),
    No,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Button(usize),
    Content,
    List,
    MenuRow(usize),
    FileRow(usize),
    SearchField,
    InputField,
    Day(Date),
    MonthPrev,
    MonthNext,
    TimeField(usize),
    TimeUp(usize),
    TimeDown(usize),
}

struct ButtonView {
    label: String,
    primary: bool,
    rect: Rect,
    index: usize,
}

struct Layout {
    panel: Rect,
    content: Rect,
    buttons: Vec<ButtonView>,
}

struct InputState {
    chars: Vec<char>,
    cursor: usize,
    scroll: usize,
}

struct MenuState {
    items: Vec<MenuItem>,
    selected: usize,
    scroll: usize,
}

#[derive(Clone, Debug)]
struct FileEntry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    is_parent: bool,
    size: u64,
}

struct FileState {
    cwd: PathBuf,
    entries: Vec<FileEntry>,
    visible: Vec<usize>,
    selected: usize,
    scroll: usize,
    search: String,
    folder_mode: bool,
    show_hidden: bool,
    error: Option<String>,
}

struct DateState {
    selected: Date,
    view_year: i32,
    view_month: u32,
}

struct TimeState {
    hour: u32,
    minute: u32,
    second: u32,
    field: usize,
}

struct ProgressState {
    rx: Receiver<StreamMsg>,
    raw: Vec<u8>,
    pending: Vec<u8>,
    screen: AnsiScreen,
    finished: bool,
    percent: Option<u8>,
    status: String,
    exit_code: Option<i32>,
    spinner: u8,
    scroll: usize,
    auto_scroll: bool,
    started: Instant,
    last_parse: Instant,
    bytes: usize,
}

impl ProgressState {
    fn new(rx: Receiver<StreamMsg>) -> Self {
        Self {
            rx,
            raw: Vec::new(),
            pending: Vec::new(),
            screen: AnsiScreen::default(),
            finished: false,
            percent: None,
            status: String::new(),
            exit_code: None,
            spinner: 0,
            scroll: 0,
            auto_scroll: true,
            started: Instant::now(),
            last_parse: Instant::now(),
            bytes: 0,
        }
    }
}

enum Body {
    Message,
    YesNo,
    Input(InputState),
    Menu(MenuState),
    File(FileState),
    Date(DateState),
    Time(TimeState),
    Progress(ProgressState),
}

pub struct Dialog {
    cfg: Config,
    theme: Theme,
    title: StyledLine,
    backtitle: Option<StyledLine>,
    message: Vec<StyledLine>,
    preview: Option<AnsiScreen>,
    screen: Rect,
    mouse: Option<(u16, u16)>,
    hits: Vec<(Rect, Hit)>,
    focus: usize,
    buttons: Vec<(String, bool)>,
    body: Body,
    outcome: Option<Outcome>,
    wrapped: Vec<StyledLine>,
    scroll_y: usize,
    scroll_x: usize,
    max_scroll: usize,
    viewport: Rect,
}

impl Dialog {
    pub fn new(
        cfg: Config,
        preview: Option<AnsiScreen>,
        stream: Option<Receiver<StreamMsg>>,
        width: u16,
        height: u16,
    ) -> Self {
        let theme = Theme::new(cfg.bg);
        let title_text = cfg.title.clone().unwrap_or_else(|| {
            if cfg.kind == Kind::Progress {
                crate::cli::progress_copy(cfg.box_keyword.as_deref())
                    .0
                    .to_string()
            } else {
                cfg.kind.default_title().to_string()
            }
        });
        let mut title_lines = markup::parse_markup(&title_text, TextStyle::default());
        let title = if title_lines.is_empty() {
            StyledLine::default()
        } else {
            title_lines.remove(0)
        };
        let backtitle = cfg.backtitle.as_ref().and_then(|text| {
            markup::parse_markup(text, TextStyle::default())
                .into_iter()
                .next()
        });
        let message = markup::parse_markup(&cfg.message, TextStyle::default());
        let buttons = button_labels(&cfg);
        let focus = match cfg.kind {
            Kind::MsgBox | Kind::Progress | Kind::Run => 1,
            Kind::YesNo => {
                if cfg.default_no {
                    buttons.len().min(2)
                } else {
                    1
                }
            }
            _ => 0,
        };
        let body = match cfg.kind {
            Kind::MsgBox => Body::Message,
            Kind::YesNo => Body::YesNo,
            Kind::Input => Body::Input(InputState {
                chars: cfg.initial.chars().collect(),
                cursor: cfg.initial.chars().count(),
                scroll: 0,
            }),
            Kind::Menu => {
                let mut selected = 0;
                if let Some(tag) = &cfg.default_item {
                    if let Some(i) = cfg.items.iter().position(|it| it.tag == *tag) {
                        selected = i;
                    }
                }
                Body::Menu(MenuState {
                    items: cfg.items.clone(),
                    selected,
                    scroll: 0,
                })
            }
            Kind::File | Kind::Folder => {
                Body::File(FileState::new(&cfg.start_path, cfg.kind == Kind::Folder))
            }
            Kind::Date => {
                let today = Date::today();
                Body::Date(DateState {
                    selected: today,
                    view_year: today.year,
                    view_month: today.month,
                })
            }
            Kind::Time => {
                let (_, _, _, h, m, s) = date::local_now_full();
                Body::Time(TimeState {
                    hour: h,
                    minute: m,
                    second: s,
                    field: 0,
                })
            }
            Kind::Progress | Kind::Run => {
                Body::Progress(ProgressState::new(stream.unwrap_or_else(|| {
                    let (_tx, rx) = std::sync::mpsc::channel();
                    rx
                })))
            }
        };
        Self {
            cfg,
            theme,
            title,
            backtitle,
            message,
            preview,
            screen: Rect::new(0, 0, width, height),
            mouse: None,
            hits: Vec::new(),
            focus,
            buttons,
            body,
            outcome: None,
            wrapped: Vec::new(),
            scroll_y: 0,
            scroll_x: 0,
            max_scroll: 0,
            viewport: Rect::default(),
        }
    }

    /// Run the interactive loop. The caller is responsible for the terminal
    /// session (raw mode, alternate screen, mouse capture).
    pub fn run<W: Write>(&mut self, renderer: &mut Renderer<W>) -> io::Result<Outcome> {
        loop {
            self.pump_stream();
            self.draw(renderer)?;
            if let Some(outcome) = self.outcome.take() {
                return Ok(outcome);
            }
            if self.stream_active() {
                if event::poll(Duration::from_millis(100))? {
                    let ev = event::read()?;
                    self.handle_event(ev);
                } else if let Body::Progress(state) = &mut self.body {
                    if !state.finished && state.percent.is_none() {
                        state.spinner = state.spinner.wrapping_add(1);
                    }
                }
            } else {
                let ev = event::read()?;
                self.handle_event(ev);
            }
        }
    }

    fn draw<W: Write>(&mut self, renderer: &mut Renderer<W>) -> io::Result<()> {
        let canvas = self.build_frame();
        renderer.render(&canvas)
    }

    // ------------------------------------------------------------------
    // Layout
    // ------------------------------------------------------------------

    fn compute_layout(&self) -> Layout {
        let sw = self.screen.w.max(1) as usize;
        let sh = self.screen.h.max(1) as usize;
        let title_w = self.title.width() + 6;
        let msg_w = self.message.iter().map(|l| l.width()).max().unwrap_or(0);
        let preview_w = self.preview.as_ref().map(|p| p.width).unwrap_or(0);
        let progress_w = match &self.body {
            Body::Progress(p) => p.screen.width,
            _ => 0,
        };
        let body_min = match self.cfg.kind {
            Kind::MsgBox => 34,
            Kind::YesNo => 34,
            Kind::Input => 38,
            Kind::Menu => self.menu_width(),
            Kind::File => 50,
            Kind::Folder => 42,
            Kind::Date => 34,
            Kind::Time => 28,
            Kind::Progress | Kind::Run => 60,
        };
        let desired_content = [title_w, msg_w, preview_w, body_min, progress_w]
            .into_iter()
            .max()
            .unwrap_or(36);
        let min_panel = 24usize.min(sw);
        let max_panel_w = sw.saturating_sub(2).max(16).min(sw);
        let panel_w = if self.cfg.size.width > 0 {
            (self.cfg.size.width as usize).clamp(16, sw)
        } else {
            (desired_content + 4).clamp(min_panel.min(max_panel_w), max_panel_w)
        };
        let content_w = panel_w.saturating_sub(4).max(1);
        let wrapped = markup::wrap_lines(&self.message, content_w);
        let message_h = wrapped.len().max(1);

        let list_rows = self.desired_list_rows();
        let content_h = match self.cfg.kind {
            Kind::MsgBox | Kind::YesNo => {
                let mut h = if self.cfg.message_given || self.preview.is_none() {
                    message_h
                } else {
                    0
                };
                if let Some(p) = &self.preview {
                    h += if h > 0 { 1 } else { 0 };
                    h += p.height;
                }
                h.max(1)
            }
            Kind::Input => message_h + 2,
            Kind::Menu => message_h + 1 + list_rows.max(1),
            Kind::File | Kind::Folder => message_h + 1 + 2 + list_rows.max(1),
            Kind::Date => message_h + 1 + 10,
            Kind::Time => message_h + 1 + 6,
            Kind::Progress | Kind::Run => message_h + 4 + list_rows.max(1),
        };
        let auto_h = content_h + 6;
        let max_h = if sh > 12 { sh - 2 } else { sh }.max(1);
        let panel_h = if self.cfg.size.height > 0 {
            (self.cfg.size.height as usize).clamp(8.min(max_h), max_h)
        } else {
            auto_h.clamp(8.min(max_h), max_h)
        };
        let px = ((sw.saturating_sub(panel_w)) / 2) as u16;
        let py = ((sh.saturating_sub(panel_h)) / 2) as u16;
        let panel = Rect::new(px, py, panel_w as u16, panel_h as u16);
        let content = Rect::new(
            panel.x + 2,
            panel.y + 2,
            panel.w.saturating_sub(4),
            panel.h.saturating_sub(6),
        );
        let button_row = Rect::new(
            panel.x + 1,
            panel.y + panel.h.saturating_sub(3),
            panel.w.saturating_sub(2),
            1,
        );
        let buttons = self.layout_buttons(button_row);
        Layout {
            panel,
            content,
            buttons,
        }
    }

    fn desired_list_rows(&self) -> usize {
        let requested = self
            .cfg
            .size
            .list_height
            .filter(|n| *n > 0)
            .map(|n| n as usize);
        match &self.body {
            Body::Menu(m) => requested.unwrap_or_else(|| m.items.len().clamp(1, 10)),
            Body::File(_) => requested.unwrap_or(8).clamp(3, 12),
            Body::Progress(_) => requested.unwrap_or(8).clamp(3, 16),
            _ => 1,
        }
    }

    fn menu_width(&self) -> usize {
        let mut max = 0;
        if let Body::Menu(m) = &self.body {
            for item in &m.items {
                max = max.max(
                    UnicodeWidthStr::width(item.tag.as_str())
                        + UnicodeWidthStr::width(item.label.as_str())
                        + 8,
                );
            }
        }
        max.max(36)
    }

    fn layout_buttons(&self, row: Rect) -> Vec<ButtonView> {
        let gap = 2usize;
        let n = self.buttons.len();
        if n == 0 {
            return Vec::new();
        }
        let max_total = row.w.max(1) as usize;
        let mut labels: Vec<String> = self.buttons.iter().map(|(l, _)| l.clone()).collect();
        let mut widths: Vec<usize> = labels
            .iter()
            .map(|l| UnicodeWidthStr::width(l.as_str()) + 4)
            .collect();
        let mut total = widths.iter().sum::<usize>() + gap * (n - 1);
        if total > max_total {
            let available = max_total.saturating_sub(gap * (n - 1));
            let per = (available / n).max(3);
            for (label, width) in labels.iter_mut().zip(widths.iter_mut()) {
                *width = per;
                let truncated = ellipsize(label.as_str(), per.saturating_sub(2)).to_string();
                *label = truncated;
            }
            total = widths.iter().sum::<usize>() + gap * (n - 1);
        }
        let start = row.x + ((row.w as usize).saturating_sub(total) / 2) as u16;
        let mut out = Vec::with_capacity(n);
        let mut x = start;
        for i in 0..n {
            let width = widths[i] as u16;
            out.push(ButtonView {
                label: labels[i].clone(),
                primary: self.buttons[i].1,
                rect: Rect::new(x, row.y, width, 1),
                index: i,
            });
            x = x.saturating_add(width + gap as u16);
        }
        out
    }

    // ------------------------------------------------------------------
    // Drawing
    // ------------------------------------------------------------------

    fn build_frame(&mut self) -> Canvas {
        let layout = self.compute_layout();
        let mut canvas = Canvas::new(
            self.screen.w,
            self.screen.h,
            Style::new(self.theme.text, self.theme.screen_bg),
        );
        // Backdrop: a very subtle vertical gradient unless --clear was used.
        if !self.cfg.clear && self.screen.h > 1 {
            for y in 0..self.screen.h {
                let t = 1.0 - (y as f32 / self.screen.h as f32);
                let bg = self.theme.screen_bg.mix(self.theme.screen_bg2, t * 0.8);
                canvas.fill_rect(
                    Rect::new(0, y, self.screen.w, 1),
                    Style::new(self.theme.text, bg),
                );
            }
        }
        self.draw_backtitle(&mut canvas);
        // Soft shadow then panel.
        let shadow = Rect::new(
            layout.panel.x.saturating_add(2),
            layout.panel.y.saturating_add(1),
            layout.panel.w,
            layout.panel.h,
        );
        canvas.fill_rect(shadow, Style::new(self.theme.shadow, self.theme.shadow));
        canvas.fill_rect(
            layout.panel,
            Style::new(self.theme.text, self.theme.panel_bg),
        );
        canvas.rounded_box(
            layout.panel,
            Style::new(self.theme.border, self.theme.panel_bg),
        );
        self.draw_title(&mut canvas, layout.panel);
        self.hits.clear();
        self.viewport = layout.content;

        let mut body = std::mem::replace(&mut self.body, Body::Message);
        match &mut body {
            Body::Message | Body::YesNo => self.draw_message_view(&mut canvas, layout.content),
            Body::Input(state) => self.draw_input(&mut canvas, layout.content, state),
            Body::Menu(state) => self.draw_menu(&mut canvas, layout.content, state),
            Body::File(state) => self.draw_file(&mut canvas, layout.content, state),
            Body::Date(state) => self.draw_date(&mut canvas, layout.content, state),
            Body::Time(state) => self.draw_time(&mut canvas, layout.content, state),
            Body::Progress(state) => self.draw_progress(&mut canvas, layout.content, state),
        }
        self.body = body;

        self.draw_buttons(&mut canvas, &layout.buttons);
        self.draw_hints(&mut canvas, layout.panel);
        canvas
    }

    fn draw_backtitle(&self, canvas: &mut Canvas) {
        let Some(backtitle) = &self.backtitle else {
            return;
        };
        if self.screen.w < 8 || self.screen.h < 4 {
            return;
        }
        // Keep it on the first free row above the dialog.
        let y = 0u16;
        let clip = Rect::new(2, y, self.screen.w.saturating_sub(4), 1);
        let mut x = clip.x;
        canvas.put(
            x,
            y,
            "◆",
            Style::new(self.theme.accent2, self.theme.screen_bg),
        );
        x += 2;
        for span in &backtitle.spans {
            let style = Style {
                fg: span.style.fg.unwrap_or(self.theme.muted),
                bg: span.style.bg.unwrap_or(self.theme.screen_bg),
                attrs: span.style.attrs,
            };
            for ch in span.text.chars() {
                let buf = ch.to_string();
                let w = UnicodeWidthStr::width(buf.as_str()) as u16;
                if w == 0 {
                    continue;
                }
                if x + w > clip.right() {
                    return;
                }
                canvas.put(x, y, &buf, style);
                x += w;
            }
        }
    }

    fn draw_title(&self, canvas: &mut Canvas, panel: Rect) {
        let clip = Rect::new(
            panel.x.saturating_add(2),
            panel.y,
            panel.w.saturating_sub(4),
            1,
        );
        if clip.is_empty() {
            return;
        }
        let icon = match self.cfg.kind {
            Kind::MsgBox => "◇",
            Kind::YesNo => "?",
            Kind::Input => "✎",
            Kind::Menu => "☰",
            Kind::File => "▤",
            Kind::Folder => "▸",
            Kind::Date | Kind::Time => "◷",
            Kind::Progress => "◉",
            Kind::Run => "⚙",
        };
        canvas.put(
            clip.x,
            clip.y,
            icon,
            Style::new(self.theme.accent, self.theme.panel_bg),
        );
        let mut x = clip.x + 4;
        for span in &self.title.spans {
            let style = Style {
                fg: span.style.fg.unwrap_or(self.theme.text),
                bg: span.style.bg.unwrap_or(self.theme.panel_bg),
                attrs: span.style.attrs,
            };
            for ch in span.text.chars() {
                let buf = ch.to_string();
                let w = UnicodeWidthStr::width(buf.as_str()) as u16;
                if w == 0 {
                    continue;
                }
                if x + w > clip.right() {
                    return;
                }
                canvas.put(x, clip.y, &buf, style);
                x += w;
            }
        }
    }

    fn draw_hints(&self, canvas: &mut Canvas, panel: Rect) {
        let hint = self.hint_text();
        if panel.w < 20 {
            return;
        }
        let max = panel.w.saturating_sub(4) as usize;
        let text = ellipsize(&hint, max);
        let clip = Rect::new(
            panel.x.saturating_add(2),
            panel.y + panel.h.saturating_sub(1),
            panel.w.saturating_sub(4),
            1,
        );
        canvas.print_clipped(
            clip.x,
            clip.y,
            &text,
            Style {
                fg: self.theme.dim,
                bg: self.theme.panel_bg,
                attrs: Attrs::default(),
            },
            clip,
        );
    }

    fn hint_text(&self) -> String {
        match self.cfg.kind {
            Kind::MsgBox => "↑↓ 滚动 · Enter 确定 · Esc 关闭".to_string(),
            Kind::YesNo => "←→/Tab 切换 · y/n 快捷 · Enter 确认 · Esc 取消".to_string(),
            Kind::Input => "Enter 确定 · Tab 切换按钮 · Esc 取消".to_string(),
            Kind::Menu => format!(
                "↑↓ 选择 · Tab 按钮 · Enter 确认 · 滚轮滑动 · Esc 取消 · 共 {} 项",
                self.cfg.items.len()
            ),
            Kind::File => "输入搜索 · ↑↓ 选择 · Enter 打开/选择 · Tab 按钮 · Esc 取消".to_string(),
            Kind::Folder => "输入搜索 · Enter 进入 · Tab 按钮选择当前目录 · Esc 取消".to_string(),
            Kind::Date => {
                "←→↑↓ 日期 · PgUp/PgDn 月份 · Tab 按钮 · Enter 确认 · Esc 取消".to_string()
            }
            Kind::Time => {
                "←→ 切换 · ↑↓ 调整 · 滚轮 调整 · Tab 按钮 · Enter 确认 · Esc 取消".to_string()
            }
            Kind::Progress => {
                let secs = match &self.body {
                    Body::Progress(state) => state.started.elapsed().as_secs(),
                    _ => 0,
                };
                format!(
                    "↑↓ 滚动 · Enter 关闭 · Esc 关闭 · 已用 {}",
                    format_elapsed(secs)
                )
            }
            Kind::Run => {
                let (secs, code) = match &self.body {
                    Body::Progress(state) => (state.started.elapsed().as_secs(), state.exit_code),
                    _ => (0, None),
                };
                let status = match code {
                    Some(c) => format!("退出码 {c}"),
                    None => "运行中".to_string(),
                };
                format!(
                    "↑↓ 滚动 · Enter 关闭 · {status} · 已用 {}",
                    format_elapsed(secs)
                )
            }
        }
    }

    fn draw_buttons(&mut self, canvas: &mut Canvas, buttons: &[ButtonView]) {
        for b in buttons {
            let hovered = self
                .mouse
                .map(|(x, y)| b.rect.contains(x, y))
                .unwrap_or(false);
            let focused = self.focus == b.index + 1;
            // The focused button uses the contrast colour (amber), so the
            // current choice is obvious even when the primary button is teal.
            let bg = if focused {
                if hovered {
                    self.theme.accent2.lighten(0.1)
                } else {
                    self.theme.accent2
                }
            } else if b.primary {
                if hovered {
                    self.theme.primary_bg.lighten(0.08)
                } else {
                    self.theme.primary_bg
                }
            } else if hovered {
                self.theme.panel_bg_hover
            } else {
                self.theme.button_bg
            };
            let fg = if focused || b.primary {
                self.theme.primary_fg
            } else {
                self.theme.button_fg
            };
            canvas.fill_rect(b.rect, Style::new(fg, bg));
            let label_w = UnicodeWidthStr::width(b.label.as_str()) as u16;
            let tx = b.rect.x + b.rect.w.saturating_sub(label_w) / 2;
            canvas.print_clipped(
                tx,
                b.rect.y,
                &b.label,
                Style {
                    fg,
                    bg,
                    attrs: Attrs {
                        bold: b.primary || focused,
                        ..Default::default()
                    },
                },
                b.rect,
            );
            if focused && b.rect.w >= 5 {
                let arrow_style = Style::new(self.theme.primary_fg, bg);
                canvas.put(b.rect.x, b.rect.y, "▶", arrow_style);
                canvas.put(b.rect.right().saturating_sub(1), b.rect.y, "◀", arrow_style);
            }
            self.hits.push((b.rect, Hit::Button(b.index)));
        }
    }

    fn draw_scrollbar(
        &self,
        canvas: &mut Canvas,
        area: Rect,
        x: u16,
        total: usize,
        offset: usize,
        viewport: usize,
    ) {
        if total <= viewport || viewport == 0 || area.h == 0 {
            return;
        }
        let h = area.h as usize;
        let thumb_len = ((viewport * h) / total).max(1).min(h);
        let max_offset = total - viewport;
        let pos = (offset * (h - thumb_len))
            .checked_div(max_offset)
            .unwrap_or(0);
        for i in 0..h {
            let ch = if i >= pos && i < pos + thumb_len {
                "█"
            } else {
                "│"
            };
            let fg = if ch == "█" {
                self.theme.accent
            } else {
                self.theme.border_dim
            };
            canvas.put(
                x,
                area.y + i as u16,
                ch,
                Style::new(fg, self.theme.panel_bg),
            );
        }
    }

    fn draw_line(&self, canvas: &mut Canvas, x: u16, y: u16, line: &StyledLine, clip: Rect) {
        let mut cx = x;
        for span in &line.spans {
            let style = Style {
                fg: span.style.fg.unwrap_or(self.theme.text),
                bg: span.style.bg.unwrap_or(self.theme.panel_bg),
                attrs: span.style.attrs,
            };
            for ch in span.text.chars() {
                if ch.is_control() {
                    continue;
                }
                let buf = ch.to_string();
                let w = UnicodeWidthStr::width(buf.as_str()) as u16;
                if w == 0 {
                    continue;
                }
                if cx < clip.right() && cx + w <= clip.right() {
                    canvas.put(cx, y, &buf, style);
                }
                cx = cx.saturating_add(w);
                if cx >= clip.right() {
                    return;
                }
            }
        }
    }

    fn draw_message_header(&self, canvas: &mut Canvas, area: Rect) -> u16 {
        if area.is_empty() || !self.cfg.message_given && self.preview.is_some() {
            return 0;
        }
        let wrapped = markup::wrap_lines(&self.message, area.w as usize);
        let shown = wrapped.len().min(area.h as usize);
        for (i, line) in wrapped.iter().take(shown).enumerate() {
            self.draw_line(
                canvas,
                area.x,
                area.y + i as u16,
                line,
                Rect::new(area.x, area.y + i as u16, area.w, 1),
            );
        }
        shown as u16
    }

    fn draw_message_view(&mut self, canvas: &mut Canvas, area: Rect) {
        let show_message = self.cfg.message_given || self.preview.is_none();
        let wrapped = if show_message {
            markup::wrap_lines(&self.message, area.w.max(1) as usize)
        } else {
            Vec::new()
        };
        let gap = if !wrapped.is_empty() && self.preview.is_some() {
            1
        } else {
            0
        };
        let mut total = wrapped.len() + gap;
        if let Some(p) = &self.preview {
            total += p.height;
        }
        self.wrapped = wrapped;
        self.viewport = area;
        self.max_scroll = total.saturating_sub(area.h as usize);
        if self.scroll_y > self.max_scroll {
            self.scroll_y = self.max_scroll;
        }
        let start = self.scroll_y;
        for row in 0..area.h as usize {
            let y = area.y + row as u16;
            let idx = start + row;
            let clip = Rect::new(area.x, y, area.w, 1);
            if idx < self.wrapped.len() {
                self.draw_line(canvas, area.x, y, &self.wrapped[idx], clip);
            } else if gap > 0 && idx == self.wrapped.len() {
                let sep = "┄".repeat(area.w as usize);
                canvas.print_clipped(
                    area.x,
                    y,
                    &sep,
                    Style::new(self.theme.border_dim, self.theme.panel_bg),
                    clip,
                );
            } else if let Some(p) = &self.preview {
                let pidx = idx.saturating_sub(self.wrapped.len() + gap);
                if pidx < p.height {
                    self.draw_preview_row(canvas, area, y, p, pidx);
                }
            }
        }
        self.hits.push((area, Hit::Content));
        self.draw_scrollbar(
            canvas,
            area,
            area.right(),
            total,
            self.scroll_y,
            area.h as usize,
        );
    }

    fn draw_preview_row(
        &self,
        canvas: &mut Canvas,
        area: Rect,
        y: u16,
        preview: &AnsiScreen,
        row: usize,
    ) {
        let Some(cells) = preview.rows.get(row) else {
            return;
        };
        let mut x = area.x as i32 - self.scroll_x as i32;
        for cell in cells {
            if cell.cont {
                x += 0;
                continue;
            }
            let w = UnicodeWidthStr::width(cell.symbol.as_str()) as i32;
            if x >= area.x as i32 && x + w > area.x as i32 && x < area.right() as i32 {
                let style = Style {
                    fg: cell.style.fg.unwrap_or(self.theme.text),
                    bg: cell.style.bg.unwrap_or(self.theme.panel_bg),
                    attrs: cell.style.attrs,
                };
                canvas.put(x as u16, y, &cell.symbol, style);
            }
            x += w.max(1);
        }
    }

    // ------------------------------------------------------------------
    // Input box
    // ------------------------------------------------------------------

    fn draw_input(&mut self, canvas: &mut Canvas, area: Rect, state: &mut InputState) {
        if area.is_empty() {
            return;
        }
        let msg_h = self.draw_message_header(canvas, area);
        let field_y = area.y + msg_h + if msg_h > 0 { 1 } else { 0 };
        if field_y >= area.bottom() {
            return;
        }
        self.hits.push((area, Hit::Content));
        let field = Rect::new(area.x, field_y, area.w, 1);
        canvas.fill_rect(field, Style::new(self.theme.text, self.theme.panel_bg_alt));
        let prefix = "› ";
        canvas.print_clipped(
            field.x,
            field.y,
            prefix,
            Style::new(self.theme.accent, self.theme.panel_bg_alt),
            field,
        );
        let text_x = field.x + 2;
        let avail = field.w.saturating_sub(2).max(1) as usize;
        // Choose the first visible character so the cursor remains visible.
        let mut scroll = state.cursor;
        let mut used = 0usize;
        while scroll > 0 {
            let c = state.chars[scroll - 1];
            let w = UnicodeWidthStr::width(c.to_string().as_str());
            if used + w > avail.saturating_sub(1) {
                break;
            }
            used += w;
            scroll -= 1;
        }
        state.scroll = scroll;
        let mut x = text_x;
        if state.chars.is_empty() {
            let placeholder = "输入内容…";
            canvas.print_clipped(
                x,
                field.y,
                placeholder,
                Style::new(self.theme.dim, self.theme.panel_bg_alt),
                field,
            );
        } else {
            let mut w = 0usize;
            for (i, ch) in state.chars.iter().enumerate().skip(scroll) {
                let buf = ch.to_string();
                let cw = UnicodeWidthStr::width(buf.as_str());
                if w + cw > avail {
                    break;
                }
                let style = if i == state.cursor {
                    Style::new(self.theme.primary_fg, self.theme.accent)
                } else {
                    Style::new(self.theme.text, self.theme.panel_bg_alt)
                };
                canvas.put(x, field.y, &buf, style);
                x += cw as u16;
                w += cw;
            }
        }
        if state.cursor >= state.chars.len() {
            let cursor_x = x.min(field.right().saturating_sub(1));
            let cursor_style = if self.focus == 0 {
                Style::new(self.theme.primary_fg, self.theme.accent)
            } else {
                Style::new(self.theme.text, self.theme.panel_bg_hover)
            };
            let symbol = if state.chars.is_empty() { "输" } else { " " };
            canvas.put(cursor_x, field.y, symbol, cursor_style);
        }
        self.hits.push((field, Hit::InputField));
    }

    // ------------------------------------------------------------------
    // Menu / file / date / time are implemented below.
    // ------------------------------------------------------------------

    fn draw_menu(&mut self, canvas: &mut Canvas, area: Rect, state: &mut MenuState) {
        if area.is_empty() {
            return;
        }
        let msg_h = self.draw_message_header(canvas, area);
        let list_y = area.y + msg_h + if msg_h > 0 { 1 } else { 0 };
        let list_area = Rect::new(area.x, list_y, area.w, area.bottom().saturating_sub(list_y));
        if list_area.is_empty() {
            return;
        }
        let h = list_area.h as usize;
        self.hits.push((list_area, Hit::List));
        if state.items.is_empty() {
            let text = "（没有选项）";
            let tw = UnicodeWidthStr::width(text) as u16;
            canvas.print_clipped(
                list_area.x + list_area.w.saturating_sub(tw) / 2,
                list_area.y + list_area.h / 2,
                text,
                Style::new(self.theme.dim, self.theme.panel_bg),
                list_area,
            );
            self.hits.push((list_area, Hit::List));
            return;
        }
        state.selected = state.selected.min(state.items.len() - 1);
        if state.selected < state.scroll {
            state.scroll = state.selected;
        } else if state.selected >= state.scroll + h {
            state.scroll = state.selected + 1 - h;
        }
        for row in 0..h {
            let idx = state.scroll + row;
            let Some(item) = state.items.get(idx) else {
                break;
            };
            let y = list_area.y + row as u16;
            let rect = Rect::new(list_area.x, y, list_area.w, 1);
            let selected = idx == state.selected;
            let hovered = self
                .mouse
                .map(|(x, yy)| rect.contains(x, yy))
                .unwrap_or(false);
            let bg = if selected {
                self.theme.selection_bg
            } else if hovered {
                self.theme.panel_bg_hover
            } else {
                self.theme.panel_bg
            };
            canvas.fill_rect(rect, Style::new(self.theme.text, bg));
            if selected {
                canvas.put(rect.x, y, "▌", Style::new(self.theme.accent, bg));
            }
            let tx = rect.x + 2;
            let tag = ellipsize(&item.tag, (rect.w as usize).saturating_sub(6).max(2));
            let tag_w = UnicodeWidthStr::width(tag.as_str()) as u16;
            canvas.print_clipped(
                tx,
                y,
                &tag,
                Style {
                    fg: self.theme.accent,
                    bg,
                    attrs: Attrs {
                        bold: selected,
                        ..Default::default()
                    },
                },
                rect,
            );
            if tag_w + 4 < rect.w {
                let label = markup::parse_markup(
                    &item.label,
                    TextStyle {
                        fg: Some(if selected {
                            self.theme.selection_fg
                        } else {
                            self.theme.text
                        }),
                        ..Default::default()
                    },
                );
                if let Some(line) = label.first() {
                    let clip = Rect::new(tx + tag_w + 2, y, rect.w.saturating_sub(tag_w + 4), 1);
                    self.draw_line(canvas, clip.x, y, line, clip);
                }
            }
            self.hits.push((rect, Hit::MenuRow(idx)));
        }
        self.draw_scrollbar(
            canvas,
            list_area,
            list_area.right(),
            state.items.len(),
            state.scroll,
            h,
        );
    }

    fn draw_file(&mut self, canvas: &mut Canvas, area: Rect, state: &mut FileState) {
        if area.is_empty() {
            return;
        }
        let msg_h = self.draw_message_header(canvas, area);
        let mut y = area.y + msg_h + if msg_h > 0 { 1 } else { 0 };
        if y >= area.bottom() {
            return;
        }
        // Path line
        canvas.put(
            area.x,
            y,
            "▸",
            Style::new(self.theme.accent, self.theme.panel_bg),
        );
        let path_text = ellipsize(
            &display_path(&state.cwd),
            (area.w as usize).saturating_sub(2),
        );
        canvas.print_clipped(
            area.x + 2,
            y,
            &path_text,
            Style::new(self.theme.muted, self.theme.panel_bg),
            Rect::new(area.x + 2, y, area.w.saturating_sub(2), 1),
        );
        y += 1;
        if y >= area.bottom() {
            return;
        }
        // Search field
        let field = Rect::new(area.x, y, area.w, 1);
        canvas.fill_rect(field, Style::new(self.theme.text, self.theme.panel_bg_alt));
        canvas.print_clipped(
            field.x,
            field.y,
            "⌕ ",
            Style::new(self.theme.accent, self.theme.panel_bg_alt),
            field,
        );
        let avail = field.w.saturating_sub(2) as usize;
        let shown = ellipsize(&state.search, avail.max(1));
        if state.search.is_empty() {
            canvas.print_clipped(
                field.x + 2,
                field.y,
                "输入以筛选文件…",
                Style::new(self.theme.dim, self.theme.panel_bg_alt),
                field,
            );
        } else {
            canvas.print_clipped(
                field.x + 2,
                field.y,
                &shown,
                Style::new(self.theme.text, self.theme.panel_bg_alt),
                field,
            );
        }
        if self.focus == 0 {
            let cursor_x = (field.x + 2 + UnicodeWidthStr::width(shown.as_str()) as u16)
                .min(field.right().saturating_sub(1));
            let symbol = if state.search.is_empty() { "输" } else { " " };
            canvas.put(
                cursor_x,
                field.y,
                symbol,
                Style::new(self.theme.primary_fg, self.theme.accent),
            );
        }
        self.hits.push((field, Hit::SearchField));
        y += 1;
        // List
        let list_area = Rect::new(area.x, y, area.w, area.bottom().saturating_sub(y));
        if list_area.is_empty() {
            return;
        }
        self.hits.push((list_area, Hit::List));
        if let Some(err) = &state.error {
            let text = ellipsize(err, list_area.w.saturating_sub(2) as usize);
            canvas.print_clipped(
                list_area.x + 1,
                list_area.y,
                &text,
                Style::new(self.theme.danger, self.theme.panel_bg),
                list_area,
            );
        } else if state.visible.is_empty() {
            let text = if state.search.is_empty() {
                "（空目录）"
            } else {
                "没有匹配的项目"
            };
            let tw = UnicodeWidthStr::width(text) as u16;
            canvas.print_clipped(
                list_area.x + list_area.w.saturating_sub(tw) / 2,
                list_area.y + list_area.h / 2,
                text,
                Style::new(self.theme.dim, self.theme.panel_bg),
                list_area,
            );
        }
        let h = list_area.h as usize;
        if !state.visible.is_empty() {
            state.selected = state.selected.min(state.visible.len() - 1);
            if state.selected < state.scroll {
                state.scroll = state.selected;
            } else if state.selected >= state.scroll + h {
                state.scroll = state.selected + 1 - h;
            }
            for row in 0..h {
                let vis_idx = state.scroll + row;
                let Some(&entry_idx) = state.visible.get(vis_idx) else {
                    break;
                };
                let Some(entry) = state.entries.get(entry_idx) else {
                    continue;
                };
                let ry = list_area.y + row as u16;
                let rect = Rect::new(list_area.x, ry, list_area.w, 1);
                let selected = vis_idx == state.selected;
                let hovered = self
                    .mouse
                    .map(|(x, yy)| rect.contains(x, yy))
                    .unwrap_or(false);
                let bg = if selected {
                    self.theme.selection_bg
                } else if hovered {
                    self.theme.panel_bg_hover
                } else {
                    self.theme.panel_bg
                };
                canvas.fill_rect(rect, Style::new(self.theme.text, bg));
                if selected {
                    canvas.put(rect.x, ry, "▌", Style::new(self.theme.accent, bg));
                }
                let (icon, icon_color) = if entry.is_parent {
                    ("⬑", self.theme.dim)
                } else if entry.is_dir {
                    ("▸", self.theme.accent)
                } else {
                    ("·", self.theme.muted)
                };
                let tx = rect.x + 2;
                canvas.print_clipped(tx, ry, icon, Style::new(icon_color, bg), rect);
                let mut name = entry.name.clone();
                if entry.is_dir && !entry.is_parent {
                    name.push('/');
                }
                let name_max = if rect.w > 40 {
                    rect.w.saturating_sub(16) as usize
                } else {
                    rect.w.saturating_sub(5) as usize
                };
                let name = ellipsize(&name, name_max.max(1));
                canvas.print_clipped(
                    tx + 2,
                    ry,
                    &name,
                    Style {
                        fg: if selected {
                            self.theme.selection_fg
                        } else {
                            self.theme.text
                        },
                        bg,
                        attrs: if entry.is_dir {
                            Attrs {
                                bold: true,
                                ..Default::default()
                            }
                        } else {
                            Attrs::default()
                        },
                    },
                    rect,
                );
                if !entry.is_dir && !entry.is_parent && rect.w > 40 {
                    let size = human_size(entry.size);
                    let sw = UnicodeWidthStr::width(size.as_str()) as u16;
                    canvas.print_clipped(
                        rect.right().saturating_sub(sw + 1),
                        ry,
                        &size,
                        Style::new(self.theme.dim, bg),
                        rect,
                    );
                }
                self.hits.push((rect, Hit::FileRow(vis_idx)));
            }
        }
        if !state.visible.is_empty() {
            self.draw_scrollbar(
                canvas,
                list_area,
                list_area.right(),
                state.visible.len(),
                state.scroll,
                h,
            );
        }
    }

    fn draw_date(&mut self, canvas: &mut Canvas, area: Rect, state: &mut DateState) {
        if area.is_empty() {
            return;
        }
        let msg_h = self.draw_message_header(canvas, area);
        let cal_w: u16 = 28;
        let cal_x = area.x + area.w.saturating_sub(cal_w) / 2;
        let mut y = area.y + msg_h + if msg_h > 0 { 1 } else { 0 };
        if y >= area.bottom() {
            return;
        }
        let label = date::month_label(state.view_year, state.view_month);
        let lw = UnicodeWidthStr::width(label.as_str()) as u16;
        canvas.print_clipped(
            cal_x + cal_w.saturating_sub(lw) / 2,
            y,
            &label,
            Style {
                fg: self.theme.text,
                bg: self.theme.panel_bg,
                attrs: Attrs {
                    bold: true,
                    ..Default::default()
                },
            },
            Rect::new(cal_x, y, cal_w, 1),
        );
        let prev_rect = Rect::new(cal_x, y, 2, 1);
        let next_rect = Rect::new(cal_x + cal_w - 2, y, 2, 1);
        canvas.print_clipped(
            prev_rect.x,
            y,
            "‹",
            Style::new(self.theme.accent, self.theme.panel_bg),
            prev_rect,
        );
        canvas.print_clipped(
            next_rect.x + 1,
            y,
            "›",
            Style::new(self.theme.accent, self.theme.panel_bg),
            next_rect,
        );
        self.hits.push((prev_rect, Hit::MonthPrev));
        self.hits.push((next_rect, Hit::MonthNext));
        y += 2;
        for (i, name) in ["一", "二", "三", "四", "五", "六", "日"]
            .iter()
            .enumerate()
        {
            let color = if i >= 5 {
                self.theme.accent2
            } else {
                self.theme.muted
            };
            canvas.put(
                cal_x + i as u16 * 4 + 1,
                y,
                name,
                Style::new(color, self.theme.panel_bg),
            );
        }
        let grid_y = y + 1;
        let first = Date::new(state.view_year, state.view_month, 1).weekday() as usize;
        let days = date::days_in_month(state.view_year, state.view_month);
        let today = Date::today();
        for day in 1..=days {
            let idx = first + day as usize - 1;
            let row = idx / 7;
            let col = idx % 7;
            let d = Date::new(state.view_year, state.view_month, day);
            let x = cal_x + col as u16 * 4;
            let rect = Rect::new(x, grid_y + row as u16, 3, 1);
            if rect.bottom() > area.bottom() {
                continue;
            }
            let selected = d == state.selected;
            let hovered = self
                .mouse
                .map(|(mx, my)| rect.contains(mx, my))
                .unwrap_or(false);
            let bg = if selected {
                self.theme.accent
            } else if hovered {
                self.theme.panel_bg_hover
            } else {
                self.theme.panel_bg
            };
            if selected {
                canvas.fill_rect(rect, Style::new(self.theme.primary_fg, bg));
            }
            let fg = if selected {
                self.theme.primary_fg
            } else if d == today {
                self.theme.today
            } else if col >= 5 {
                self.theme.accent2
            } else {
                self.theme.text
            };
            let text = format!("{day:>2}");
            canvas.print_clipped(
                x + 1,
                rect.y,
                &text,
                Style {
                    fg,
                    bg,
                    attrs: Attrs {
                        bold: selected || d == today,
                        ..Default::default()
                    },
                },
                rect,
            );
            self.hits.push((rect, Hit::Day(d)));
        }
        let info = format!("已选 {}", state.selected.iso());
        let info_y = grid_y + 6;
        if info_y < area.bottom() {
            let iw = UnicodeWidthStr::width(info.as_str()) as u16;
            canvas.print_clipped(
                area.x + area.w.saturating_sub(iw) / 2,
                info_y,
                &info,
                Style::new(self.theme.muted, self.theme.panel_bg),
                Rect::new(area.x, info_y, area.w, 1),
            );
        }
    }

    fn draw_time(&mut self, canvas: &mut Canvas, area: Rect, state: &mut TimeState) {
        if area.is_empty() {
            return;
        }
        let msg_h = self.draw_message_header(canvas, area);
        let widget_w: u16 = 24;
        let x0 = area.x + area.w.saturating_sub(widget_w) / 2;
        let y0 = area.y + msg_h + if msg_h > 0 { 1 } else { 0 };
        if y0 + 5 >= area.bottom() {
            return;
        }
        let values = [state.hour, state.minute, state.second];
        let labels = ["时", "分", "秒"];
        for i in 0..3 {
            let x = x0 + i as u16 * 9;
            let selected = state.field == i;
            let border_color = if selected {
                self.theme.accent
            } else {
                self.theme.border_dim
            };
            let bg = if selected {
                self.theme.selection_bg
            } else {
                self.theme.panel_bg
            };
            // up / down arrows
            let up_rect = Rect::new(x + 2, y0, 1, 1);
            let down_rect = Rect::new(x + 2, y0 + 5, 1, 1);
            canvas.put(
                x + 2,
                y0,
                "▲",
                Style::new(
                    if selected {
                        self.theme.accent
                    } else {
                        self.theme.dim
                    },
                    self.theme.panel_bg,
                ),
            );
            canvas.put(
                x + 2,
                y0 + 5,
                "▼",
                Style::new(
                    if selected {
                        self.theme.accent
                    } else {
                        self.theme.dim
                    },
                    self.theme.panel_bg,
                ),
            );
            self.hits.push((up_rect, Hit::TimeUp(i)));
            self.hits.push((down_rect, Hit::TimeDown(i)));
            // box
            let box_rect = Rect::new(x, y0 + 1, 6, 3);
            canvas.fill_rect(box_rect, Style::new(self.theme.text, bg));
            canvas.put(x, y0 + 1, "╭", Style::new(border_color, bg));
            canvas.put(x + 5, y0 + 1, "╮", Style::new(border_color, bg));
            canvas.put(x, y0 + 3, "╰", Style::new(border_color, bg));
            canvas.put(x + 5, y0 + 3, "╯", Style::new(border_color, bg));
            for k in 1..5 {
                canvas.put(x + k, y0 + 1, "─", Style::new(border_color, bg));
                canvas.put(x + k, y0 + 3, "─", Style::new(border_color, bg));
            }
            canvas.put(x, y0 + 2, "│", Style::new(border_color, bg));
            canvas.put(x + 5, y0 + 2, "│", Style::new(border_color, bg));
            let text = format!("{:02}", values[i]);
            canvas.print_clipped(
                x + 2,
                y0 + 2,
                &text,
                Style {
                    fg: if selected {
                        self.theme.accent
                    } else {
                        self.theme.text
                    },
                    bg,
                    attrs: Attrs {
                        bold: selected,
                        ..Default::default()
                    },
                },
                box_rect,
            );
            self.hits.push((box_rect, Hit::TimeField(i)));
            // label
            let lw = UnicodeWidthStr::width(labels[i]) as u16;
            canvas.print_clipped(
                x + 3 - lw / 2,
                y0 + 4,
                labels[i],
                Style::new(
                    if selected {
                        self.theme.accent
                    } else {
                        self.theme.dim
                    },
                    self.theme.panel_bg,
                ),
                Rect::new(x, y0 + 4, 6, 1),
            );
            if i < 2 {
                canvas.put(
                    x + 7,
                    y0 + 2,
                    ":",
                    Style::new(self.theme.muted, self.theme.panel_bg),
                );
            }
        }
    }

    fn draw_progress(&mut self, canvas: &mut Canvas, area: Rect, state: &mut ProgressState) {
        if area.is_empty() {
            return;
        }
        let msg_h = self.draw_message_header(canvas, area);
        let mut y = area.y + msg_h + if msg_h > 0 { 1 } else { 0 };
        if y >= area.bottom() {
            return;
        }
        let bar_y = y;
        let label = match (state.percent, state.finished) {
            (Some(p), _) => format!("{p:>3}%"),
            (None, true) => "完成".to_string(),
            (None, false) => "…".to_string(),
        };
        let label_w = UnicodeWidthStr::width(label.as_str()) as u16;
        let bar_w = area.w.saturating_sub(label_w + 2).max(4) as usize;
        let filled = match state.percent {
            Some(p) => (bar_w * p as usize / 100).min(bar_w),
            None if state.finished => bar_w,
            None => 0,
        };
        for i in 0..bar_w {
            let in_pulse = if state.finished || state.percent.is_some() {
                false
            } else {
                let pos = (state.spinner as usize * 2) % bar_w;
                (i as isize - pos as isize).rem_euclid(bar_w as isize) < 8
            };
            let on = i < filled || in_pulse;
            let ch = if on { "█" } else { "░" };
            let fg = if state.percent.is_some() && i < filled {
                self.theme.accent
            } else if in_pulse {
                self.theme.accent2
            } else {
                self.theme.border_dim
            };
            canvas.put(
                area.x + i as u16,
                bar_y,
                ch,
                Style::new(fg, self.theme.panel_bg),
            );
        }
        canvas.print_clipped(
            area.x + area.w.saturating_sub(label_w),
            bar_y,
            &label,
            Style {
                fg: if state.finished {
                    self.theme.success
                } else {
                    self.theme.accent
                },
                bg: self.theme.panel_bg,
                attrs: Attrs {
                    bold: true,
                    ..Default::default()
                },
            },
            Rect::new(area.x, bar_y, area.w, 1),
        );
        y += 1;
        if y >= area.bottom() {
            return;
        }
        let status = if state.status.is_empty() {
            "等待管道输出…".to_string()
        } else {
            ellipsize(&state.status, area.w.saturating_sub(2) as usize)
        };
        let elapsed = state.started.elapsed().as_secs();
        let tail = match state.exit_code {
            Some(code) => format!(
                "{} · {} · 退出码 {code}",
                human_size(state.bytes as u64),
                format_elapsed(elapsed)
            ),
            None => format!(
                "{} · {}",
                human_size(state.bytes as u64),
                format_elapsed(elapsed)
            ),
        };
        let tail_w = UnicodeWidthStr::width(tail.as_str()) as u16;
        let status_max = area.w.saturating_sub(tail_w + 2) as usize;
        canvas.print_clipped(
            area.x,
            y,
            &ellipsize(&status, status_max.max(4)),
            Style::new(self.theme.muted, self.theme.panel_bg),
            Rect::new(area.x, y, area.w.saturating_sub(tail_w + 1), 1),
        );
        canvas.print_clipped(
            area.x + area.w.saturating_sub(tail_w),
            y,
            &tail,
            Style::new(self.theme.dim, self.theme.panel_bg),
            Rect::new(area.x, y, area.w, 1),
        );
        y += 1;
        if y < area.bottom() {
            let rule = "─".repeat(area.w as usize);
            canvas.print_clipped(
                area.x,
                y,
                &rule,
                Style::new(self.theme.border_dim, self.theme.panel_bg),
                Rect::new(area.x, y, area.w, 1),
            );
            y += 1;
        }
        let log_area = Rect::new(area.x, y, area.w, area.bottom().saturating_sub(y));
        if log_area.is_empty() {
            return;
        }
        let total = state.screen.height;
        let view_h = log_area.h as usize;
        let max_scroll = total.saturating_sub(view_h);
        if state.auto_scroll {
            state.scroll = max_scroll;
        } else {
            state.scroll = state.scroll.min(max_scroll);
            if state.scroll >= max_scroll {
                state.auto_scroll = true;
            }
        }
        if total == 0 {
            canvas.print_clipped(
                log_area.x + 1,
                log_area.y,
                "等待管道输出…",
                Style::new(self.theme.dim, self.theme.panel_bg),
                log_area,
            );
        } else {
            for row in 0..view_h {
                let idx = state.scroll + row;
                if idx >= total {
                    break;
                }
                let y = log_area.y + row as u16;
                let Some(cells) = state.screen.rows.get(idx) else {
                    continue;
                };
                let mut x = log_area.x;
                for cell in cells {
                    if cell.cont {
                        continue;
                    }
                    let w = UnicodeWidthStr::width(cell.symbol.as_str()) as u16;
                    if x + w > log_area.right() {
                        break;
                    }
                    let style = Style {
                        fg: cell.style.fg.unwrap_or(self.theme.text),
                        bg: cell.style.bg.unwrap_or(self.theme.panel_bg),
                        attrs: cell.style.attrs,
                    };
                    canvas.put(x, y, &cell.symbol, style);
                    x += w.max(1);
                }
            }
            self.draw_scrollbar(
                canvas,
                log_area,
                log_area.right(),
                total,
                state.scroll,
                view_h,
            );
        }
        self.hits.push((log_area, Hit::List));
        self.hits.push((area, Hit::Content));
    }

    // ------------------------------------------------------------------
    // Event handling
    // ------------------------------------------------------------------

    fn handle_event(&mut self, ev: Event) {
        match ev {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.handle_key(key),
            Event::Mouse(m) => self.handle_mouse(m),
            Event::Resize(w, h) => {
                self.screen = Rect::new(0, 0, w, h);
            }
            Event::Paste(text) => self.handle_paste(&text),
            _ => {}
        }
    }

    fn handle_paste(&mut self, text: &str) {
        match &mut self.body {
            Body::Input(state) if self.focus == 0 => {
                for ch in text.chars().filter(|c| !c.is_control()) {
                    state.chars.insert(state.cursor, ch);
                    state.cursor += 1;
                }
            }
            Body::File(state) if self.focus == 0 => {
                state
                    .search
                    .push_str(&text.chars().filter(|c| !c.is_control()).collect::<String>());
                state.apply_filter();
            }
            _ => {}
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(key.code, KeyCode::Char('c')) {
            self.cancel();
            return;
        }
        if matches!(key.code, KeyCode::Esc) {
            self.handle_escape();
            return;
        }
        match self.cfg.kind {
            Kind::MsgBox => {
                self.handle_msgbox_key(key);
                return;
            }
            Kind::YesNo => {
                self.handle_yesno_key(key);
                return;
            }
            Kind::Progress | Kind::Run => {
                self.handle_progress_key(key);
                return;
            }
            _ => {}
        }
        if matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
            let delta = if matches!(key.code, KeyCode::BackTab)
                || key.modifiers.contains(KeyModifiers::SHIFT)
            {
                -1
            } else {
                1
            };
            self.cycle_focus(delta);
            return;
        }
        if self.focus > 0 {
            match key.code {
                KeyCode::Left | KeyCode::Up => self.cycle_focus(-1),
                KeyCode::Right | KeyCode::Down => self.cycle_focus(1),
                KeyCode::Enter | KeyCode::Char(' ') => {
                    self.activate_button(self.focus - 1);
                }
                _ => {}
            }
            return;
        }
        let mut body = std::mem::replace(&mut self.body, Body::Message);
        match &mut body {
            Body::Input(state) => self.handle_input_key(key, state),
            Body::Menu(state) => self.handle_menu_key(key, state),
            Body::File(state) => self.handle_file_key(key, state),
            Body::Date(state) => self.handle_date_key(key, state),
            Body::Time(state) => self.handle_time_key(key, state),
            _ => {}
        }
        self.body = body;
    }

    fn handle_escape(&mut self) {
        match self.cfg.kind {
            Kind::MsgBox | Kind::Progress | Kind::Run => self.outcome = Some(Outcome::Done),
            Kind::YesNo => self.cancel(),
            Kind::File | Kind::Folder => {
                if let Body::File(state) = &mut self.body {
                    if !state.search.is_empty() {
                        state.search.clear();
                        state.apply_filter();
                        return;
                    }
                }
                self.cancel();
            }
            _ => self.cancel(),
        }
    }

    fn handle_msgbox_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Char('q') => {
                self.outcome = Some(Outcome::Done)
            }
            KeyCode::Up => self.scroll_content(-1),
            KeyCode::Down => self.scroll_content(1),
            KeyCode::PageUp => self.scroll_content(-(self.viewport.h.max(1) as i32 - 1)),
            KeyCode::PageDown => self.scroll_content(self.viewport.h.max(1) as i32 - 1),
            KeyCode::Home => self.scroll_y = 0,
            KeyCode::End => self.scroll_y = self.max_scroll,
            KeyCode::Left => {
                self.scroll_x = self.scroll_x.saturating_sub(2);
            }
            KeyCode::Right => {
                if let Some(p) = &self.preview {
                    let max = p.width.saturating_sub(self.viewport.w as usize);
                    self.scroll_x = (self.scroll_x + 2).min(max);
                }
            }
            _ => {}
        }
    }

    fn handle_yesno_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                self.outcome = Some(Outcome::Value("true".into()))
            }
            KeyCode::Char('n') | KeyCode::Char('N') => self.outcome = Some(Outcome::No),
            KeyCode::Tab | KeyCode::BackTab => {
                let delta = if matches!(key.code, KeyCode::BackTab) {
                    -1
                } else {
                    1
                };
                self.cycle_focus(delta);
            }
            KeyCode::Left => self.cycle_focus(-1),
            KeyCode::Right => self.cycle_focus(1),
            KeyCode::Enter | KeyCode::Char(' ') => {
                self.activate_button(self.focus.saturating_sub(1))
            }
            KeyCode::Up => self.scroll_content(-1),
            KeyCode::Down => self.scroll_content(1),
            KeyCode::PageUp => self.scroll_content(-(self.viewport.h.max(1) as i32 - 1)),
            KeyCode::PageDown => self.scroll_content(self.viewport.h.max(1) as i32 - 1),
            KeyCode::Home => self.scroll_y = 0,
            KeyCode::End => self.scroll_y = self.max_scroll,
            _ => {}
        }
    }

    fn handle_input_key(&mut self, key: KeyEvent, state: &mut InputState) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Enter => self.outcome = Some(Outcome::Value(state.chars.iter().collect())),
            KeyCode::Left => state.cursor = state.cursor.saturating_sub(1),
            KeyCode::Right => {
                if state.cursor < state.chars.len() {
                    state.cursor += 1;
                }
            }
            KeyCode::Home => state.cursor = 0,
            KeyCode::End => state.cursor = state.chars.len(),
            KeyCode::Backspace => {
                if state.cursor > 0 {
                    state.cursor -= 1;
                    state.chars.remove(state.cursor);
                }
            }
            KeyCode::Delete => {
                if state.cursor < state.chars.len() {
                    state.chars.remove(state.cursor);
                }
            }
            KeyCode::Up | KeyCode::Down => {}
            KeyCode::Char(c) if ctrl => match c.to_ascii_lowercase() {
                'a' => state.cursor = 0,
                'e' => state.cursor = state.chars.len(),
                'u' => {
                    state.chars.drain(..state.cursor);
                    state.cursor = 0;
                }
                'k' => {
                    state.chars.truncate(state.cursor);
                }
                'w' => {
                    let mut end = state.cursor;
                    while end > 0 && state.chars[end - 1].is_whitespace() {
                        end -= 1;
                    }
                    while end > 0 && !state.chars[end - 1].is_whitespace() {
                        end -= 1;
                    }
                    state.chars.drain(end..state.cursor);
                    state.cursor = end;
                }
                _ => {}
            },
            KeyCode::Char(c) if !ctrl && !alt => {
                state.chars.insert(state.cursor, c);
                state.cursor += 1;
            }
            _ => {}
        }
    }

    fn handle_menu_key(&mut self, key: KeyEvent, state: &mut MenuState) {
        match key.code {
            KeyCode::Up => state.move_selection(-1),
            KeyCode::Down => state.move_selection(1),
            KeyCode::PageUp => state.move_selection(-5),
            KeyCode::PageDown => state.move_selection(5),
            KeyCode::Home => state.selected = 0,
            KeyCode::End => state.selected = state.items.len().saturating_sub(1),
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(item) = state.items.get(state.selected) {
                    self.outcome = Some(Outcome::Value(item.tag.clone()));
                }
            }
            _ => {}
        }
    }

    fn handle_file_key(&mut self, key: KeyEvent, state: &mut FileState) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Up => state.move_selection(-1),
            KeyCode::Down => state.move_selection(1),
            KeyCode::PageUp => state.move_selection(-8),
            KeyCode::PageDown => state.move_selection(8),
            KeyCode::Home => state.selected = 0,
            KeyCode::End => state.selected = state.visible.len().saturating_sub(1),
            KeyCode::Enter => self.file_activate_state(state),
            KeyCode::Backspace => {
                if !state.search.is_empty() {
                    state.search.pop();
                    state.apply_filter();
                } else {
                    state.go_up();
                }
            }
            KeyCode::Char('h') | KeyCode::Char('H') if ctrl => {
                state.show_hidden = !state.show_hidden;
                state.reload();
            }
            KeyCode::Char(c) if !ctrl && !alt => {
                state.search.push(c);
                state.apply_filter();
            }
            _ => {}
        }
    }

    fn handle_date_key(&mut self, key: KeyEvent, state: &mut DateState) {
        match key.code {
            KeyCode::Left => state.shift_days(-1),
            KeyCode::Right => state.shift_days(1),
            KeyCode::Up => state.shift_days(-7),
            KeyCode::Down => state.shift_days(7),
            KeyCode::PageUp => state.shift_months(-1),
            KeyCode::PageDown => state.shift_months(1),
            KeyCode::Home => {
                state.selected = Date::today();
                state.sync_view();
            }
            KeyCode::Enter => {
                self.outcome = Some(Outcome::Value(state.selected.iso()));
            }
            _ => {}
        }
    }

    fn handle_time_key(&mut self, key: KeyEvent, state: &mut TimeState) {
        match key.code {
            KeyCode::Left => state.field = state.field.saturating_sub(1),
            KeyCode::Right => state.field = (state.field + 1).min(2),
            KeyCode::Up => state.adjust(state.field, 1),
            KeyCode::Down => state.adjust(state.field, -1),
            KeyCode::PageUp => state.adjust(state.field, 5),
            KeyCode::PageDown => state.adjust(state.field, -5),
            KeyCode::Home => state.set(state.field, 0),
            KeyCode::End => state.set(state.field, 59),
            KeyCode::Enter => {
                self.outcome = Some(Outcome::Value(format!(
                    "{:02}:{:02}:{:02}",
                    state.hour, state.minute, state.second
                )));
            }
            _ => {}
        }
    }

    fn handle_progress_key(&mut self, key: KeyEvent) {
        if let Body::Progress(state) = &mut self.body {
            match key.code {
                KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Char('q') => {
                    self.outcome = Some(Outcome::Done);
                }
                KeyCode::Up => {
                    state.auto_scroll = false;
                    state.scroll = state.scroll.saturating_sub(1);
                }
                KeyCode::Down => {
                    state.scroll = state.scroll.saturating_add(1);
                }
                KeyCode::PageUp => {
                    state.auto_scroll = false;
                    state.scroll = state.scroll.saturating_sub(8);
                }
                KeyCode::PageDown => {
                    state.scroll = state.scroll.saturating_add(8);
                }
                KeyCode::Home => {
                    state.auto_scroll = false;
                    state.scroll = 0;
                }
                KeyCode::End => {
                    state.auto_scroll = true;
                }
                _ => {}
            }
        }
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        let pos = (mouse.column, mouse.row);
        match mouse.kind {
            MouseEventKind::Moved => {
                if self.mouse != Some(pos) {
                    self.mouse = Some(pos);
                }
            }
            MouseEventKind::ScrollUp => {
                let shift = mouse.modifiers.contains(KeyModifiers::SHIFT);
                self.handle_scroll(pos, -1, shift)
            }
            MouseEventKind::ScrollDown => {
                let shift = mouse.modifiers.contains(KeyModifiers::SHIFT);
                self.handle_scroll(pos, 1, shift)
            }
            MouseEventKind::Down(MouseButton::Left) => {
                self.mouse = Some(pos);
                if let Some(hit) = self.hit_at(pos.0, pos.1) {
                    self.handle_click(hit, pos);
                }
            }
            _ => {}
        }
    }

    fn handle_scroll(&mut self, pos: (u16, u16), dir: i32, shift: bool) {
        let hit = self.hit_at(pos.0, pos.1);
        if let Some(Hit::Button(_)) = hit {
            return;
        }
        match &mut self.body {
            Body::Message | Body::YesNo => {
                if shift {
                    self.scroll_horizontal(dir * 2);
                } else {
                    self.scroll_content(dir);
                }
            }
            Body::Menu(state) => state.move_selection(dir),
            Body::File(state) => state.move_selection(dir),
            Body::Date(state) => state.shift_months(dir),
            Body::Time(state) => {
                if let Some(Hit::TimeField(i) | Hit::TimeUp(i) | Hit::TimeDown(i)) = hit {
                    state.field = i;
                }
                let field = state.field;
                state.adjust(field, dir);
            }
            Body::Progress(state) => {
                if dir < 0 {
                    state.auto_scroll = false;
                    state.scroll = state.scroll.saturating_sub(1);
                } else {
                    state.scroll = state.scroll.saturating_add(1);
                }
            }
            Body::Input(_) => {}
        }
    }

    fn handle_click(&mut self, hit: Hit, pos: (u16, u16)) {
        if let Hit::Button(i) = hit {
            self.focus = i + 1;
            self.activate_button(i);
            return;
        }
        self.focus = 0;
        let field_rect = self
            .hits
            .iter()
            .rev()
            .find(|(r, h)| *h == hit && r.contains(pos.0, pos.1))
            .map(|(r, _)| *r);
        let mut body = std::mem::replace(&mut self.body, Body::Message);
        match hit {
            Hit::Button(_) => {}
            Hit::InputField => {
                if let (Body::Input(state), Some(rect)) = (&mut body, field_rect) {
                    let target = (pos.0.saturating_sub(rect.x + 2)) as usize;
                    let mut width = 0usize;
                    let mut cursor = state.chars.len();
                    for (i, ch) in state.chars.iter().enumerate().skip(state.scroll) {
                        let cw = UnicodeWidthStr::width(ch.to_string().as_str());
                        if target < width + cw {
                            cursor = i;
                            break;
                        }
                        width += cw;
                    }
                    state.cursor = cursor;
                }
            }
            Hit::SearchField | Hit::Content | Hit::List => {
                let _ = &mut body;
            }
            Hit::MenuRow(i) => {
                if let Body::Menu(state) = &mut body {
                    if state.selected == i {
                        if let Some(item) = state.items.get(i) {
                            self.outcome = Some(Outcome::Value(item.tag.clone()));
                        }
                    } else {
                        state.selected = i.min(state.items.len().saturating_sub(1));
                    }
                }
            }
            Hit::FileRow(i) => {
                if let Body::File(state) = &mut body {
                    if state.selected == i {
                        self.file_activate_state(state);
                    } else {
                        state.selected = i.min(state.visible.len().saturating_sub(1));
                    }
                }
            }
            Hit::MonthPrev => {
                if let Body::Date(state) = &mut body {
                    state.shift_view(-1);
                }
            }
            Hit::MonthNext => {
                if let Body::Date(state) = &mut body {
                    state.shift_view(1);
                }
            }
            Hit::Day(day) => {
                if let Body::Date(state) = &mut body {
                    state.selected = day;
                    state.view_year = day.year;
                    state.view_month = day.month;
                }
            }
            Hit::TimeField(i) => {
                if let Body::Time(state) = &mut body {
                    state.field = i;
                }
            }
            Hit::TimeUp(i) | Hit::TimeDown(i) => {
                let delta = if matches!(hit, Hit::TimeUp(_)) { 1 } else { -1 };
                if let Body::Time(state) = &mut body {
                    state.field = i;
                    state.adjust(i, delta);
                }
            }
        }
        self.body = body;
    }

    fn hit_at(&self, x: u16, y: u16) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, h)| *h)
    }

    fn scroll_horizontal(&mut self, delta: i32) {
        let max = self
            .preview
            .as_ref()
            .map(|p| p.width.saturating_sub(self.viewport.w as usize))
            .unwrap_or(0);
        let next = self.scroll_x as i32 + delta;
        self.scroll_x = next.clamp(0, max as i32) as usize;
    }

    fn scroll_content(&mut self, delta: i32) {
        let next = self.scroll_y as i32 + delta;
        self.scroll_y = next.clamp(0, self.max_scroll as i32) as usize;
    }

    fn cycle_focus(&mut self, delta: i32) {
        let n = self.buttons.len();
        if n == 0 {
            return;
        }
        let body_focusable = !matches!(self.cfg.kind, Kind::MsgBox | Kind::YesNo);
        if !body_focusable {
            let cur = self.focus.max(1) as i32 - 1;
            let next = (cur + delta).rem_euclid(n as i32);
            self.focus = next as usize + 1;
            return;
        }
        let total = n as i32 + 1;
        let cur = self.focus as i32;
        let next = (cur + delta).rem_euclid(total);
        self.focus = next as usize;
    }

    fn activate_button(&mut self, index: usize) {
        match self.cfg.kind {
            Kind::MsgBox => self.outcome = Some(Outcome::Done),
            Kind::YesNo => {
                if index == 0 {
                    self.outcome = Some(Outcome::Value("true".into()));
                } else {
                    self.outcome = Some(Outcome::No);
                }
            }
            Kind::Input => {
                if index == 0 {
                    if let Body::Input(state) = &self.body {
                        self.outcome = Some(Outcome::Value(state.chars.iter().collect()));
                    }
                } else {
                    self.cancel();
                }
            }
            Kind::Menu => {
                if index == 0 {
                    if let Body::Menu(state) = &self.body {
                        if let Some(item) = state.items.get(state.selected) {
                            self.outcome = Some(Outcome::Value(item.tag.clone()));
                        }
                    }
                } else {
                    self.cancel();
                }
            }
            Kind::File => {
                if index == 0 {
                    self.file_activate();
                } else {
                    self.cancel();
                }
            }
            Kind::Folder => {
                if index == 0 {
                    if let Body::File(state) = &self.body {
                        self.outcome = Some(Outcome::Value(state.cwd.display().to_string()));
                    }
                } else {
                    self.cancel();
                }
            }
            Kind::Date => {
                if index == 0 {
                    if let Body::Date(state) = &self.body {
                        self.outcome = Some(Outcome::Value(state.selected.iso()));
                    }
                } else {
                    self.cancel();
                }
            }
            Kind::Time => {
                if index == 0 {
                    if let Body::Time(state) = &self.body {
                        self.outcome = Some(Outcome::Value(format!(
                            "{:02}:{:02}:{:02}",
                            state.hour, state.minute, state.second
                        )));
                    }
                } else {
                    self.cancel();
                }
            }
            Kind::Progress | Kind::Run => self.outcome = Some(Outcome::Done),
        }
    }

    fn cancel(&mut self) {
        self.outcome = Some(Outcome::Cancel);
    }

    fn file_activate(&mut self) {
        let mut body = std::mem::replace(&mut self.body, Body::Message);
        if let Body::File(state) = &mut body {
            self.file_activate_state(state);
        }
        self.body = body;
    }

    fn file_activate_state(&mut self, state: &mut FileState) {
        let Some(entry) = state.current().cloned() else {
            return;
        };
        if entry.is_parent {
            state.go_up();
        } else if entry.is_dir {
            state.enter_dir(entry.path);
        } else if self.cfg.kind == Kind::File {
            self.outcome = Some(Outcome::Value(entry.path.display().to_string()));
        }
    }

    fn stream_active(&self) -> bool {
        matches!(&self.body, Body::Progress(state) if !state.finished)
    }

    fn pump_stream(&mut self) {
        let Body::Progress(state) = &mut self.body else {
            return;
        };
        let mut got_eof = false;
        loop {
            match state.rx.try_recv() {
                Ok(StreamMsg::Data(data)) => {
                    state.bytes += data.len();
                    state.pending.extend_from_slice(&data);
                }
                Ok(StreamMsg::Exit(code)) => {
                    state.exit_code = Some(code);
                }
                Ok(StreamMsg::Eof) => {
                    state.finished = true;
                    got_eof = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    state.finished = true;
                    got_eof = true;
                    break;
                }
            }
        }
        if state.pending.is_empty() && !got_eof {
            return;
        }
        let due = got_eof
            || state.last_parse.elapsed() >= Duration::from_millis(60)
            || state.pending.len() >= 64 * 1024;
        if !due {
            return;
        }
        state.raw.extend_from_slice(&state.pending);
        state.pending.clear();
        const MAX_RAW: usize = 256 * 1024;
        if state.raw.len() > MAX_RAW {
            let drain = state.raw.len() - MAX_RAW;
            state.raw.drain(..drain);
        }
        state.screen = ansi::parse(&state.raw);
        let text = ansi::plain_text(&state.screen);
        let lines: Vec<String> = text
            .lines()
            .map(|l| l.trim_end().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if let Some(last) = lines.last() {
            state.status = last.trim().to_string();
        }
        if let Some(p) = detect_progress(&lines) {
            state.percent = Some(p);
        }
        if state.finished && state.bytes == 0 {
            state.status =
                "没有收到输出：很多命令把进度写到 stderr，试试在命令后加上 2>&1".to_string();
        } else if state.finished && state.status.is_empty() {
            state.status = "输入已结束".to_string();
        }
        state.last_parse = Instant::now();
    }
}

fn button_labels(cfg: &Config) -> Vec<(String, bool)> {
    let ok = cfg.ok_label.clone();
    let cancel = cfg
        .cancel_label
        .clone()
        .unwrap_or_else(|| "取消".to_string());
    match cfg.kind {
        Kind::MsgBox => vec![(ok.unwrap_or_else(|| "确定".into()), true)],
        Kind::YesNo => vec![
            (ok.unwrap_or_else(|| "是".into()), true),
            (
                cfg.cancel_label.clone().unwrap_or_else(|| "否".into()),
                false,
            ),
        ],
        Kind::Input => {
            let mut v = vec![(ok.unwrap_or_else(|| "确定".into()), true)];
            if !cfg.no_cancel {
                v.push((cancel, false));
            }
            v
        }
        Kind::Menu => {
            let mut v = vec![(ok.unwrap_or_else(|| "选择".into()), true)];
            if !cfg.no_cancel {
                v.push((cancel, false));
            }
            v
        }
        Kind::File => {
            let mut v = vec![(ok.unwrap_or_else(|| "选择".into()), true)];
            if !cfg.no_cancel {
                v.push((cancel, false));
            }
            v
        }
        Kind::Folder => {
            let mut v = vec![(ok.unwrap_or_else(|| "选择此文件夹".into()), true)];
            if !cfg.no_cancel {
                v.push((cancel, false));
            }
            v
        }
        Kind::Date | Kind::Time => {
            let mut v = vec![(ok.unwrap_or_else(|| "确定".into()), true)];
            if !cfg.no_cancel {
                v.push((cancel, false));
            }
            v
        }
        Kind::Progress | Kind::Run => vec![(ok.unwrap_or_else(|| "关闭".into()), true)],
    }
}

// ---------------------------------------------------------------------------
// Body state helpers
// ---------------------------------------------------------------------------

impl MenuState {
    fn move_selection(&mut self, delta: i32) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() as i32 - 1;
        self.selected = (self.selected as i32 + delta).clamp(0, last) as usize;
    }
}

impl FileState {
    fn new(start: &Path, folder_mode: bool) -> Self {
        let mut state = Self {
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            entries: Vec::new(),
            visible: Vec::new(),
            selected: 0,
            scroll: 0,
            search: String::new(),
            folder_mode,
            show_hidden: false,
            error: None,
        };
        let raw = if start.as_os_str().is_empty() {
            if folder_mode {
                home_path()
            } else {
                state.cwd.clone()
            }
        } else if start.is_absolute() {
            start.to_path_buf()
        } else {
            state.cwd.join(start)
        };
        let (cwd, pending) = if raw.is_dir() {
            (raw, None)
        } else if raw.is_file() {
            (
                raw.parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| state.cwd.clone()),
                raw.file_name().map(|n| n.to_string_lossy().to_string()),
            )
        } else if let Some(parent) = raw.parent() {
            if parent.is_dir() {
                (
                    parent.to_path_buf(),
                    raw.file_name().map(|n| n.to_string_lossy().to_string()),
                )
            } else {
                (state.cwd.clone(), None)
            }
        } else {
            (state.cwd.clone(), None)
        };
        state.cwd = std::fs::canonicalize(&cwd).unwrap_or(cwd);
        state.reload();
        if let Some(name) = pending {
            if let Some(pos) = state
                .visible
                .iter()
                .position(|&i| state.entries[i].name == name)
            {
                state.selected = pos;
            }
        }
        state
    }

    fn reload(&mut self) {
        self.entries.clear();
        self.error = None;
        if let Some(parent) = self.cwd.parent() {
            self.entries.push(FileEntry {
                name: "..".to_string(),
                path: parent.to_path_buf(),
                is_dir: true,
                is_parent: true,
                size: 0,
            });
        }
        match std::fs::read_dir(&self.cwd) {
            Ok(rd) => {
                for item in rd.flatten() {
                    let name = item.file_name().to_string_lossy().to_string();
                    if !self.show_hidden && name.starts_with('.') {
                        continue;
                    }
                    let path = item.path();
                    let is_dir = path.is_dir();
                    if self.folder_mode && !is_dir {
                        continue;
                    }
                    let size = if is_dir {
                        0
                    } else {
                        std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
                    };
                    self.entries.push(FileEntry {
                        name,
                        path,
                        is_dir,
                        is_parent: false,
                        size,
                    });
                }
                let start = if self.entries.first().map(|e| e.is_parent).unwrap_or(false) {
                    1.min(self.entries.len())
                } else {
                    0
                };
                self.entries[start..].sort_by(|a, b| {
                    b.is_dir
                        .cmp(&a.is_dir)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
            }
            Err(e) => {
                self.error = Some(format!("无法读取目录：{e}"));
            }
        }
        self.apply_filter();
    }

    fn apply_filter(&mut self) {
        let needle = self.search.to_lowercase();
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                if e.is_parent {
                    return needle.is_empty();
                }
                needle.is_empty() || e.name.to_lowercase().contains(&needle)
            })
            .map(|(i, _)| i)
            .collect();
        self.selected = 0;
        self.scroll = 0;
    }

    fn current(&self) -> Option<&FileEntry> {
        self.visible
            .get(self.selected)
            .and_then(|&i| self.entries.get(i))
    }

    fn move_selection(&mut self, delta: i32) {
        if self.visible.is_empty() {
            self.selected = 0;
            return;
        }
        let last = self.visible.len() as i32 - 1;
        self.selected = (self.selected as i32 + delta).clamp(0, last) as usize;
    }

    fn go_up(&mut self) {
        let Some(parent) = self.cwd.parent().map(Path::to_path_buf) else {
            return;
        };
        let old_name = self
            .cwd
            .file_name()
            .map(|n| n.to_string_lossy().to_string());
        self.cwd = std::fs::canonicalize(&parent).unwrap_or(parent);
        self.search.clear();
        self.reload();
        if let Some(name) = old_name {
            if let Some(pos) = self
                .visible
                .iter()
                .position(|&i| self.entries[i].name == name)
            {
                self.selected = pos;
            }
        }
    }

    fn enter_dir(&mut self, path: PathBuf) {
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if !path.is_dir() {
            return;
        }
        self.cwd = path;
        self.search.clear();
        self.reload();
        self.selected = 0;
    }
}

impl DateState {
    fn sync_view(&mut self) {
        self.view_year = self.selected.year;
        self.view_month = self.selected.month;
    }

    fn shift_days(&mut self, days: i64) {
        self.selected = self.selected.add_days(days);
        self.sync_view();
    }

    fn shift_months(&mut self, months: i32) {
        self.selected = self.selected.add_months(months);
        self.sync_view();
    }

    fn shift_view(&mut self, months: i32) {
        let d = Date::new(self.view_year, self.view_month, 1).add_months(months);
        self.view_year = d.year;
        self.view_month = d.month;
    }
}

impl TimeState {
    fn adjust(&mut self, field: usize, delta: i32) {
        let (value, modulo) = match field {
            0 => (self.hour as i32, 24),
            1 => (self.minute as i32, 60),
            _ => (self.second as i32, 60),
        };
        let value = (value + delta).rem_euclid(modulo) as u32;
        self.set(field, value);
    }

    fn set(&mut self, field: usize, value: u32) {
        match field {
            0 => self.hour = value % 24,
            1 => self.minute = value % 60,
            _ => self.second = value % 60,
        }
    }
}

// ---------------------------------------------------------------------------
// Small utilities
// ---------------------------------------------------------------------------

fn home_path() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn display_path(path: &Path) -> String {
    let home = home_path();
    if path == home {
        "~".to_string()
    } else if let Ok(rest) = path.strip_prefix(&home) {
        format!("~/{}", rest.display())
    } else {
        path.display().to_string()
    }
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn format_elapsed(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
    } else {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }
}

/// Heuristically detect the newest progress percentage in streaming output.
fn detect_progress(lines: &[String]) -> Option<u8> {
    for line in lines.iter().rev().take(24) {
        if let Some(p) = scan_percent(line) {
            return Some(p);
        }
        if let Some(p) = curl_percent(line) {
            return Some(p);
        }
    }
    None
}

fn scan_percent(line: &str) -> Option<u8> {
    let bytes = line.as_bytes();
    let mut best = None;
    for (i, b) in bytes.iter().enumerate() {
        if *b != b'%' {
            continue;
        }
        let mut start = i;
        while start > 0 && bytes[start - 1].is_ascii_digit() && i - start < 3 {
            start -= 1;
        }
        if start == i {
            continue;
        }
        if let Ok(n) = line[start..i].parse::<u8>() {
            if n <= 100 {
                best = Some(n);
            }
        }
    }
    best
}

fn curl_percent(line: &str) -> Option<u8> {
    // The curl meter prints rows like:
    // " 42  100M   42 42.0M    0     0  10.0M      0  0:00:10  0:00:05  0:00:05"
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 8 {
        return None;
    }
    let first = tokens[0].parse::<u8>().ok()?;
    if first > 100 {
        return None;
    }
    let size_like = tokens
        .iter()
        .skip(1)
        .take(3)
        .any(|t| t.ends_with('M') || t.ends_with('K') || t.ends_with('G') || t.contains(':'));
    if size_like && tokens.iter().any(|t| t.contains(':') || t.ends_with('M')) {
        Some(first)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_progress_in_common_formats() {
        let lines = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            detect_progress(&lines(&["Receiving objects:  45% (450/1000), 1.2 MiB",])),
            Some(45)
        );
        assert_eq!(
            detect_progress(&lines(&[
                " 42  100M   42 42.0M    0     0  10.0M      0  0:00:10  0:00:05  0:00:05",
            ])),
            Some(42)
        );
        assert_eq!(
            detect_progress(&lines(&[
                "100%[====================================>] 1M 2.0MB/s"
            ])),
            Some(100)
        );
        assert_eq!(
            detect_progress(&lines(&[
                "[#1 SIZE:1.2MiB/9.8MiB(12%) CN:1 DL:2.0MiB ETA:4s"
            ])),
            Some(12)
        );
        assert_eq!(
            detect_progress(&lines(&["just some log line", "no percentage"])),
            None
        );
    }

    #[test]
    fn formats_sizes_and_times() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1024), "1.0 KiB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MiB");
        assert_eq!(format_elapsed(5), "00:05");
        assert_eq!(format_elapsed(65), "01:05");
        assert_eq!(format_elapsed(3661), "1:01:01");
    }

    #[test]
    fn file_state_sorts_and_filters() {
        let unique = format!(
            "dialogue-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(dir.join("subdir")).unwrap();
        std::fs::write(dir.join("apple.txt"), b"hello").unwrap();
        std::fs::write(dir.join("Banana.txt"), b"world").unwrap();
        let mut state = FileState::new(&dir, false);
        let names: Vec<&str> = state
            .visible
            .iter()
            .map(|&i| state.entries[i].name.as_str())
            .collect();
        assert!(names.contains(&"subdir"));
        assert!(names.contains(&"apple.txt"));
        assert!(names.contains(&".."));
        state.search = "banana".to_string();
        state.apply_filter();
        let filtered: Vec<&str> = state
            .visible
            .iter()
            .map(|&i| state.entries[i].name.as_str())
            .collect();
        assert_eq!(filtered, vec!["Banana.txt"]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
