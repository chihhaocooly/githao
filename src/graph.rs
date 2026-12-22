use crate::git::Commit;

pub const HEAD_MARK: char = '○';
pub const WORKTREE_MARK: char = '◇';

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub mark: char,
    pub lane: usize,
}

pub struct Row {
    pub node: Vec<Glyph>,
    pub link: Vec<Glyph>,
    pub column: usize,
}

impl Row {
    // 展開區只延長連到下一筆提交的線，已經匯入其他分支的線在交會處結束。
    pub fn continuation(&self) -> Vec<Glyph> {
        self.link
            .iter()
            .map(|g| Glyph {
                mark: if matches!(g.mark, '│' | '├' | '┤' | '┬' | '┼' | '╭' | '╮') {
                    '│'
                } else {
                    ' '
                },
                lane: g.lane,
            })
            .collect()
    }
}

#[derive(Default)]
pub struct Graph {
    pub rows: Vec<Row>,
    pub width: usize,
}

#[derive(Clone, Copy)]
struct Slot<'a> {
    target: &'a str,
    lane: usize,
}

#[derive(Default)]
struct Tracks<'a> {
    slots: Vec<Option<Slot<'a>>>,
    next: usize,
}

impl Graph {
    pub fn build(commits: &[Commit], head: Option<&str>) -> Self {
        let mut tracks = Tracks::default();
        let mut graph = Self::default();
        for commit in commits {
            let mark = if commit.is_worktree() {
                WORKTREE_MARK
            } else if head == Some(&commit.id) {
                HEAD_MARK
            } else {
                '●'
            };
            let row = tracks.advance(commit, mark);
            graph.width = graph.width.max(row.node.len()).max(row.link.len());
            graph.rows.push(row);
        }
        graph
    }
}

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;
// 交會處先合併所有方向，再畫一次，避免後來的路徑蓋掉原本的線。
const CORNERS: [char; 16] = [
    ' ', '│', '│', '│', '─', '╯', '╮', '┤', '─', '╰', '╭', '├', '─', '┴', '┬', '┼',
];

impl<'a> Tracks<'a> {
    fn find(&self, id: &str) -> Option<usize> {
        self.slots
            .iter()
            .position(|s| s.is_some_and(|v| v.target == id))
    }

    fn assign(&mut self, target: &'a str) -> usize {
        let column = self
            .slots
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.slots.len());
        if column == self.slots.len() {
            self.slots.push(None);
        }
        self.slots[column] = Some(Slot {
            target,
            lane: self.next,
        });
        self.next += 1;
        column
    }

    fn advance(&mut self, commit: &'a Commit, mark: char) -> Row {
        let column = self
            .find(&commit.id)
            .unwrap_or_else(|| self.assign(&commit.id));
        let node = self.node(column, mark);
        let (lane, targets) = self.route(column, &commit.parents);
        let link = self.links(column, lane, &node, &targets);
        while self.slots.last().is_some_and(Option::is_none) {
            self.slots.pop();
        }
        Row { node, link, column }
    }

    fn node(&self, column: usize, node_mark: char) -> Vec<Glyph> {
        self.slots
            .iter()
            .enumerate()
            .flat_map(|(i, s)| {
                let mark = if i == column {
                    node_mark
                } else if s.is_some() {
                    '│'
                } else {
                    ' '
                };
                [
                    Glyph {
                        mark,
                        lane: s.map_or(0, |v| v.lane),
                    },
                    Glyph { mark: ' ', lane: 0 },
                ]
            })
            .collect()
    }

    fn route(&mut self, column: usize, parents: &'a [String]) -> (usize, Vec<usize>) {
        let current = self.slots[column].take().unwrap();
        let mut targets = Vec::new();
        let mut folded = None;
        for (i, parent) in parents.iter().enumerate() {
            if let Some(existing) = self.find(parent) {
                // 兩條線在共同祖先會合時，保留左側主線的位置和顏色。
                if i == 0 && existing > column {
                    self.slots[column] = Some(Slot {
                        target: parent,
                        lane: current.lane,
                    });
                    folded = Some(existing);
                }
                targets.push(existing);
            } else if i == 0 {
                self.slots[column] = Some(Slot {
                    target: parent,
                    lane: current.lane,
                });
                targets.push(column);
            } else {
                targets.push(self.assign(parent));
            }
        }
        if let Some(i) = folded {
            self.slots[i] = None;
        }
        (current.lane, targets)
    }

    fn links(&self, src: usize, lane: usize, node: &[Glyph], targets: &[usize]) -> Vec<Glyph> {
        let mut edges = vec![(0u8, 0usize); self.slots.len() * 2];
        for (i, g) in node.iter().enumerate() {
            if g.mark == '│' || (i == src * 2 && !targets.is_empty()) {
                edges[i] = (UP, g.lane);
            }
        }
        for (i, slot) in self.slots.iter().enumerate() {
            if let Some(s) = slot {
                edges[i * 2].0 |= DOWN;
                edges[i * 2].1 = s.lane;
            }
        }
        for &dest in targets {
            if src == dest {
                continue;
            }
            let (a, b) = (src.min(dest) * 2, src.max(dest) * 2);
            edges[a].0 |= RIGHT;
            edges[b].0 |= LEFT;
            let color = if self.slots[src].is_some() {
                edges[dest * 2].1
            } else {
                lane
            };
            for (mask, l) in &mut edges[a + 1..b] {
                if *mask == 0 {
                    *l = color;
                }
                *mask |= LEFT | RIGHT;
            }
        }
        edges
            .into_iter()
            .map(|(mask, lane)| Glyph {
                mark: CORNERS[mask as usize],
                lane,
            })
            .collect()
    }
}
