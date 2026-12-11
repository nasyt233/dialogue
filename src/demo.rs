//! Interactive showcase shown by `dialogue help`.
//!
//! The gallery lists every dialog type, draws a miniature preview and can launch
//! the real dialog with sample data. Launched demos run inside the same terminal
//! session; closing them returns to the gallery.

use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use unicode_width::UnicodeWidthStr;

use crate::ansi::{self, AnsiScreen};
use crate::app::Dialog;
use crate::canvas::{ellipsize, Canvas, Rect, Renderer, Style};
use crate::cli::{self, Command, Config};
use crate::color::{Attrs, Color, Theme};
use crate::markup::{self, StyledLine};
use crate::stream::StreamMsg;
use crate::tty;

pub enum DemoChoice {
    Quit,
    Launch(DemoId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoId {
    Msgbox,
    Yesno,
    Input,
    Menu,
    MenuCompact,
    BgMenu,
    File,
    Folder,
    Date,
    Time,
    PipeMsg,
    PipeYesno,
    Zip,
    Download,
    Git,
    Run,
}

struct Entry {
    id: DemoId,
    title: &'static str,
    category: &'static str,
    desc: &'static str,
    command: &'static str,
}

const ENTRIES: &[Entry] = &[
    Entry {
        id: DemoId::Msgbox,
        title: "消息框 msgbox",
        category: "基础",
        desc: "标题、自动尺寸、颜色标记与按钮。",
        command: "dialogue --title \"title\" --msgbox \"你好\" 30 20",
    },
    Entry {
        id: DemoId::Yesno,
        title: "确认 yesno",
        category: "基础",
        desc: "输出 true / false；取消不输出并返回退出码 2。",
        command: "dialogue -clear -yesno \"确定与否\"",
    },
    Entry {
        id: DemoId::Input,
        title: "输入 input",
        category: "基础",
        desc: "带默认值、光标编辑和剪贴板粘贴。",
        command: "dialogue --input \"请输入名字\" 0 0 \"小明\"",
    },
    Entry {
        id: DemoId::Menu,
        title: "菜单 menu",
        category: "选择",
        desc: "标签 + 描述成对出现，支持颜色标记和鼠标。",
        command: "dialogue menu \"<color=red>名字</color>选择菜单\" 小明 \"选项小明\" 1 \"这是1\" 2 \"这是2\"",
    },
    Entry {
        id: DemoId::MenuCompact,
        title: "菜单简写 menu",
        category: "选择",
        desc: "第二种写法：\"1:这是1 2:这是2\"，标签和描述用冒号分隔。",
        command: "dialogue menu \"菜单2\" 0 0 0 \"1:这是1 2:这是2\"",
    },
    Entry {
        id: DemoId::BgMenu,
        title: "背景色菜单",
        category: "选择",
        desc: "用 --bg-color 换主题，输入 red / #ff8800 / 196。",
        command: "dialogue --bg-color \"red\" -menu \"菜单\" --size \"0 0 0\" 1 \"选项一\" 2 \"选项二\"",
    },
    Entry {
        id: DemoId::File,
        title: "文件选择 file",
        category: "选择",
        desc: "浏览、输入搜索、方向键 / 鼠标选择。",
        command: "dialogue --file \"请选择或搜索文件\" 0 0 \"/root\"",
    },
    Entry {
        id: DemoId::Folder,
        title: "文件夹选择 fold",
        category: "选择",
        desc: "进入目录，Tab 到按钮选择当前文件夹。",
        command: "dialogue fold 请选择一个\\n文件夹",
    },
    Entry {
        id: DemoId::Date,
        title: "日期 date",
        category: "选择",
        desc: "日历视图，方向键选日、PgUp/PgDn 换月。",
        command: "dialogue date 请选择一个<color=#ffffff>日期</color>",
    },
    Entry {
        id: DemoId::Time,
        title: "时间 time",
        category: "选择",
        desc: "时分秒三列，键盘和滚轮都能调整。",
        command: "dialogue time 请选择一个时间\\:",
    },
    Entry {
        id: DemoId::PipeMsg,
        title: "管道彩色 msgbox",
        category: "管道",
        desc: "neofetch 等命令的 ANSI 真彩色会原样保留。",
        command: "neofetch | dialogue msgbox 系统状态",
    },
    Entry {
        id: DemoId::PipeYesno,
        title: "管道确认 yesno",
        category: "管道",
        desc: "显示命令原始输出，再询问是否继续。",
        command: "uname -a | dialogue yesno 系统信息确认",
    },
    Entry {
        id: DemoId::Run,
        title: "命令执行 run",
        category: "执行",
        desc: "运行命令并实时显示 stdout、stderr 与退出码。",
        command: "dialogue run \"执行命令\" \"uname -a\"",
    },
    Entry {
        id: DemoId::Zip,
        title: "解压进度 zip",
        category: "进度",
        desc: "实时日志 + 进度条；没有百分比时显示不确定进度。",
        command: "tar -xzvf 包.tar.gz 2>&1 | dialogue zip \"正在解压\"",
    },
    Entry {
        id: DemoId::Download,
        title: "下载进度 dow",
        category: "进度",
        desc: "识别 curl / wget / aria2c 的百分比和速率信息。",
        command: "curl -o 1.tar.gz URL 2>&1 | dialogue dow \"正在下载\"",
    },
    Entry {
        id: DemoId::Git,
        title: "Git 克隆进度",
        category: "进度",
        desc: "显示 remote、Receiving objects、Resolving deltas。",
        command: "git clone 仓库地址 2>&1 | dialogue git \"正在克隆仓库\"",
    },
];

struct Gallery {
    selected: usize,
    scroll: usize,
    mouse: Option<(u16, u16)>,
    rows: Vec<(Rect, usize)>,
}

pub fn showcase<W: Write>(renderer: &mut Renderer<W>) -> std::io::Result<DemoChoice> {
    let mut gallery = Gallery {
        selected: 0,
        scroll: 0,
        mouse: None,
        rows: Vec::new(),
    };
    loop {
        let (w, h) = tty::terminal_size();
        let canvas = build_gallery(&mut gallery, w, h);
        renderer.render(&canvas)?;
        let ev = event::read()?;
        match ev {
            Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                KeyCode::Esc | KeyCode::Char('q') => return Ok(DemoChoice::Quit),
                KeyCode::Enter | KeyCode::Char(' ') => {
                    return Ok(DemoChoice::Launch(ENTRIES[gallery.selected].id))
                }
                KeyCode::Up => gallery.prev(1),
                KeyCode::Down => gallery.next(1),
                KeyCode::PageUp => gallery.prev(5),
                KeyCode::PageDown => gallery.next(5),
                KeyCode::Home => gallery.selected = 0,
                KeyCode::End => gallery.selected = ENTRIES.len() - 1,
                _ => {}
            },
            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::Moved => gallery.mouse = Some((mouse.column, mouse.row)),
                MouseEventKind::ScrollUp => gallery.prev(1),
                MouseEventKind::ScrollDown => gallery.next(1),
                MouseEventKind::Down(MouseButton::Left) => {
                    gallery.mouse = Some((mouse.column, mouse.row));
                    if let Some((_, idx)) = gallery
                        .rows
                        .iter()
                        .find(|(r, _)| r.contains(mouse.column, mouse.row))
                    {
                        if gallery.selected == *idx {
                            return Ok(DemoChoice::Launch(ENTRIES[*idx].id));
                        }
                        gallery.selected = *idx;
                    }
                }
                _ => {}
            },
            Event::Resize(_, _) => {}
            _ => {}
        }
    }
}

