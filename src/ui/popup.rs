use super::*;
use crate::git::Kind;
use ratatui::{
    text::Line,
    widgets::{Block, BorderType, Clear, Paragraph},
};

pub(super) fn details(
    f: &mut Frame,
    r: Rect,
    lines: &[String],
    scroll: &mut usize,
    offset: usize,
) -> usize {
    let count = r.height.saturating_sub(1) as usize;
    *scroll = (*scroll).min(lines.len().saturating_sub(count));
    fill(f, Rect::new(0, r.y, r.width, 1), RAISED);
    let counter = format!(
        " 變更詳情   {}–{} / {}",
        (*scroll + 1).min(lines.len()),
        (*scroll + count).min(lines.len()),
        lines.len()
    );
    put(f, 0, r.y, r.width, &counter, bold(BLUE));
    let window = lines
        .iter()
        .skip(*scroll)
        .take(count)
        .map(|s| {
            let color =
                if s.starts_with("diff --git") || s.starts_with("+++") || s.starts_with("---") {
                    BLUE
                } else if s.starts_with('+') {
                    GREEN
                } else if s.starts_with('-') {
                    PINK
                } else if s.starts_with("@@") {
                    LAVENDER
                } else if s.starts_with("??") {
                    GOLD
                } else {
                    TEXT
                };
            Line::styled(s.as_str(), ink(color))
        })
        .collect::<Vec<_>>();
    let content = Rect::new(1, r.y + 1, r.width - 2, count as u16);
    f.render_widget(Paragraph::new(window).scroll((0, offset as u16)), content);
    count
}

fn dialog(f: &mut Frame, area: Rect, title: &str, w: u16, h: u16) -> Rect {
    let width = w.min(area.width - 2);
    let height = h.min(area.height - 2);
    let pos = Rect::new(
        (area.width - width) / 2,
        (area.height - height) / 2,
        width,
        height,
    );
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(ink(BLUE))
        .style(ink(TEXT).bg(PANEL))
        .title(format!(" {title} "));
    let inside = block.inner(pos);
    f.render_widget(Clear, pos);
    f.render_widget(block, pos);
    inside
}

pub(super) fn branches(f: &mut Frame, area: Rect, app: &mut App, pos: usize) {
    let len = app.history.branches.len() + 1;
    let block = dialog(
        f,
        area,
        "篩選歷史 · 不切換工作分支",
        54,
        len.min(14) as u16 + 2,
    );
    let count = usize::from(block.height);
    let start = (pos + 1).saturating_sub(count);
    app.view.popup_top = block.y;
    app.view.popup_start = start;
    app.view.popup_count = count;
    for i in start..(start + count).min(len) {
        let y = block.y + (i - start) as u16;
        let (ty, name, color) = if i == 0 {
            ("全部", "全部分支", GREEN)
        } else {
            let branch = &app.history.branches[i - 1];
            if branch.kind == Kind::Remote {
                ("遠端", branch.name.as_str(), LAVENDER)
            } else {
                ("本機", branch.name.as_str(), BLUE)
            }
        };
        if i == pos {
            fill(f, Rect::new(block.x, y, block.width, 1), PICK);
            put(f, block.x, y, 1, "▸", ink(TEXT));
        }
        put(f, block.x + 2, y, 4, ty, ink(color));
        put(
            f,
            block.x + 8,
            y,
            block.width - 9,
            &clip(name, block.width - 9),
            ink(TEXT),
        );
    }
}

pub(super) fn help(f: &mut Frame, area: Rect) {
    let shortcuts = [
        ("↑↓  j k", "選取提交"),
        ("Enter", "檢視變更與差異"),
        ("/  n N", "搜尋、下筆、上筆"),
        ("b  a", "分支篩選、全部"),
        ("R", "顯示或隱藏遠端"),
        ("r  l", "更新、載入更多"),
        ("g  G", "最上、最下"),
        ("PgUp/Dn", "上下翻頁"),
        ("←  →", "水平捲動差異"),
        ("Esc  q", "返回或離開"),
    ];
    let block = dialog(f, area, "githao · 快捷鍵", 46, shortcuts.len() as u16 + 2);
    for (i, (key, action)) in shortcuts.iter().take(block.height as usize).enumerate() {
        let y = block.y + i as u16;
        put(f, block.x + 1, y, 9, key, bold(BLUE));
        put(f, block.x + 11, y, block.width - 11, action, ink(TEXT));
    }
}
