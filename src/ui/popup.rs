use super::*;
use crate::{
    app::RepoPicker,
    git::{History, Kind, Repository},
};
use ratatui::{
    text::Line,
    widgets::{Block, BorderType, Clear, Paragraph},
};

pub(super) fn details(f: &mut Frame, r: Rect, title: &str, patch: &mut crate::app::Patch) {
    let crate::app::Patch {
        lines,
        scroll,
        offset,
    } = patch;
    let count = r.height.saturating_sub(1) as usize;
    *scroll = (*scroll).min(lines.len().saturating_sub(count));
    fill(f, Rect::new(r.x, r.y, r.width, 1), RAISED);
    let counter = format!(
        "{}–{} / {}",
        (*scroll + 1).min(lines.len()),
        (*scroll + count).min(lines.len()),
        lines.len()
    );
    let mut room = r.width - 5;
    if room > width(&counter) + 22 {
        room -= width(&counter) + 2;
        put(f, r.x + room + 3, r.y, width(&counter), &counter, ink(DIM));
    }
    put(f, r.x + 1, r.y, room, &clip(title, room), bold(BLUE));
    put(f, r.right() - 3, r.y, 3, " × ", bold(DIM));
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
    let content = Rect::new(r.x + 1, r.y + 1, r.width - 2, count as u16);
    f.render_widget(Paragraph::new(window).scroll((0, *offset)), content);
}

pub(super) fn dialog(f: &mut Frame, area: Rect, title: &str, w: u16, h: u16) -> Rect {
    let width = w.min(area.width - 2);
    let height = h.min(area.height - 2);
    let pos = Rect::new(
        (area.width - width) / 2,
        (area.height - height) / 2,
        width,
        height,
    );
    panel(f, pos, title)
}

pub(super) fn panel(f: &mut Frame, pos: Rect, title: &str) -> Rect {
    // 左邊框落在全形字的第二格時，先清掉第一格，避免終端機跳過邊框。
    if let Some(x) = pos.x.checked_sub(1) {
        for y in pos.top()..pos.bottom() {
            let cell = &mut f.buffer_mut()[(x, y)];
            if width(cell.symbol()) > 1 {
                cell.set_char(' ');
            }
        }
    }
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

pub(super) fn repositories(
    f: &mut Frame,
    area: Rect,
    picker: &mut RepoPicker,
    repos: &[Repository],
    current: &Repository,
    view: &mut View,
) {
    let len = repos.len();
    let longest = repos
        .iter()
        .map(|repo| width(&repo.name))
        .max()
        .unwrap_or(0);
    let w = longest.saturating_add(7).clamp(24, area.width - 2);
    let x = view.repo_button.x.saturating_sub(1).min(area.width - w);
    let y = view.repo_button.bottom();
    let available = area.height - FOOTER - y - 2;
    let h = len.min(usize::from(available)) as u16 + 2;
    let title = format!("切換專案  {}/{len}", picker.cursor + 1);
    let block = panel(f, Rect::new(x, y, w, h), &title);
    let count = usize::from(block.height);
    picker.first = visible_start(picker.first, picker.cursor, count, len);
    view.popup = block;
    view.popup_start = picker.first;
    let room = block.width - 5;
    for (i, repo) in repos.iter().enumerate().skip(picker.first).take(count) {
        let row = block.y + (i - picker.first) as u16;
        if i == picker.cursor {
            fill(f, Rect::new(block.x, row, block.width, 1), PICK);
            put(f, block.x, row, 1, "▸", bold(BLUE));
        }
        if repo == current {
            put(f, block.x + 2, row, 1, "✓", bold(GREEN));
        }
        put(
            f,
            block.x + 4,
            row,
            room,
            &clip(&repo.name, room),
            ink(TEXT),
        );
    }
}

pub(super) fn branches(f: &mut Frame, area: Rect, pos: usize, history: &History, view: &mut View) {
    let len = history.branches.len() + 1;
    let block = dialog(f, area, "分支 · Enter 篩選歷史", 54, len.min(14) as u16 + 2);
    let count = usize::from(block.height);
    let start = (pos + 1).saturating_sub(count);
    view.popup = block;
    view.popup_start = start;
    for i in start..(start + count).min(len) {
        let y = block.y + (i - start) as u16;
        let (ty, name, color) = if i == 0 {
            ("全部", "全部分支", GREEN)
        } else {
            let branch = &history.branches[i - 1].label;
            if branch.kind == Kind::Remote {
                ("遠端", branch.name.as_str(), LAVENDER)
            } else {
                if branch.name == history.branch {
                    put(f, block.x + 7, y, 1, &HEAD_MARK.to_string(), bold(BLUE));
                }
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
            block.x + 9,
            y,
            block.width - 10,
            &clip(name, block.width - 10),
            ink(TEXT),
        );
    }
}

pub(super) fn help(f: &mut Frame, area: Rect, first: &mut usize, has_repos: bool, view: &mut View) {
    let mut shortcuts = vec![
        ("↑↓  j k", "選取提交"),
        ("Enter", "展開、單檔差異"),
        ("d", "整筆提交差異"),
        ("右鍵  m", "分支操作選單"),
        ("/  n N", "搜尋、下筆、上筆"),
        ("b  a", "分支篩選、全部"),
        ("R", "顯示或隱藏遠端"),
    ];
    if has_repos {
        shortcuts.push(("p", "切換專案"));
    }
    shortcuts.extend([
        ("r  l", "更新、載入更多"),
        ("g  G", "最上、最下"),
        ("PgUp/Dn", "上下翻頁"),
        ("←  →", "水平捲動差異"),
        ("Ctrl+L", "重畫並恢復滑鼠"),
        ("Esc  q", "返回或離開"),
    ]);
    let block = dialog(f, area, "githao · 快捷鍵", 46, shortcuts.len() as u16 + 2);
    let rows = usize::from(block.height);
    view.popup = block;
    view.help_last = shortcuts.len().saturating_sub(rows);
    *first = (*first).min(view.help_last);
    for (i, (key, action)) in shortcuts.iter().skip(*first).take(rows).enumerate() {
        let y = block.y + i as u16;
        put(f, block.x + 1, y, 9, key, bold(BLUE));
        put(f, block.x + 11, y, block.width - 11, action, ink(TEXT));
    }
}