impl Gallery {
    fn next(&mut self, n: usize) {
        self.selected = (self.selected + n).min(ENTRIES.len() - 1);
    }

    fn prev(&mut self, n: usize) {
        self.selected = self.selected.saturating_sub(n);
    }
}

fn build_gallery(gallery: &mut Gallery, width: u16, height: u16) -> Canvas {
    let theme = Theme::new(Color::Default);
    let mut canvas = Canvas::new(width, height, Style::new(theme.text, theme.screen_bg));
    for y in 0..height {
        let t = 1.0 - y as f32 / height.max(1) as f32;
        let bg = theme.screen_bg.mix(theme.screen_bg2, t * 0.85);
        canvas.fill_rect(Rect::new(0, y, width, 1), Style::new(theme.text, bg));
    }
    let mut hx = 2;
    hx += canvas.print(
        hx,
        1,
        "✦ ",
        Style {
            fg: theme.accent,
            bg: theme.screen_bg,
            attrs: Attrs {
                bold: true,
                ..Default::default()
            },
        },
    );
    hx += canvas.print(
        hx,
        1,
        "dialogue",
        Style {
            fg: theme.text,
            bg: theme.screen_bg,
            attrs: Attrs {
                bold: true,
                ..Default::default()
            },
        },
    );
    let subtitle = format!("  交互式演示 · 共 {} 个示例", ENTRIES.len());
    canvas.print(hx, 1, &subtitle, Style::new(theme.muted, theme.screen_bg));
    let version = format!("v{}", cli::VERSION);
    canvas.print(
        width.saturating_sub(version.len() as u16 + 2),
        1,
        &version,
        Style::new(theme.dim, theme.screen_bg),
    );

    let content_top = 3u16;
    let content_h = height.saturating_sub(content_top + 2);
    let left_w = (width as u32 / 3).clamp(28, 40) as u16;
    let left = Rect::new(
        2,
        content_top,
        left_w.min(width.saturating_sub(4)),
        content_h,
    );
    let right_x = left.right() + 2;
    let right = Rect::new(
        right_x,
        content_top,
        width.saturating_sub(right_x + 2),
        content_h,
    );
    panel(&mut canvas, left, "示例列表", &theme);
    panel(&mut canvas, right, "效果预览", &theme);

    let inner = Rect::new(
        left.x + 2,
        left.y + 1,
        left.w.saturating_sub(4),
        left.h.saturating_sub(2),
    );
    let visible = inner.h.max(1) as usize;
    if gallery.selected < gallery.scroll {
        gallery.scroll = gallery.selected;
    } else if gallery.selected >= gallery.scroll + visible {
        gallery.scroll = gallery.selected + 1 - visible;
    }
    gallery.rows.clear();
    for row in 0..visible {
        let idx = gallery.scroll + row;
        let Some(entry) = ENTRIES.get(idx) else {
            break;
        };
        let y = inner.y + row as u16;
        let rect = Rect::new(inner.x, y, inner.w, 1);
        let selected = idx == gallery.selected;
        let hovered = gallery
            .mouse
            .map(|(x, yy)| rect.contains(x, yy))
            .unwrap_or(false);
        let bg = if selected {
            theme.selection_bg
        } else if hovered {
            theme.panel_bg_hover
        } else {
            theme.panel_bg
        };
        canvas.fill_rect(rect, Style::new(theme.text, bg));
        if selected {
            canvas.put(rect.x, y, "▌", Style::new(theme.accent, bg));
        }
        let number = format!("{:02}", idx + 1);
        canvas.print(rect.x + 2, y, &number, Style::new(theme.dim, bg));
        let title = ellipsize(entry.title, rect.w.saturating_sub(8) as usize);
        canvas.print(
            rect.x + 5,
            y,
            &title,
            Style {
                fg: if selected {
                    theme.selection_fg
                } else {
                    theme.text
                },
                bg,
                attrs: Attrs {
                    bold: selected,
                    ..Default::default()
                },
            },
        );
        let cat_w = UnicodeWidthStr::width(entry.category) as u16;
        if rect.w > 18 {
            canvas.print(
                rect.right().saturating_sub(cat_w + 1),
                y,
                entry.category,
                Style::new(if selected { theme.accent } else { theme.dim }, bg),
            );
        }
        gallery.rows.push((rect, idx));
    }

    draw_preview_panel(&mut canvas, right, &theme, &ENTRIES[gallery.selected]);

    let hint = "↑↓ 选择 · Enter 运行演示 · PgUp/PgDn 翻页 · q / Esc 退出";
    canvas.print(
        2,
        height.saturating_sub(1),
        &ellipsize(hint, width.saturating_sub(4) as usize),
        Style::new(theme.dim, theme.screen_bg),
    );
    let help_hint = "dialogue help";
    canvas.print(
        width.saturating_sub(help_hint.len() as u16 + 2),
        height.saturating_sub(1),
        help_hint,
        Style::new(theme.border, theme.screen_bg),
    );
    canvas
}

