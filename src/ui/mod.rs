mod list;
mod menu;
mod popup;

use crate::app::{App, Mode, View};
use crate::graph::HEAD_MARK;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const BG: Color = Color::Rgb(17, 19, 23);
const PANEL: Color = Color::Rgb(28, 31, 37);
const RAISED: Color = Color::Rgb(36, 40, 47);
const PICK: Color = Color::Rgb(37, 52, 68);
const TEXT: Color = Color::Rgb(223, 227, 233);
const DIM: Color = Color::Rgb(163, 172, 186);
const MUTED: Color = Color::Rgb(129, 141, 157);
const BLUE: Color = Color::Rgb(61, 176, 255);
const GREEN: Color = Color::Rgb(84, 216, 135);
const PINK: Color = Color::Rgb(255, 95, 163);
const GOLD: Color = Color::Rgb(248, 193, 91);
const LAVENDER: Color = Color::Rgb(180, 151, 255);
const LANES: [Color; 7] = [
    BLUE,
    PINK,
    GREEN,
    GOLD,
    LAVENDER,
    Color::Rgb(59, 209, 202),
    Color::Rgb(255, 141, 101),
];
const HEADER: u16 = 3;
const FOOTER: u16 = 2;
const MIN_WIDTH: u16 = 32;
const MIN_HEIGHT: u16 = 10;

fn ink(color: Color) -> Style {
    Style::default().fg(color)
}
fn bold(color: Color) -> Style {
    ink(color).add_modifier(Modifier::BOLD)
}
fn fill(f: &mut Frame, area: Rect, color: Color) {
    f.buffer_mut().set_style(area, Style::default().bg(color));
}
fn width(s: &str) -> u16 {
    UnicodeWidthStr::width(s).min(usize::from(u16::MAX)) as u16
}
fn put(f: &mut Frame, x: u16, y: u16, room: u16, text: &str, style: Style) {
    let bound = f.area().right().saturating_sub(x).min(room);
    if bound == 0 || y >= f.area().bottom() {
        return;
    }
    f.buffer_mut()
        .set_stringn(x, y, text, usize::from(bound), style);
}

fn clip(text: &str, space: u16) -> String {
    if width(text) <= space {
        return text.to_owned();
    }
    if space == 0 {
        return String::new();
    }
    let mut s = String::new();
    let mut used = 1;
    for glyph in text.graphemes(true) {
        used += width(glyph);
        if used > space {
            break;
        }
        s.push_str(glyph);
    }
    s.push('…');
    s
}

// 游標在可見範圍內移動時，項目要留在原處，才不會點到另一項。
fn visible_start(first: usize, cursor: usize, count: usize, len: usize) -> usize {
    first
        .min(cursor)
        .max((cursor + 1).saturating_sub(count))
        .min(len.saturating_sub(count))
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let (w, h) = (area.width, area.height);
    fill(f, area, BG);
    app.view = View::default();
    if w < MIN_WIDTH || h < MIN_HEIGHT {
        put(f, 0, 0, w, "githao · 請放大到 32 × 10", ink(GOLD));
        return;
    }
    header(f, app, w);
    let available = h - HEADER - FOOTER;
    let detail = matches!(app.mode, Mode::Detail { .. });
    let count = if detail {
        (available / 5).max(1)
    } else {
        available / 2
    };
    app.view.top = HEADER;
    app.view.count = count as usize;
    app.first = visible_start(
        app.first,
        app.selected,
        app.view.count,
        app.history.commits.len(),
    );
    list::draw(f, app, w);
    if let Mode::Detail {
        lines,
        scroll,
        offset,
    } = &mut app.mode
    {
        let top = HEADER + count * 2;
        let rect = Rect::new(0, top, w, h - FOOTER - top);
        app.view.detail_count = popup::details(f, rect, lines, scroll, *offset);
    }
    footer(f, app, w, h);
    match &mut app.mode {
        Mode::Branches(pos) => popup::branches(f, area, *pos, &app.history, &mut app.view),
        Mode::Menu(items) => menu::draw(f, area, items, &app.history.branch, &mut app.view),
        mode @ (Mode::ConfirmMerge(_) | Mode::ConfirmPush(_)) => {
            menu::confirm(f, area, mode, &app.history, &mut app.view)
        }
        Mode::Help => popup::help(f, area),
        _ => {}
    }
}

