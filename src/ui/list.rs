use super::*;
use crate::{
    git::{Commit, Kind},
    graph::Glyph,
};

struct Columns {
    summary: u16,
    room: u16,
    date: Option<u16>,
    author: Option<u16>,
    hash: Option<u16>,
}

impl Columns {
    fn new(w: u16, start: u16) -> Self {
        let mut end = w - 1;
        let mut allocate = |size: u16| {
            if end < start + size + 30 {
                return None;
            }
            end -= size;
            Some(end)
        };
        let hash = allocate(8);
        // 寬度不足時先保留日期。寬畫面依照日期、作者、提交碼的順序排列。
        let can_fit_both = w >= start + 65;
        let author = if can_fit_both { allocate(14) } else { None };
        let date = allocate(12);
        Self {
            summary: start,
            room: end - start - 1,
            date,
            author,
            hash,
        }
    }
    fn heading(&self, f: &mut Frame, w: u16) {
        fill(f, Rect::new(0, 2, w, 1), RAISED);
        for (x, name) in [
            (Some(1), "分支圖"),
            (Some(self.summary), "提交說明"),
            (self.date, "日期"),
            (self.author, "作者"),
            (self.hash, "提交碼"),
        ] {
            if let Some(x) = x {
                put(f, x, 2, w, name, bold(DIM));
            }
        }
    }
    fn metadata(&self, f: &mut Frame, y: u16, c: &Commit) {
        if c.is_worktree() {
            return;
        }
        for (x, space, value) in [
            (self.date, 10, c.day.as_str()),
            (self.author, 12, &c.author),
            (self.hash, 7, c.short_id()),
        ] {
            if let Some(x) = x {
                put(f, x, y, space, &clip(value, space), ink(DIM));
            }
        }
        let mut extra = Vec::new();
        if self.hash.is_none() {
            extra.push(c.short_id());
        }
        if self.date.is_none() {
            extra.push(&c.day);
        }
        if self.author.is_none() {
            extra.push(&c.author);
        }
        if !extra.is_empty() {
            put(
                f,
                self.summary,
                y + 1,
                self.room,
                &clip(&extra.join("  "), self.room),
                ink(MUTED),
            );
        }
    }
}

pub(super) fn draw(f: &mut Frame, app: &mut App, w: u16) {
    let graph_width = app.graph.width.max(6).min(usize::from(w / 3).min(30));
    let focus = app.graph.rows.get(app.selected).map_or(0, |r| r.column * 2);
    app.view.graph_start = (focus + 2).saturating_sub(graph_width).next_multiple_of(2);
    app.view.graph_width = graph_width;
    changes::layout(app, w, f.area().height - HEADER - FOOTER);
    let cols = Columns::new(w, graph_width as u16 + 2);
    cols.heading(f, w);
    if app.history.commits.is_empty() {
        put(f, 2, HEADER + 1, w - 4, "這個分支還沒有提交", ink(DIM));
        return;
    }
    for (row, c) in app
        .history
        .commits
        .iter()
        .enumerate()
        .skip(app.view.first_commit)
        .take(app.view.count)
    {
        let mut y = HEADER + ((row - app.view.first_commit) as u16) * 2;
        if row > app.selected {
            y += app.view.expansion.height;
        }
        let track = &app.graph.rows[row];
        let lane = LANES[track.node[track.column * 2].lane % LANES.len()];
        if app.selected == row {
            fill(f, Rect::new(0, y, w, 2), PICK);
            put(f, 0, y, 1, "▌", bold(BLUE));
            put(f, 0, y + 1, 1, "▌", bold(BLUE));
        }
        plot(f, y, &track.node, &app.view);
        plot(f, y + 1, &track.link, &app.view);
        if row == app.selected && !app.view.expansion.is_empty() {
            let continuation = track.continuation();
            for y in app.view.expansion.rows() {
                plot(f, y.y, &continuation, &app.view);
            }
        }
        summary(
            f,
            y,
            c,
            &cols,
            lane,
            app.history.head.as_deref() == Some(&c.id),
            &mut app.view,
        );
        cols.metadata(f, y, c);
    }
}

fn plot(f: &mut Frame, y: u16, line: &[Glyph], view: &View) {
    let left = view.graph_start;
    let right = left + view.graph_width;
    for (i, g) in line.iter().enumerate().take(right).skip(left) {
        if g.mark == ' ' {
            continue;
        }
        let color = if g.mark == crate::graph::WORKTREE_MARK {
            GOLD
        } else {
            LANES[g.lane % LANES.len()]
        };
        let mut buf = [0; 4];
        put(
            f,
            (i - left + 1) as u16,
            y,
            1,
            g.mark.encode_utf8(&mut buf),
            ink(color),
        );
    }
    if left > 0 {
        put(f, 0, y, 1, "‹", ink(GOLD));
    }
    if line.len() > right {
        put(f, view.graph_width as u16 + 1, y, 1, "›", ink(GOLD));
    }
}

fn summary(
    f: &mut Frame,
    y: u16,
    c: &Commit,
    cols: &Columns,
    lane: Color,
    is_head: bool,
    view: &mut View,
) {
    let mut x = cols.summary;
    let mut room = cols.room;
    for (index, label) in c.labels.iter().enumerate() {
        let cap = if index == 0 {
            room / 2
        } else {
            room.saturating_sub(17)
        };
        if cap < 6 || (index > 0 && width(&label.name) + 3 > cap) {
            break;
        }
        let color = match label.kind {
            Kind::Tag => GOLD,
            Kind::Remote if index > 0 => LAVENDER,
            _ => lane,
        };
        let text = format!(" {} ", clip(&label.name, cap - 2));
        let used = width(&text) + 1;
        put(f, x, y, room, &text, bold(BG).bg(color));
        view.labels.push((Rect::new(x, y, used - 1, 1), index));
        x += used;
        room -= used;
    }
    let style = if c.is_worktree() {
        bold(GOLD)
    } else if is_head {
        bold(TEXT)
    } else {
        ink(TEXT)
    };
    put(f, x, y, room, &clip(&c.summary, room), style);
}