fn panel(canvas: &mut Canvas, rect: Rect, title: &str, theme: &Theme) {
    if rect.w < 4 || rect.h < 3 {
        return;
    }
    canvas.fill_rect(rect, Style::new(theme.text, theme.panel_bg));
    canvas.rounded_box(rect, Style::new(theme.border, theme.panel_bg));
    canvas.print(
        rect.x + 2,
        rect.y,
        "✦",
        Style::new(theme.accent, theme.panel_bg),
    );
    canvas.print(
        rect.x + 4,
        rect.y,
        title,
        Style::new(theme.muted, theme.panel_bg),
    );
}

fn draw_preview_panel(canvas: &mut Canvas, rect: Rect, theme: &Theme, entry: &Entry) {
    let x = rect.x + 2;
    let mut y = rect.y + 2;
    let max_w = rect.w.saturating_sub(4) as usize;
    canvas.print(
        x,
        y,
        &ellipsize(entry.title, max_w),
        Style {
            fg: theme.accent,
            bg: theme.panel_bg,
            attrs: Attrs {
                bold: true,
                ..Default::default()
            },
        },
    );
    let cat = format!("  {}", entry.category);
    canvas.print(
        x + UnicodeWidthStr::width(entry.title) as u16 + 2,
        y,
        &cat,
        Style::new(theme.dim, theme.panel_bg),
    );
    y += 2;
    let desc_lines = markup::wrap_lines(&[StyledLine::plain(entry.desc)], max_w);
    for line in desc_lines.iter().take(2) {
        draw_styled_line(canvas, x, y, line, theme, max_w, theme.panel_bg);
        y += 1;
    }
    y += 1;
    canvas.print(x, y, "命令", Style::new(theme.muted, theme.panel_bg));
    y += 1;
    let wrapped = markup::wrap_lines(&[StyledLine::plain(entry.command)], max_w.saturating_sub(2));
    let cmd_h = wrapped.len().min(3) as u16;
    if cmd_h > 0 && y + cmd_h < rect.bottom().saturating_sub(1) {
        let box_rect = Rect::new(x, y, max_w as u16, cmd_h);
        canvas.fill_rect(box_rect, Style::new(theme.text, theme.panel_bg_alt));
        canvas.print(
            box_rect.x,
            box_rect.y,
            "$",
            Style::new(theme.accent, theme.panel_bg_alt),
        );
        for (i, line) in wrapped.iter().take(cmd_h as usize).enumerate() {
            draw_styled_line(
                canvas,
                box_rect.x + 2,
                box_rect.y + i as u16,
                line,
                theme,
                (box_rect.w.saturating_sub(2)) as usize,
                theme.panel_bg_alt,
            );
        }
        y += cmd_h + 2;
    }
    if y + 7 >= rect.bottom() {
        return;
    }
    canvas.print(x, y, "效果预览", Style::new(theme.muted, theme.panel_bg));
    y += 1;
    let preview_avail_h = rect.bottom().saturating_sub(y + 1);
    let preview_avail_w = max_w as u16;
    let card_w = preview_avail_w.clamp(30, 64);
    let card_h = preview_avail_h.min(13);
    if card_h < 6 {
        return;
    }
    let card = Rect::new(
        x + preview_avail_w.saturating_sub(card_w) / 2,
        y,
        card_w,
        card_h,
    );
    draw_card(canvas, card, theme, entry);
    let tips_y = card.bottom().saturating_add(2);
    if tips_y + 3 < rect.bottom() {
        canvas.print(
            x,
            tips_y,
            "小提示",
            Style::new(theme.accent2, theme.panel_bg),
        );
        let tips = [
            "鼠标点击选择，滚轮上下滑动；Enter 打开真实对话框。",
            "0 0 表示自动尺寸，--size \"高 宽 [列表高]\" 可固定。",
            "管道输入保留原始 ANSI 真彩色；进度框实时刷新。",
        ];
        for (i, tip) in tips.iter().enumerate() {
            canvas.print(
                x,
                tips_y + 1 + i as u16,
                &ellipsize(tip, max_w),
                Style::new(theme.dim, theme.panel_bg),
            );
        }
    }
    canvas.print(
        rect.x + 2,
        rect.bottom().saturating_sub(1),
        "Enter 打开真实对话框体验",
        Style::new(theme.dim, theme.panel_bg),
    );
}