fn header(f: &mut Frame, app: &mut App, w: u16) {
    fill(f, Rect::new(0, 0, w, 2), PANEL);
    put(f, 0, 0, 9, " githao ", bold(BG).bg(BLUE));
    let scope = app.repo.name.as_str();
    let branch = clip(&app.history.branch, w / 3);
    let branch_x = w - width(&branch) - 3;
    put(
        f,
        10,
        0,
        w,
        &clip(scope, branch_x.saturating_sub(11)),
        bold(TEXT),
    );
    put(
        f,
        branch_x,
        0,
        w,
        &format!("{HEAD_MARK} {branch}"),
        bold(BLUE),
    );
    let remote = if app.filter.show_remotes {
        "R 遠端 ✓"
    } else {
        "R 遠端 ×"
    };
    let end = w - width(remote) - 1;
    app.view.remote_x = end;
    let title = app
        .filter
        .branch
        .as_ref()
        .map(|b| b.name.as_str())
        .unwrap_or("全部分支");
    put(f, 1, 1, w, "b", bold(BLUE));
    put(f, 3, 1, w, &clip(title, end - 5), ink(TEXT));
    put(
        f,
        end,
        1,
        w,
        remote,
        ink(if app.filter.show_remotes { GREEN } else { DIM }),
    );
}

fn footer(f: &mut Frame, app: &App, w: u16, h: u16) {
    let y = h - 2;
    fill(f, Rect::new(0, y, w, 2), PANEL);
    let len = app.history.commits.len();
    let pos = format!(
        "{}/{}{}",
        (app.selected + 1).min(len),
        len,
        if app.history.has_more { "+" } else { "" }
    );
    let end = w.saturating_sub(width(&pos) + 1);
    put(f, end, y, w, &pos, ink(DIM));
    let (status, color) = if matches!(app.mode, Mode::Search) {
        if app.notice.is_empty() {
            (format!("/ {}▏", app.query), BLUE)
        } else {
            (format!("/ {}▏  無符合項目", app.query), GOLD)
        }
    } else if !app.notice.is_empty() {
        (app.notice.clone(), GOLD)
    } else if let Some(c) = app.current() {
        if c.is_worktree() {
            ("工作目錄  ·  Enter 查看變更檔案".into(), GOLD)
        } else {
            let labels = c
                .labels
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>()
                .join("  ");
            (
                format!("{}  {}  {}  {}", c.short_id(), c.author, c.day, labels),
                DIM,
            )
        }
    } else {
        ("尚無提交".into(), DIM)
    };
    put(
        f,
        1,
        y,
        w,
        &clip(&status, end.saturating_sub(2)),
        ink(color),
    );
    let actions = match app.mode {
        Mode::Browse if w < 50 => "↑↓ Enter 詳情 m 選單 / ? q",
        Mode::Browse if w < 74 => "↑↓ 移動  Enter 詳情  右鍵/m 選單  / 搜尋  ?  q",
        Mode::Browse if app.history.has_more => {
            "↑↓ 移動  Enter 詳情  右鍵/m 選單  / 搜尋  l 載入更多  r 更新  ?  q 離開"
        }
        Mode::Browse => "↑↓ 移動  Enter 詳情  右鍵/m 選單  / 搜尋  b 分支  r 更新  ? 說明  q 離開",
        Mode::Search => "Enter 確認  Esc 取消  n/N 上下筆",
        Mode::Branches(_) => "右鍵/m 選單  Enter 篩選  Esc 取消",
        Mode::Menu(_) => "↑↓ 選擇  Enter 執行  Esc 取消",
        Mode::ConfirmMerge(_) => "Esc 取消合併",
        Mode::ConfirmPush(_) => "Esc 取消推送",
        Mode::Syncing(_) => "Git 傳輸中，請稍候",
        Mode::Detail { .. } => "Esc 返回  ↑↓ 捲動  ←→ 水平捲動  PgUp/PgDn 翻頁",
        Mode::Help => "按任意鍵關閉說明",
    };
    put(f, 1, y + 1, w, actions, ink(TEXT));
}
