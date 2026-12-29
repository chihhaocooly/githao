use super::*;
use crate::{
    app::Expansion,
    git::{Change, Commit},
};

const SPLIT_WIDTH: u16 = 64;
const INFO_HEIGHT: u16 = 5;
const MIN_GRAPH_HEIGHT: u16 = 3;

pub(super) fn layout(app: &mut App, w: u16, available: u16) {
    let view = &mut app.view;
    let gutter = view.graph_width as u16 + 2;
    // 分隔線只隨視窗大小移動。最小視窗的上半部仍要能放一筆提交和一個檔名。
    let is_split = matches!(&app.mode, Mode::Expanded(panel) if panel.patch.is_some());
    let graph_height = if is_split {
        let half = (available / 2).max(MIN_GRAPH_HEIGHT);
        view.diff = Rect::new(0, HEADER + half, w, available - half);
        half
    } else {
        available
    };
    let panel_height = if let Mode::Expanded(panel) = &app.mode {
        let limit = (graph_height / 2).max(3).min(graph_height - 2);
        let files = panel.files.len().clamp(1, usize::from(limit)) as u16;
        let preferred = if w - gutter >= SPLIT_WIDTH {
            INFO_HEIGHT
        } else {
            2
        };
        (1 + files).max(preferred).min(limit)
    } else {
        0
    };
    view.top = HEADER;
    view.count = usize::from(if matches!(app.mode, Mode::Detail(_)) {
        (available / 5).max(1)
    } else {
        (graph_height - panel_height) / 2
    });
    view.first_commit = visible_start(
        app.first,
        app.selected,
        view.count,
        app.history.commits.len(),
    );
    // 上半部縮小時暫時移動圖表，關閉差異後回到原來的位置。
    if !matches!(app.mode, Mode::Expanded(_) | Mode::Detail(_)) {
        app.first = view.first_commit;
    }
    if panel_height > 0 {
        let y = HEADER + (app.selected - view.first_commit + 1) as u16 * 2;
        view.expansion = Rect::new(0, y, w, panel_height);
    } else if matches!(app.mode, Mode::Detail(_)) {
        let graph = view.count.min(app.history.commits.len()) as u16 * 2;
        view.diff = Rect::new(0, HEADER + graph, w, available - graph);
    }
}

pub(super) fn draw(f: &mut Frame, app: &mut App) {
    let view = &mut app.view;
    match &mut app.mode {
        Mode::Expanded(panel) => {
            let area = view.expansion;
            let x = view.graph_width as u16 + 2;
            let mut list = Rect::new(x, area.y, area.width - x, area.height);
            fill(f, list, PANEL);
            if list.width >= SPLIT_WIDTH && list.height >= 3 {
                let info = Rect::new(x, list.y, list.width.min(130) * 2 / 5, list.height);
                metadata(f, info, &app.history.commits[app.selected]);
                list.x += info.width;
                list.width -= info.width;
            }
            view.files = files(f, list, panel);
            if let Some(patch) = &mut panel.patch {
                let name = panel.files[panel.cursor].name();
                popup::details(f, view.diff, &format!("差異  {name}"), patch);
            }
        }
        Mode::Detail(patch) => popup::details(f, view.diff, "整筆變更詳情", patch),
        _ => {}
    }
}

fn metadata(f: &mut Frame, area: Rect, c: &Commit) {
    let room = area.width - 2;
    let x = area.x + 1;
    let mut lines = Vec::new();
    if c.is_worktree() {
        lines.push("工作目錄".into());
        lines.push(if c.parents.is_empty() {
            "尚無提交".into()
        } else {
            "與 HEAD 比較".into()
        });
    } else {
        let id = if width(&c.id) + 6 <= room {
            &c.id
        } else {
            c.short_id()
        };
        lines.push(format!("提交  {id}"));
        lines.push(format!("作者  {}", c.author));
        lines.push(format!("時間  {}", c.authored_at));
    }
    if !c.parents.is_empty() {
        let parents = c
            .parents
            .iter()
            .map(|id| id.get(..7).unwrap_or(id))
            .collect::<Vec<_>>()
            .join("  ");
        lines.push(format!("父提交  {parents}"));
    }
    lines.push(c.summary.clone());
    for (i, row) in area.rows().enumerate() {
        put(f, area.right() - 1, row.y, 1, "│", ink(MUTED));
        if let Some(line) = lines.get(i) {
            let style = if i == 0 { bold(BLUE) } else { ink(DIM) };
            put(f, x, row.y, room, &clip(line, room), style);
        }
    }
}

fn files(f: &mut Frame, mut area: Rect, panel: &mut Expansion) -> Rect {
    let len = panel.files.len();
    if area.height > 1 {
        fill(f, area.rows().next().unwrap(), RAISED);
        let title = if len > 0 {
            format!("變更檔案  {}/{len}", panel.cursor + 1)
        } else {
            "變更檔案".into()
        };
        put(f, area.x + 1, area.y, area.width - 4, &title, bold(BLUE));
        put(f, area.right() - 3, area.y, 3, " × ", bold(DIM));
        area.y += 1;
        area.height -= 1;
    }
    if len == 0 {
        put(
            f,
            area.x + 1,
            area.y,
            area.width - 1,
            "沒有檔案變更",
            ink(DIM),
        );
        return Rect::default();
    }
    panel.first = visible_start(panel.first, panel.cursor, usize::from(area.height), len);
    for (i, row) in area.rows().enumerate() {
        let index = panel.first + i;
        let Some(file) = panel.files.get(index) else {
            break;
        };
        file_row(f, row, file, index == panel.cursor);
    }
    area.height = usize::from(area.height).min(len) as u16;
    area
}

fn file_row(f: &mut Frame, row: Rect, file: &Change, selected: bool) {
    let (kind, color) = match file.status.as_str() {
        "A" => ("新增", GREEN),
        "D" => ("刪除", PINK),
        "R" => ("改名", BLUE),
        "C" => ("複製", LAVENDER),
        "T" => ("類型", LAVENDER),
        "U" => ("衝突", PINK),
        "??" => ("未追蹤", DIM),
        _ => ("修改", GOLD),
    };
    if selected {
        fill(f, row, PICK);
        put(f, row.x, row.y, 1, "▸", bold(BLUE));
    }
    put(f, row.x + 2, row.y, 6, kind, bold(color));
    let x = row.x + 3 + width(kind);
    let mut room = row.right() - x - 1;
    if let Some((added, removed)) = file.stat {
        let plus = format!("+{added}");
        let minus = format!("-{removed}");
        let size = width(&plus) + width(&minus) + 2;
        if room >= size + 8 {
            room -= size;
            put(f, x + room + 1, row.y, width(&plus), &plus, ink(GREEN));
            put(
                f,
                row.right() - 1 - width(&minus),
                row.y,
                width(&minus),
                &minus,
                ink(PINK),
            );
        }
    } else if !file.is_untracked() && room >= 16 {
        room -= 7;
        put(f, x + room + 1, row.y, 6, "二進位", ink(MUTED));
    }
    let name = file.name();
    let text = if width(&name) > room
        && let Some((_, base)) = name.rsplit_once('/')
    {
        format!("…/{}", clip(base, room - 2))
    } else {
        clip(&name, room)
    };
    put(
        f,
        x,
        row.y,
        room,
        &text,
        if selected { bold(TEXT) } else { ink(TEXT) },
    );
}