fn draw_styled_line(
    canvas: &mut Canvas,
    x: u16,
    y: u16,
    line: &StyledLine,
    theme: &Theme,
    max_w: usize,
    base_bg: Color,
) {
    let mut cx = x;
    for span in &line.spans {
        let style = Style {
            fg: span.style.fg.unwrap_or(theme.muted),
            bg: span.style.bg.unwrap_or(base_bg),
            attrs: span.style.attrs,
        };
        for ch in span.text.chars() {
            let buf = ch.to_string();
            let w = UnicodeWidthStr::width(buf.as_str()) as u16;
            if (cx - x) as usize + w as usize > max_w {
                return;
            }
            canvas.put(cx, y, &buf, style);
            cx += w;
        }
    }
}

fn draw_card(canvas: &mut Canvas, card: Rect, theme: &Theme, entry: &Entry) {
    let shadow = Rect::new(card.x + 1, card.y + 1, card.w, card.h);
    canvas.fill_rect(shadow, Style::new(Color::Rgb(0, 0, 0), theme.panel_bg));
    let bg = theme.screen_bg.darken(0.2);
    canvas.fill_rect(card, Style::new(theme.text, bg));
    canvas.rounded_box(card, Style::new(theme.border, bg));
    canvas.print(card.x + 2, card.y, "◇", Style::new(theme.accent, bg));
    canvas.print(
        card.x + 4,
        card.y,
        &ellipsize(entry.title, card.w.saturating_sub(6) as usize),
        Style::new(theme.text, bg),
    );
    let inner = Rect::new(
        card.x + 2,
        card.y + 2,
        card.w.saturating_sub(4),
        card.h.saturating_sub(3),
    );
    if inner.is_empty() {
        return;
    }
    match entry.id {
        DemoId::Msgbox => {
            let text = "你好";
            let tw = UnicodeWidthStr::width(text) as u16;
            canvas.print(
                inner.x + inner.w.saturating_sub(tw) / 2,
                inner.y + 1,
                text,
                Style::new(theme.text, bg),
            );
            card_button(canvas, inner, theme, "确定");
        }
        DemoId::Yesno => {
            let text = "确定与否？";
            let tw = UnicodeWidthStr::width(text) as u16;
            canvas.print(
                inner.x + inner.w.saturating_sub(tw) / 2,
                inner.y + 1,
                text,
                Style::new(theme.text, bg),
            );
            let by = inner.bottom().saturating_sub(1);
            canvas.print(
                inner.x + inner.w / 2 - 6,
                by,
                " 是 ",
                Style::new(theme.primary_fg, theme.accent),
            );
            canvas.print(
                inner.x + inner.w / 2 + 1,
                by,
                " 否 ",
                Style::new(theme.text, theme.panel_bg_alt),
            );
        }
        DemoId::Input => {
            canvas.print(
                inner.x,
                inner.y + 1,
                "请输入名字",
                Style::new(theme.muted, bg),
            );
            let field = Rect::new(inner.x, inner.y + 3, inner.w, 1);
            canvas.fill_rect(field, Style::new(theme.text, theme.panel_bg_alt));
            canvas.print(
                field.x,
                field.y,
                "› 小明",
                Style::new(theme.text, theme.panel_bg_alt),
            );
            canvas.put(
                field.x + 6,
                field.y,
                " ",
                Style::new(theme.primary_fg, theme.accent),
            );
            card_button(canvas, inner, theme, "确定");
        }
        DemoId::Menu | DemoId::MenuCompact | DemoId::BgMenu => {
            let menu_bg = if entry.id == DemoId::BgMenu {
                Color::Rgb(45, 10, 14)
            } else {
                bg
            };
            canvas.fill_rect(inner, Style::new(theme.text, menu_bg));
            canvas.print(
                inner.x,
                inner.y,
                "菜单 · 请选择",
                Style::new(theme.text, menu_bg),
            );
            for (i, (tag, label)) in [("小明", "选项小明"), ("1", "这是1"), ("2", "这是2")]
                .iter()
                .enumerate()
            {
                let row = Rect::new(inner.x, inner.y + 2 + i as u16, inner.w, 1);
                let row_bg = if i == 0 { theme.selection_bg } else { menu_bg };
                if i == 0 {
                    canvas.fill_rect(row, Style::new(theme.text, row_bg));
                    canvas.put(row.x, row.y, "▌", Style::new(theme.accent, row_bg));
                }
                canvas.print(row.x + 2, row.y, tag, Style::new(theme.accent, row_bg));
                let label_x = row.x + 2 + UnicodeWidthStr::width(*tag) as u16 + 2;
                canvas.print(label_x, row.y, label, Style::new(theme.text, row_bg));
            }
        }
        DemoId::File | DemoId::Folder => {
            canvas.print(
                inner.x,
                inner.y,
                "▸ ~/workspace",
                Style::new(theme.accent, bg),
            );
            canvas.print(
                inner.x,
                inner.y + 1,
                "⌕ 搜索文件…",
                Style::new(theme.dim, bg),
            );
            for (i, (icon, name, color)) in [
                ("▸", "src/", theme.accent),
                ("▸", "tests/", theme.accent),
                ("·", "README.md", theme.muted),
            ]
            .iter()
            .enumerate()
            {
                canvas.print(
                    inner.x + 1,
                    inner.y + 3 + i as u16,
                    icon,
                    Style::new(*color, bg),
                );
                canvas.print(
                    inner.x + 3,
                    inner.y + 3 + i as u16,
                    name,
                    Style::new(theme.text, bg),
                );
            }
        }
        DemoId::Date => {
            let header = "2026 年 12 月";
            let hw = UnicodeWidthStr::width(header) as u16;
            canvas.print(
                inner.x + inner.w.saturating_sub(hw) / 2,
                inner.y,
                header,
                Style::new(theme.text, bg),
            );
            let week = ["一", "二", "三", "四", "五", "六", "日"];
            for (i, wd) in week.iter().enumerate() {
                canvas.print(
                    inner.x + 1 + i as u16 * 3,
                    inner.y + 2,
                    wd,
                    Style::new(theme.muted, bg),
                );
            }
            let first = crate::date::Date::new(2026, 12, 1).weekday() as usize;
            for d in 1..=21u32 {
                let idx = first + d as usize - 1;
                let col = idx % 7;
                let row = idx / 7;
                let rx = inner.x + 1 + col as u16 * 3;
                let ry = inner.y + 3 + row as u16;
                if ry >= inner.bottom() {
                    continue;
                }
                let selected = d == 11;
                if selected {
                    canvas.fill_rect(
                        Rect::new(rx, ry, 2, 1),
                        Style::new(theme.primary_fg, theme.accent),
                    );
                }
                canvas.print(
                    rx,
                    ry,
                    &format!("{d:>2}"),
                    Style::new(
                        if selected {
                            theme.primary_fg
                        } else {
                            theme.text
                        },
                        bg,
                    ),
                );
            }
        }
        DemoId::Time => {
            let y = inner.y + 2;
            let x = inner.x + inner.w.saturating_sub(17) / 2;
            for (i, text) in ["21", "30", "00"].iter().enumerate() {
                let bx = x + i as u16 * 7;
                canvas.fill_rect(
                    Rect::new(bx, y, 5, 3),
                    Style::new(theme.accent, theme.selection_bg),
                );
                canvas.print(
                    bx + 1,
                    y + 1,
                    text,
                    Style::new(theme.accent, theme.selection_bg),
                );
                if i < 2 {
                    canvas.print(bx + 5, y + 1, ":", Style::new(theme.muted, bg));
                }
            }
            canvas.print(
                inner.x,
                y + 4,
                "时      分      秒",
                Style::new(theme.dim, bg),
            );
        }
        DemoId::PipeMsg | DemoId::PipeYesno => {
            draw_terminal_preview(canvas, inner, theme, bg);
            if entry.id == DemoId::PipeYesno {
                canvas.print(
                    inner.x,
                    inner.bottom().saturating_sub(1),
                    "系统信息确认？",
                    Style::new(theme.text, bg),
                );
            }
        }
        DemoId::Run => {
            canvas.print(inner.x, inner.y, "$ uname -a", Style::new(theme.accent, bg));
            canvas.print(
                inner.x,
                inner.y + 2,
                "Linux ... aarch64 GNU/Linux",
                Style::new(theme.text, bg),
            );
            canvas.print(
                inner.x,
                inner.y + 3,
                "命令执行完成 · 退出码 0",
                Style::new(theme.success, bg),
            );
            card_button(canvas, inner, theme, "关闭");
        }
        DemoId::Zip | DemoId::Download | DemoId::Git => {
            let (pct, line) = match entry.id {
                DemoId::Zip => (None, "  inflating: src/app.rs"),
                DemoId::Download => (Some(78), "100% [==========>      ] 7.8M"),
                _ => (Some(45), "Receiving objects:  45% (450/1000)"),
            };
            let bar_w = inner.w.saturating_sub(2) as usize;
            let filled = pct.map(|p| bar_w * p as usize / 100).unwrap_or(bar_w / 3);
            for i in 0..bar_w {
                let ch = if i < filled { "█" } else { "░" };
                canvas.put(
                    inner.x + i as u16,
                    inner.y,
                    ch,
                    Style::new(
                        if i < filled {
                            theme.accent
                        } else {
                            theme.border_dim
                        },
                        bg,
                    ),
                );
            }
            canvas.print(
                inner.x,
                inner.y + 2,
                &ellipsize(line, inner.w as usize),
                Style::new(theme.muted, bg),
            );
            canvas.print(
                inner.x,
                inner.y + 4,
                "实时日志 · 原始 ANSI 颜色",
                Style::new(theme.dim, bg),
            );
            card_button(canvas, inner, theme, "关闭");
        }
    }
}

