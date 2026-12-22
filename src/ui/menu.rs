use super::*;
use crate::{
    app::{Action, Menu},
    git::{History, Kind, Label},
};

fn branch_name(label: &Label) -> String {
    if label.kind == Kind::Remote {
        format!("遠端 {}", label.name)
    } else {
        label.name.clone()
    }
}

fn item(action: &Action, target: &str) -> (String, Color) {
    match action {
        Action::Details => ("檢視變更".into(), TEXT),
        Action::Filter(Some(label)) => (format!("只看 {}", branch_name(label)), TEXT),
        Action::Filter(None) => ("顯示全部分支".into(), TEXT),
        Action::Pull(remote) => (format!("Pull  從 {remote} 拉取"), BLUE),
        Action::Push(remote) => (format!("Push  推送到 {remote}"), GOLD),
        Action::Switch(checkout) if checkout.source.label.kind == Kind::Remote => (
            format!(
                "建立並切換到 {} · 追蹤 {}",
                checkout.local_name, checkout.source.label.name
            ),
            BLUE,
        ),
        Action::Switch(checkout) => (format!("切換到 {}", checkout.local_name), BLUE),
        Action::Merge(source) => (
            format!("合併 {} → {target}", branch_name(&source.label)),
            GREEN,
        ),
        Action::Refresh => ("重新整理".into(), TEXT),
    }
}

pub(super) fn draw(f: &mut Frame, area: Rect, menu: &mut Menu, target: &str, view: &mut View) {
    let items: Vec<_> = menu.items.iter().map(|a| item(a, target)).collect();
    let longest = items.iter().map(|(s, _)| width(s)).max().unwrap_or(0);
    let w = longest.saturating_add(6).clamp(24, area.width - 2);
    let h = (items.len().min(14) as u16 + 2).min(area.height - FOOTER);
    let (x, y) = match menu.anchor {
        Some(pos) => {
            let bottom = area.height - FOOTER;
            let y = if pos.y < bottom - h {
                pos.y + 1
            } else {
                pos.y.min(bottom).saturating_sub(h)
            };
            (pos.x.min(area.width - w), y)
        }
        None => ((area.width - w) / 2, (area.height - h) / 2),
    };
    let count = usize::from(h - 2);
    let start = visible_start(menu.first, menu.cursor, count, items.len());
    menu.first = start;
    let title = if items.len() > count {
        format!("操作  {}/{}", menu.cursor + 1, items.len())
    } else {
        "操作".into()
    };
    let block = popup::panel(f, Rect::new(x, y, w, h), &title);
    view.popup = block;
    view.popup_start = start;
    let room = block.width - 3;
    for (i, (text, color)) in items.iter().enumerate().skip(start).take(count) {
        let row = block.y + (i - start) as u16;
        if i == menu.cursor {
            fill(f, Rect::new(block.x, row, block.width, 1), PICK);
            put(f, block.x, row, 1, "▸", bold(BLUE));
        }
        put(f, block.x + 2, row, room, &clip(text, room), ink(*color));
    }
}

// 分支名稱可能只有尾端不同，確認時須完整呈現，不能只顯示省略號。
fn wrap_name(name: &str, room: u16) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut used = 0;
    for (index, glyph) in name.grapheme_indices(true) {
        let size = width(glyph);
        if used + size > room {
            lines.push(&name[start..index]);
            start = index;
            used = 0;
        }
        used += size;
    }
    lines.push(&name[start..]);
    lines
}

pub(super) fn confirm(f: &mut Frame, area: Rect, mode: &Mode, history: &History, view: &mut View) {
    let head = history.head.as_deref().unwrap_or_default();
    let (title, name, target, detail, confirm) = match mode {
        Mode::ConfirmMerge(source) => {
            let title = if source.label.kind == Kind::Remote {
                "確認合併 · 遠端追蹤分支"
            } else {
                "確認合併 · 本機分支"
            };
            (
                title,
                &source.label.name,
                &history.branch,
                format!("{:.7} → {head:.7} · 僅本機", source.id),
                " y 確認合併 ",
            )
        }
        Mode::ConfirmPush(remote) => (
            "確認 Push · 推送到遠端",
            &history.branch,
            remote,
            format!("提交 {head:.7} · 不強制推送"),
            " y 確認推送 ",
        ),
        _ => return,
    };
    let w = width(name)
        .max(width(target))
        .saturating_add(10)
        .max(54)
        .min(area.width - 2);
    let room = w - 10;
    let from = wrap_name(name, room);
    let to = wrap_name(target, room);
    let rows = from.len() + to.len() + 5;
    if rows > usize::from(area.height - 2) {
        let block = popup::dialog(f, area, title, w, 3);
        put(
            f,
            block.x + 1,
            block.y,
            block.width - 2,
            "請放大視窗以核對分支名稱",
            ink(GOLD),
        );
        return;
    }
    let block = popup::dialog(f, area, title, w, rows as u16);
    let x = block.x + 1;
    let mut y = block.y;
    for (label, lines, color) in [("來源", from, GREEN), ("目標", to, BLUE)] {
        put(f, x, y, 4, label, ink(DIM));
        for line in lines {
            put(f, x + 6, y, room, line, bold(color));
            y += 1;
        }
    }
    put(f, x, y, block.width - 2, &detail, ink(DIM));
    let button = Rect::new(block.right() - 1 - width(confirm), y + 2, width(confirm), 1);
    put(f, x, button.y, 10, " Esc 取消 ", ink(TEXT).bg(RAISED));
    put(
        f,
        button.x,
        button.y,
        button.width,
        confirm,
        bold(BG).bg(GREEN),
    );
    view.confirm = button;
}