fn draw_terminal_preview(canvas: &mut Canvas, inner: Rect, theme: &Theme, bg: Color) {
    let logo_colors = [theme.accent, theme.accent2, Color::Rgb(255, 121, 198)];
    for (i, color) in logo_colors.iter().enumerate() {
        canvas.print(inner.x, inner.y + i as u16, "████", Style::new(*color, bg));
        canvas.print(
            inner.x + 5,
            inner.y + i as u16,
            ["OS    Ubuntu 24.04", "CPU   aarch64", "Shell bash"][i],
            Style::new(theme.text, bg),
        );
    }
    canvas.print(
        inner.x,
        inner.y + 4,
        "Terminal · dialogue",
        Style::new(theme.muted, bg),
    );
    canvas.print(
        inner.x,
        inner.y + 5,
        "Truecolor / 256 色已保留",
        Style::new(theme.dim, bg),
    );
}

fn card_button(canvas: &mut Canvas, inner: Rect, theme: &Theme, label: &str) {
    let y = inner.bottom().saturating_sub(1);
    let w = label.len() as u16 + 2;
    let x = inner.x + inner.w.saturating_sub(w) / 2;
    canvas.fill_rect(
        Rect::new(x, y, w, 1),
        Style::new(theme.primary_fg, theme.accent),
    );
    canvas.print(x + 1, y, label, Style::new(theme.primary_fg, theme.accent));
}

// ---------------------------------------------------------------------------
// Launching the selected demo
// ---------------------------------------------------------------------------

pub fn launch<W: Write>(id: DemoId, renderer: &mut Renderer<W>) -> std::io::Result<()> {
    let (config, preview, stream) = build_demo(id);
    let (width, height) = tty::terminal_size();
    let mut dialog = Dialog::new(config, preview, stream, width, height);
    let _ = dialog.run(renderer)?;
    Ok(())
}

fn build_demo(id: DemoId) -> (Config, Option<AnsiScreen>, Option<Receiver<StreamMsg>>) {
    let cwd = std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .display()
        .to_string();
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    match id {
        DemoId::Msgbox => (
            cfg(&[
                "--backtitle",
                "dialogue · 交互演示",
                "--title",
                "title",
                "--msgbox",
                "你好",
                "0",
                "0",
            ]),
            None,
            None,
        ),
        DemoId::Yesno => (cfg(&["-clear", "-yesno", "确定与否"]), None, None),
        DemoId::Input => (
            cfg(&["--input", "请输入名字", "0", "0", "小明"]),
            None,
            None,
        ),
        DemoId::Menu => (
            cfg(&[
                "menu",
                "<color=red>名字</color>选择菜单",
                "小明",
                "选项小明",
                "1",
                "这是1",
                "2",
                "这是2",
            ]),
            None,
            None,
        ),
        DemoId::MenuCompact => (
            cfg(&["menu", "菜单2", "0", "0", "0", "1:这是1 2:这是2"]),
            None,
            None,
        ),
        DemoId::BgMenu => (
            cfg(&[
                "--bg-color",
                "red",
                "--title",
                "red 主题",
                "-menu",
                "菜单",
                "--size",
                "0 0 0",
                "1",
                "选项一",
                "2",
                "选项二",
            ]),
            None,
            None,
        ),
        DemoId::File => (
            cfg(&["--file", "请选择或搜索文件", "0", "0", &cwd]),
            None,
            None,
        ),
        DemoId::Folder => (cfg(&["fold", "请选择一个\\n文件夹", &home]), None, None),
        DemoId::Date => (
            cfg(&["date", "请选择一个<color=#ffffff>日期</color>"]),
            None,
            None,
        ),
        DemoId::Time => (cfg(&["time", "请选择一个时间\\:"]), None, None),
        DemoId::PipeMsg => (cfg(&["msgbox", "系统状态"]), Some(pipe_sample()), None),
        DemoId::PipeYesno => (cfg(&["yesno", "系统信息确认"]), Some(pipe_sample()), None),
        DemoId::Zip => (
            cfg(&["zip", "正在解压"]),
            None,
            Some(progress_stream(DemoId::Zip)),
        ),
        DemoId::Download => (
            cfg(&["dow", "正在下载内容"]),
            None,
            Some(progress_stream(DemoId::Download)),
        ),
        DemoId::Git => (
            cfg(&["git", "正在克隆仓库"]),
            None,
            Some(progress_stream(DemoId::Git)),
        ),
        DemoId::Run => {
            let command =
                "printf '\\033[36m系统信息\\033[0m\\n'; uname -a; echo; printf '命令执行完成\\n'";
            let child = crate::exec::spawn(command).ok();
            (
                cfg(&["run", "执行命令", command]),
                None,
                child.map(|c| c.rx),
            )
        }
    }
}

fn cfg(args: &[&str]) -> Config {
    let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    match cli::parse_args(owned) {
        Ok(Command::Run(config, _)) => config,
        _ => unreachable!("demo arguments must parse"),
    }
}

fn progress_stream(id: DemoId) -> Receiver<StreamMsg> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let send = |data: String| tx.send(StreamMsg::Data(data.into_bytes())).is_ok();
        match id {
            DemoId::Zip => {
                if !send("\x1b[36m正在解压 archive.tar.gz\x1b[0m\n".into()) {
                    return;
                }
                thread::sleep(Duration::from_millis(350));
                for name in [
                    "src/main.rs",
                    "src/app.rs",
                    "src/canvas.rs",
                    "README.md",
                    "examples/demo.sh",
                ] {
                    if !send(format!("  \x1b[32minflating:\x1b[0m {name}\n")) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(180));
                }
                if !send("\x1b[1;32m✓ 解压完成：5 个文件，12.4 MiB\x1b[0m\n".into()) {
                    return;
                }
            }
            DemoId::Download => {
                if !send(
                    "  % Total    % Received % Xferd  Average Speed   Time    Time     Time  Current\n"
                        .into(),
                ) {
                    return;
                }
                for pct in [0u32, 8, 17, 26, 38, 51, 64, 78, 89, 96, 100] {
                    let line = format!(
                        "\r{pct:>4}  100M  {pct:>4} {pct}M    0     0   2.4M      0  0:00:41  0:00:10  0:00:31"
                    );
                    if !send(line) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(140));
                }
                if !send("\n\x1b[1;32m下载完成：1.tar.gz\x1b[0m\n".into()) {
                    return;
                }
            }
            DemoId::Git => {
                if !send("\x1b[33mCloning into 'dialogue'...\x1b[0m\n".into()) {
                    return;
                }
                thread::sleep(Duration::from_millis(250));
                if !send("remote: Enumerating objects: 128, done.\nremote: Counting objects: 100% (128/128), done.\n".into()) {
                    return;
                }
                thread::sleep(Duration::from_millis(250));
                for pct in [5u32, 18, 33, 49, 64, 78, 91, 100] {
                    if !send(format!(
                        "\rReceiving objects: {pct:>3}% ({}/{}, 1.2 MiB)",
                        pct * 7,
                        700
                    )) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(160));
                }
                if !send(
                    "\nResolving deltas: 100% (42/42), done.\n\x1b[1;32m✓ 克隆完成\x1b[0m\n".into(),
                ) {
                    return;
                }
            }
            _ => {}
        }
        let _ = tx.send(StreamMsg::Eof);
    });
    rx
}

fn pipe_sample() -> AnsiScreen {
    let mut s = String::new();
    let logo = [
        "\x1b[38;2;255;121;198m   ████████   \x1b[0m",
        "\x1b[38;2;255;121;198m  ██      ██  \x1b[0m",
        "\x1b[38;2;255;121;198m  ██  ██  ██  \x1b[0m",
        "\x1b[38;2;255;121;198m  ██      ██  \x1b[0m",
        "\x1b[38;2;255;121;198m   ████████   \x1b[0m",
    ];
    let info = [
        ("OS", "Ubuntu 24.04 (aarch64)"),
        ("Host", "Android / proot"),
        ("Shell", "bash 5.2"),
        ("Terminal", "dialogue"),
        ("Uptime", "3 hours, 12 mins"),
    ];
    for i in 0..logo.len() {
        s.push_str(logo[i]);
        s.push_str(&format!(
            "  \x1b[1;36m{:>8}\x1b[0m  {}\n",
            info[i].0, info[i].1
        ));
    }
    s.push('\n');
    s.push_str("  \x1b[48;5;24m \x1b[48;5;30m \x1b[48;5;37m \x1b[48;5;44m \x1b[48;5;51m \x1b[0m  ");
    s.push_str("\x1b[1m颜色已保留\x1b[0m\n");
    ansi::parse(s.as_bytes())
}
